#!/usr/bin/env python3
"""Runs the steps that only main can run, taken from the workflow files:
sign, publish, promote, recall, the journeys of an older version, release
files, the weekly look at stable, README, failure issues. The
registry and GitHub are stand-ins kept in a file, so a fault in these steps
shows on the pull request that brings it, not at the next promotion.

Also checks that a workflow called by another one gets each secret it uses:
one that is not passed is empty, and the run only fails once on main. That
the provenance of the images and ISOs still says all of what made them. That
what a person types in the form of a workflow is checked before its use. And
that the long tests a draft leaves out run before its merge.

Usage: tests/check-release-steps.py (needs bash, git, jq and PyYAML)
"""
import base64
import copy
import fnmatch
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
FLOWS = ROOT / ".github/workflows"
STD, NV = "ghcr.io/sterenn-os/sterenn", "ghcr.io/sterenn-os/sterenn-nvidia"
RECALL = "stable was recalled: the weekly promotion waits"

# gh, skopeo, cosign, podman and sleep: one program, under each name
STAND_IN = r'''#!/usr/bin/env python3
import fcntl, json, os, subprocess, sys
path = os.environ["STATE"]
# One call at a time: some steps run two scripts side by side
alone = open(path + ".lock", "w")
fcntl.flock(alone, fcntl.LOCK_EX)
state = json.load(open(path))
name, args = os.path.basename(sys.argv[0]), sys.argv[1:]
state["calls"].append([name, *args])

def end(text="", code=0):
    json.dump(state, open(path, "w"))
    if text != "":
        query = option("--jq") if name == "gh" else None
        text = text if isinstance(text, str) else json.dumps(text)
        if query:
            text = subprocess.run(["jq", "-rc", query], input=text, capture_output=True, text=True, check=True).stdout
        print(text.rstrip("\n"), file=sys.stderr if code else sys.stdout)
    sys.exit(code)

def option(*names):
    return next((args[i + 1] for i, a in enumerate(args) if a in names), None)

def body():
    file = option("--body-file", "--notes-file")
    return open(file).read() if file else option("--body", "--comment") or ""

# No answer: the registry or GitHub, for the calls that name one of these
if any(word in " ".join([name, *args]) for word in state["down"]):
    end("received unexpected HTTP status: 503 Service Unavailable", 1)

def digest_of(ref):
    ref = ref.removeprefix("docker://")
    if "@" in ref:
        return ref.split("@")[1]
    image, tag = ref.rsplit(":", 1)
    return state["tags"].get(image, {}).get(tag)

if name == "sleep" or args[:2] == ["auth", "setup-git"]:
    end()
if name == "cosign":
    if args[0] == "sign":
        state["signed"].append(args[-1].split("@")[1])
    elif args[0] == "verify" and digest_of(args[-1]) not in state["signed"]:
        end("no signature", 1)
    end()
if name == "skopeo":
    refs = [a for a in args if a.startswith("docker://")]
    if args[0] == "list-tags":
        end({"Tags": list(state["tags"][refs[0].removeprefix("docker://")])})
    if args[0] == "copy":
        image, tag = refs[1].removeprefix("docker://").rsplit(":", 1)
        state["tags"][image][tag] = digest_of(refs[0])
        end()
    digest = digest_of(refs[0])
    if not digest:
        end("manifest unknown", 1)
    labels, shape = state["images"][digest], option("--format")
    if "--raw" in args:
        end(state["manifests"][digest])
    if shape and "Digest" in shape:
        end(digest)
    end(next(v for k, v in labels.items() if k in shape) if shape else {"Labels": labels, "Digest": digest})
if name == "gh":
    what = " ".join(args[:2])
    if args[0] == "api":
        where = next(a for a in args[1:] if "/" in a)
        if option("-X") == "DELETE":
            state["runs"] = [r for r in state["runs"] if str(r["id"]) != where.split("/")[-1]]
            end()
        if where.endswith("/jobs"):
            end({"total_count": next(r.get("jobs", 0) for r in state["runs"] if str(r["id"]) == where.split("/")[-2])})
        if "/issues?" in where:
            assert "creator=github-actions%5Bbot%5D" in where, where
            end([i | {"assignees": [i["assignee"]] if i.get("assignee") else []}
                 for i in state["issues"] if i["user"] == "bot" and i["state"] == "open"])
        if "/compare/" in where:
            end({"status": state["compare"]})
        if "/runs?" in where:
            now = state["runs"]
            # What GitHub lists the next times, if it changes
            if state["next_runs"]:
                state["runs"] = state["next_runs"].pop(0)
            end({"workflow_runs": now})
        if "/check-runs?" in where:
            end({"check_runs": state["codeql"]})
        if "/actions/artifacts?" in where:
            end({"artifacts": state["artifacts"]})
        if "/actions/runs/" in where:
            end({"event": state["event"]})
        if "/releases?" in where:
            end([{"tag_name": r["tagName"], "draft": False} for r in state["releases"]])
        if "/releases/tags/" in where:
            end(code=int(all(r["tagName"] != where.split("/")[-1] for r in state["releases"])))
        if where.endswith("/releases/latest"):
            end(state["releases"][0] | {"tag_name": state["releases"][0]["tagName"]})
        if "/attestations/" in where:
            end({"attestations": [{"bundle": {"of": where.split("/")[-1].split("?")[0]}}]})
        sys.exit("gh api: nothing for " + where)
    if what == "issue create":
        if option("--assignee") in state["unknown_people"]:
            end("could not assign user", 1)
        state["issues"].append({"number": 100 + len(state["issues"]), "title": option("--title"), "body": body(),
                                "user": "bot", "state": "open", "assignee": option("--assignee"), "comments": []})
        end()
    if args[0] == "issue":
        issue = next(i for i in state["issues"] if str(i["number"]) == args[2])
        if args[1] == "edit":
            issue["assignee"] = option("--add-assignee") or issue["assignee"]
            issue["body"] = body() or issue["body"]
        else:
            issue["comments"].append(body())
        if args[1] == "close":
            issue["state"] = "closed"
        end()
    if what == "release list":
        end(state["releases"])
    if what == "release view":
        end(state["releases"][0] if args[2].startswith("-")
            else next(r for r in state["releases"] if r["tagName"] == args[2]))
    if what == "release download":
        open(option("-D") + "/" + option("-p"), "w").write("{}")
        end()
    if what == "release edit":
        next(r for r in state["releases"] if r["tagName"] == args[2])["body"] = body()
        end()
    if what == "run list":
        end([{"databaseId": 7, "createdAt": "2999-01-01T00:00:00Z"}])
    if what == "run download" and option("-n") == "changed-screens":
        if state["screens"] is None or not args[2].isdigit():
            end("no artifact matches any of the names or patterns provided", 1)
        os.mkdir(option("-D"))
        open(option("-D") + "/changed.txt", "w").write(state["screens"])
        end()
    if what == "run download":
        open(option("-D") + "/01-desktop.png", "w").write("run " + args[2])
        end()
    if what == "run view":
        end({"status": "completed", "conclusion": state["all_checks"]})
    if what == "pr diff":
        end(state["files"])
    if what == "pr list":
        end(state["pulls"])
    if what == "pr create":
        state["pulls"].append({"number": 5, "title": option("--title"), "body": body()})
    if what == "pr merge":
        state["merged"] = {"number": int(args[2]), "commit": option("--match-head-commit"), "body": body()}
    if what in ("pr create", "pr merge", "attestation verify", "release upload", "workflow run"):
        end()
sys.exit(f"no stand-in for: {name} {' '.join(args)}")
'''

problems = []
checks = 0
counting = threading.Lock()


def check(what, right, seen=""):
    global checks
    with counting:
        checks += 1
    if not right:
        problems.append(f"{what}{': ' + str(seen)[-1500:] if seen != '' else ''}")


class World:
    """A registry with two images over a few days, a repository and a home
    for the steps."""

    def __init__(self, folder):
        self.dir = Path(folder)
        self.file = self.dir / "state.json"
        bin_dir = self.dir / "bin"
        bin_dir.mkdir()
        for name in ("gh", "skopeo", "cosign", "sleep"):
            (bin_dir / name).write_text(STAND_IN)
            (bin_dir / name).chmod(0o755)
        self.state = {"calls": [], "signed": [], "issues": [], "runs": [], "next_runs": [], "pulls": [], "unknown_people": [],
                      "down": [], "artifacts": [], "screens": None, "files": "", "event": "schedule",
                      "compare": "ahead", "all_checks": "success", "images": {}, "manifests": {}, "tags": {STD: {}, NV: {}},
                      "releases": [{"tagName": "stable-20261220", "body": "old notes",
                                    "name": "Sterenn OS Polaris (F45.20261220, stable 2026-12-20)"}]}
        for day, more in (("20261101", []), ("20261211", ["20261211"]), ("20261220", ["stable", "stable-20261220"]),
                          ("20261222", ["testing"])):
            self.publish(f"45.{day}", more)
        self.publish("45.20261222-dev.abc1234", ["dev"])
        self.write()

    def publish(self, version, tags):
        for image in (STD, NV):
            digest = self.digest(image, version)
            self.state["manifests"][digest] = f"{image} {version}"
            self.state["images"][digest] = {"org.opencontainers.image.version": version,
                                            "org.opencontainers.image.revision": "c" * 40}
            # A development build: dev-abc1234 for 45.20261222-dev.abc1234
            own = version if "-dev." not in version else f"dev-{version.split('-dev.')[1]}"
            self.state["tags"][image] |= {tag: digest for tag in [own, *tags]}
            self.state["signed"].append(digest)

    @staticmethod
    def digest(image, version):
        return "sha256:" + hashlib.sha256(f"{image} {version}\n".encode()).hexdigest()

    def write(self):
        self.file.write_text(json.dumps(self.state))

    def run(self, script, env, cwd=ROOT):
        """(status, its text, its outputs)"""
        output = self.dir / "output"
        output.write_text("")
        (self.dir / "summary").touch()
        done = subprocess.run(
            ["bash", "--noprofile", "--norc", "-eo", "pipefail", "-c", script], cwd=cwd, text=True, timeout=120,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            env={"PATH": f"{self.dir / 'bin'}:{os.environ['PATH']}", "HOME": str(self.dir), "STATE": str(self.file),
                 # git stays in the copies of this test
                 "GIT_ALLOW_PROTOCOL": "file",
                 "RUNNER_TEMP": str(self.dir), "GITHUB_OUTPUT": str(output), "GITHUB_REF_NAME": "main",
                 "GITHUB_STEP_SUMMARY": str(self.dir / "summary"), "GITHUB_REPOSITORY": "sterenn-os/sterenn",
                 "GITHUB_SERVER_URL": "https://github.com", "GITHUB_RUN_ID": "1", "GITHUB_SHA": "c" * 40,
                 "GITHUB_WORKFLOW": "Build image", "GITHUB_EVENT_NAME": "schedule",
                 "GITHUB_ACTION_PATH": str(ROOT / ".github/actions/failure-issue"), "TZ": "UTC", **env})
        self.state = json.loads(self.file.read_text())
        return done.returncode, done.stdout, dict(
            line.split("=", 1) for line in output.read_text().splitlines() if "=" in line)

    def step(self, flow, job, name, env, cwd=ROOT, **runner):
        """Runs a step of a workflow. ENV gives every variable that the step,
        its job and its workflow compute, and no other. RUNNER: GitHub's own."""
        data = yaml.safe_load((FLOWS / flow).read_text())
        step = next(s for s in data["jobs"][job]["steps"] if s.get("name") == name)
        given = {}
        for part in (data, data["jobs"][job], step):
            given |= part.get("env") or {}
        computed = {k for k, v in given.items() if "${{" in str(v)}
        assert computed == set(env), f"{flow}, {name}: the step computes {sorted(computed)}, not {sorted(env)}"
        return self.run(step["run"], {k: str(v) for k, v in given.items()} | env | runner, cwd)

    def tag(self, image, tag):
        return self.state["tags"][image].get(tag, "")

    def called(self, *words):
        return [c for c in self.state["calls"] if all(w in c for w in words)]

    def git(self, *args, cwd=None):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.org", *args],
                              cwd=cwd or self.dir, check=True, capture_output=True, text=True).stdout.strip()


def sign(world):
    env = {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "IMAGE": STD, "DIGEST": "sha256:new", "IMAGE_NAME": "sterenn"}
    step = ("build-image.yml", "sign", "Sign container image")
    status, text, _ = world.step(*step, env | {"COSIGN_PRIVATE_KEY": ""})
    check("no image is signed without the key", status != 0 and "SIGNING_SECRET" in text, text)
    status, text, _ = world.step(*step, env | {"COSIGN_PRIVATE_KEY": "key"})
    check("the image is signed by its digest", status == 0 and "sha256:new" in world.state["signed"], text)
    status, text, _ = world.step("build-image.yml", "sign", "Hand the image over to the publish job",
                                 env | {"TAGS": "testing latest"})
    line = (world.dir / "signed/sterenn").read_text()
    check("the publish job gets the image, its digest and its tags", line == f"{STD} sha256:new testing latest\n", line)


def publish(world):
    env = {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "GH_ACTOR": "a", "GH_TOKEN": "t", "SUFFIXES": '["", "nvidia"]'}
    step = ("build.yml", "publish", "Move the tags")
    signed = world.dir / "signed"
    signed.mkdir()
    (signed / "sterenn").write_text(f"{STD} {world.tag(STD, 'testing')} testing latest\n")
    status, text, _ = world.step(*step, env)
    check("no tag moves when an image is missing", status != 0 and "1 of 2" in text and not world.called("copy"), text)
    (signed / "sterenn-nvidia").write_text(f"{NV} sha256:unsigned testing latest\n")
    status, text, _ = world.step(*step, env)
    check("no tag moves when an image is not signed", status != 0 and not world.called("copy"), text)
    world.state["compare"] = "behind"
    world.state["images"][world.tag(STD, "testing")]["org.opencontainers.image.revision"] = "d" * 40
    world.write()
    (signed / "sterenn-nvidia").write_text(f"{NV} {world.tag(NV, '45.20261220')} testing\n")
    (signed / "sterenn").write_text(f"{STD} {world.tag(STD, '45.20261220')} testing\n")
    status, text, _ = world.step(*step, env)
    check("a channel never goes back to an older commit",
          status == 0 and "it stays there" in text and not world.called("copy"), text)
    for what, down in (("the registry", f"{STD}:testing"), ("GitHub", "/compare/")):
        world.state["down"] = [down]
        world.write()
        status, text, _ = world.step(*step, env)
        check(f"no tag moves when {what} does not answer", status != 0 and not world.called("copy"), text)
    world.state["down"], world.state["compare"] = [], "ahead"
    world.write()
    status, text, _ = world.step(*step, env)
    check("both images move to a newer commit", status == 0 and world.tag(STD, "testing") == world.digest(STD, "45.20261220")
          and world.tag(NV, "testing") == world.digest(NV, "45.20261220"), text)


def update_test(world):
    status, text, _ = world.step("build.yml", "report", "Start the update test",
                                 {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "GH_TOKEN": "t",
                                  "GH_REPO": "sterenn-os/sterenn", "BRANCH": "main"})
    check("a new testing build starts its update test",
          status == 0 and world.called("test-update.yml", "from_tag=stable", "to_tag=testing"), text)


def update_test_tags(world):
    def tags(target="testing", ref="refs/pull/1/merge"):
        world.write()
        return world.step("test-update.yml", "update_test", "Check the tags",
                          {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "IMAGE_NAME": "sterenn", "FROM_TAG": "stable",
                           "TO_TAG": target, "DEFAULT_BRANCH": "main"}, GITHUB_REF=ref)

    status, text, found = tags()
    check("a branch updates to a tag that the daily build does not move",
          status == 0 and found == {"image": STD, "skip": "false", "from": "stable", "to": "45.20261222"}, (text, found))
    found = tags(ref="refs/heads/main")[2]
    check("the test of a new testing build follows the channel", found.get("to") == "testing", found)
    found = tags(target="dev")[2]
    check("a development build too has a tag that does not move", found.get("to") == "dev-abc1234", found)
    found = tags(target="gone")[2]
    check("no update test to a tag that does not exist", found == {"image": STD, "skip": "true"}, found)
    world.state["down"] = [f"{STD}:45.20261222"]
    status, text, found = tags()
    check("no update test when the registry does not answer", status != 0 and "to" not in found, text)
    world.state["down"] = []
    world.state["tags"][STD]["45.20261222"] = world.tag(STD, "45.20261220")
    found = tags()[2]
    check("a version's tag that holds another image is not used", found.get("to") == "testing", found)
    del world.state["tags"][STD]["45.20261222"]
    found = tags()[2]
    check("a version without a tag of its own keeps the tag asked for", found.get("to") == "testing", found)
    world.state["tags"][STD]["45.20261222"] = world.tag(STD, "testing")
    world.state["tags"][STD] |= {"stable": world.tag(STD, "testing"), "stable-20261222": world.tag(STD, "testing")}
    found = tags()[2]
    check("once testing is stable, the update starts from the stable before",
          (found.get("from"), found.get("to")) == ("stable-20261220", "45.20261222"), found)
    steps = yaml.safe_load((FLOWS / "test-update.yml").read_text())["jobs"]["update_test"]["steps"]
    test = next(s for s in steps if s.get("name") == "Update test")
    given = {name: test["env"].get(name) for name in ("IMAGE", "FROM", "TO")}
    check("the update test gets the tags found",
          given == {name: f"${{{{ steps.tags.outputs.{name.lower()} }}}}" for name in given}
          and '"${IMAGE}:${FROM}" "${IMAGE}:${TO}"' in test["run"], (given, test["run"]))


def pick_env(**more):
    return {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "SOURCE_TAG": "", "EVENT": "workflow_dispatch", "GH_ACTOR": "a",
            "GH_TOKEN": "t", "NAME": "sterenn", "DEFAULT_BRANCH": "main", **more}


def weekly_build(world, days=3):
    """The daily build from some days before the Tuesday that the weekly run
    counts from (3: the one it takes). Gives its version."""
    today = datetime.now(timezone.utc).date()
    day = f"{today - timedelta(days=(today.weekday() - 1) % 7 + days):%Y%m%d}"
    world.publish(f"45.{day}.10", [day])
    return f"45.{day}.10"


def promote_images(world, picked, stopped="", attempt=1):
    """The jobs that move stable. STOPPED: what they say when they must not"""
    for image in json.loads(picked["images"]):
        status, text, _ = world.step("promote-stable.yml", "promote", "Promote", {
            "IMAGE_REGISTRY": "ghcr.io/sterenn-os", "GH_ACTOR": "a", "GH_TOKEN": "t", "IMAGE": image["image"],
            "DIGEST": image["digest"], "LEFT": image["left"],
            "RELEASE_TAG": picked["release_tag"], "VERSION": picked["version"]}, GITHUB_RUN_ATTEMPT=str(attempt))
        check(f"{image['name']}: {stopped or 'is promoted'}", (status == 0) != bool(stopped) and stopped in text, text)


def main_builds(calls):
    """Whether each of these asks for the provenance of an image built by the
    workflow, from that commit of main, on a runner of GitHub's."""
    return all("c" * 40 in call and "refs/heads/main" in call and "--deny-self-hosted-runners" in call
               and any(word.endswith("/build-image.yml") for word in call) for call in calls)


def summary(world):
    """The page of a promotion names each job that stable waits for."""
    jobs = yaml.safe_load((FLOWS / "promote-stable.yml").read_text())["jobs"]
    env = next(step["env"] for step in jobs["report"]["steps"] if step.get("name") == "Summary")
    passed = {k: "success" for k, v in env.items() if ".result }}" in v}
    names = {v: k for k, v in env.items()}
    page = world.dir / "summary"
    for job in sorted(set(jobs["promote"]["needs"]) - {"pick"}):
        page.write_text("")
        failed = {name: "failure" for name in [names.get(f"${{{{ needs.{job}.result }}}}")] if name}
        status, text, _ = world.step("promote-stable.yml", "report", "Summary", {
            "IMAGE_REGISTRY": "ghcr.io/sterenn-os", "GH_TOKEN": "t", "VERSION": "45.20261222", "REVISION": "c" * 40,
            **passed, **failed})
        check(f"the summary of a promotion says that {job} failed",
              status == 0 and page.read_text().count("| **failed** |") == 1, text + page.read_text())


def promote(world):
    pick = ("promote-stable.yml", "pick", "Pick the version to promote")
    status, text, out = world.step(*pick, pick_env())
    check("by hand, the newest testing build is picked",
          status == 0 and (out["promote"], out["recall"], out["version"]) == ("true", "false", "45.20261222"), text)
    signed, attested = world.called("cosign", "verify"), world.called("attestation", "verify")
    check("the signature of both images is checked with our key",
          len(signed) == 2 and all("cosign.pub" in call for call in signed), signed)
    check("the provenance of both names the workflow, the branch and the commit",
          len(attested) == 2 and main_builds(attested), attested)
    promote_images(world, out)
    check("both images are stable now", world.tag(STD, "stable") == world.digest(STD, "45.20261222")
          and world.tag(NV, "stable") == world.digest(NV, "45.20261222") == world.tag(NV, out["release_tag"]), world.state["tags"])
    status, text, out = world.step(*pick, pick_env())
    check("nothing to do when stable is there already", status == 0 and out["promote"] == "false", text)
    status, text, _ = world.step(*pick, pick_env(SOURCE_TAG="dev"))
    check("a development build is never promoted", status != 0 and "development build" in text, text)
    status, text, _ = world.step(*pick, pick_env(SOURCE_TAG="45.20260101"))
    check("a tag that does not exist stops the run", status != 0 and "not found" in text, text)

    # A version tag moved to another image of ours
    world.state["tags"][STD]["45.20261211"] = world.tag(STD, "dev-abc1234")
    world.write()
    status, text, out = world.step(*pick, pick_env(SOURCE_TAG="20261211"))
    check("a version tag that holds another version is not used", status == 0 and out["digest"]
          == world.digest(STD, "45.20261211") and "holds 45.20261222-dev.abc1234" in text, text)
    world.state["tags"][STD]["45.20261211"] = world.digest(STD, "45.20261211")

    # An older daily build would be promoted if "no answer" meant "no stable"
    for down in (f"{STD}:stable", f"{NV}:stable", f"{STD}@{world.tag(STD, 'stable')}"):
        world.state["down"] = [down]
        world.write()
        status, text, out = world.step(*pick, pick_env(EVENT="schedule"))
        check("nothing is picked when the registry does not answer", status != 0 and not out and "does not answer" in text, text)
    world.state["down"] = []

    # A build that one image has no version of
    del world.state["tags"][NV]["45.20261211"], world.state["tags"][NV]["20261211"]
    world.write()
    status, text, _ = world.step(*pick, pick_env(SOURCE_TAG="45.20261211"))
    check("both images move or none", status != 0 and "both images move together" in text, text)


def recall(world):
    pick = ("promote-stable.yml", "pick", "Pick the version to promote")
    world.state["tags"][STD]["stable-20261221"] = world.tag(STD, "stable")
    world.write()
    status, text, out = world.step(*pick, pick_env(SOURCE_TAG="45.20261211"))
    check("an older tag is a recall", status == 0 and (out["recall"], out["recalled"]) == ("true", "45.20261220"), text)
    check("30 days are not passed", "computers that have it refuse" not in text, text)
    promote_images(world, out)
    check("the dated tags of the version left follow",
          {world.tag(STD, t) for t in ("stable", "stable-20261220", "stable-20261221")} == {world.digest(STD, "45.20261211")},
          world.state["tags"][STD])
    for title, user in ((RECALL, "someone"), ("Another issue", "bot")):
        world.state["issues"].append({"number": 1, "title": title, "user": user, "state": "open", "comments": []})
    world.write()
    env = {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "GH_TOKEN": "t", "GH_REPO": "sterenn-os/sterenn",
           "RECALLED": "45.20261220", "VERSION": "45.20261211"}
    mark = ("promote-stable.yml", "recall", "Mark the release and open the issue")
    world.state["down"] = ["gh release"]
    world.write()
    status, text, _ = world.step(*mark, env)
    issue = world.state["issues"][-1]
    check("a recall opens its own issue, for the maintainers, whatever happens to the release",
          status != 0 and issue["title"] == RECALL and issue["user"] == "bot" and issue["assignee"], text)
    world.state["down"] = []
    world.write()
    status, text, _ = world.step(*mark, env)
    check("run again, it comments on that issue", status == 0 and world.state["issues"][-1]["number"] == issue["number"]
          and [c.strip() for c in world.state["issues"][-1]["comments"]] == [issue["body"]], text)
    world.step(*mark, env)
    note = world.state["releases"][0]["body"]
    check("the release left says so, once", note.startswith("> [!WARNING]") and note.endswith("\n\nold notes\n")
          and note.count("recalled on") == 1, note)

    # The weekly run, a week after a newer build
    today = subprocess.run(["date", "-ud", "-9 days", "+%Y%m%d"], capture_output=True, text=True).stdout.strip()
    world.publish(f"45.{today}.9", [])
    for days in range(5, 16):
        tag = subprocess.run(["date", "-ud", f"-{days} days", "+%Y%m%d"], capture_output=True, text=True).stdout.strip()
        for image in (STD, NV):
            world.state["tags"][image][tag] = world.digest(image, f"45.{today}.9")
    world.write()
    status, text, out = world.step(*pick, pick_env(EVENT="schedule"))
    newer = f"45.{today}.9" > "45.20261211"
    check("the weekly run waits while the recall is open", status == 0 and out["promote"] == "false"
          and (not newer or "while its recall is open" in text), text)
    world.state["issues"][-1]["state"] = "closed"
    world.write()
    status, text, out = world.step(*pick, pick_env(EVENT="schedule"))
    check("the weekly run goes on once the issue is closed", status == 0 and out["promote"] == str(newer).lower(), text)

    # Its build: 3 days before the last Tuesday, not a later one
    builds = {days: weekly_build(world, days) for days in (7, 4, 3, 2)}
    world.write()
    status, text, out = world.step(*pick, pick_env(EVENT="schedule"))
    check("the weekly run takes the build of the Saturday before", status == 0 and out["version"] == builds[3], text)


def images_apart(world):
    """stable where a promotion that failed for one image leaves it, and the
    jobs of an old run started again."""
    pick = ("promote-stable.yml", "pick", "Pick the version to promote")
    old, weekly, newer = "45.20261220", weekly_build(world), weekly_build(world, 1)

    def now(*versions):
        """What stable is, or what it becomes with VERSIONS"""
        for image, version in zip((STD, NV), versions):
            world.state["tags"][image]["stable"] = world.digest(image, version)
        world.write()
        return [world.state["images"][world.tag(image, "stable")]["org.opencontainers.image.version"] for image in (STD, NV)]

    for versions in ((old, newer), (newer, old)):
        now(*versions)
        status, text, out = world.step(*pick, pick_env(EVENT="schedule"))
        check("the weekly run takes neither image back", status == 0 and out["promote"] == "false"
              and "stable differs between the images" in text and "stays where it is" in text, text)
    status, text, out = world.step(*pick, pick_env(SOURCE_TAG=newer))
    check("the image left behind can follow the other",
          status == 0 and (out["promote"], out["recall"], out["left"]) == ("true", "false", ""), text)
    promote_images(world, out)
    check("both images have the same stable again", now() == [newer, newer], now())

    now(weekly, old)
    status, text, out = world.step(*pick, pick_env(EVENT="schedule"))
    check("a promotion whose first image moved goes on", status == 0 and out["promote"] == "true", text)
    promote_images(world, out)
    check("... for the other one", now() == [weekly, weekly], now())

    # A recall between the two: one image goes back, the other one forward
    now(old, newer)
    world.state["tags"][NV]["stable-20261229"] = world.digest(NV, newer)
    world.write()
    status, text, out = world.step(*pick, pick_env(SOURCE_TAG=weekly))
    check("the version recalled is the newer of the two",
          status == 0 and (out["recall"], out["recalled"]) == ("true", newer), text)
    promote_images(world, out)
    check("the dated tags follow for the image that goes back alone",
          now() == [weekly, weekly] and world.tag(NV, "stable-20261229") == world.digest(NV, weekly)
          and world.tag(STD, "stable-20261220") == world.digest(STD, old), world.state["tags"])
    check("... which the images say", [image["left"] for image in json.loads(out["images"])] == ["", world.digest(NV, newer)], out)
    back = ("promote-stable.yml", "recall", "Look for an image that went back")
    env = {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "IMAGES": out["images"]}
    for versions, wanted in (((old, newer), False), ((weekly, newer), False), ((old, weekly), True), ((weekly, weekly), True)):
        now(*versions)
        status, text, found = world.step(*back, env)
        check("a recall opens its issue once an image went back", status == 0 and ("any" in found) == wanted, (versions, text))
    world.state["down"] = ["skopeo"]
    world.write()
    check("... or when the registry does not say", "any" in world.step(*back, env)[2])
    world.state["down"] = []
    now(newer, old)
    picked = world.step(*pick, pick_env(SOURCE_TAG=weekly))[2]
    check("the notes of a recall start from the version left", picked["left"] == world.digest(STD, newer)
          and [image["left"] for image in json.loads(picked["images"])] == [picked["left"], ""], picked)

    # Its failed jobs, started again: this run is number 1
    now(weekly, old)
    _, _, out = world.step(*pick, pick_env(EVENT="schedule"))
    first, own, later = (a_run("promote-stable", "failure", number=number) for number in (0, 1, 2))
    for since, stopped, wanted in (([], "", weekly), ([own, first], "", weekly), ([later, own], "Another promotion ended since", old)):
        world.state["runs"] = since
        now(old, old)
        promote_images(world, out, stopped, attempt=2)
        check("an old run started again moves stable only when it is the last one", now() == [wanted, wanted], now())
    ended = "repos/sterenn-os/sterenn/actions/workflows/promote-stable.yml/runs?status=completed&per_page=20"
    check("... among those of the promotion that ended", len(world.called(ended)) == 6, world.state["calls"][-3:])
    promote_images(world, out)
    check("a run started once asks for no other", now() == [weekly, weekly] and len(world.called(ended)) == 6, now())
    world.state["down"] = ["/runs?"]
    world.write()
    promote_images(world, out, "Failed 3 times", attempt=2)
    world.state["down"], world.state["runs"] = [], []
    for versions, wanted in (((newer, newer), False), ((weekly, weekly), True)):
        now(*versions)
        for image in json.loads(out["images"]):
            status, text, _ = world.step("promote-stable.yml", "publish-iso", "Check that stable is still the version of the ISO", {
                "IMAGE_REGISTRY": "ghcr.io/sterenn-os", "ISO_NAME": f"{image['name']}-live-amd64"}, isos(world, image))
            check(f"the ISO of {image['name']} goes online only while stable is its version", (status == 0) == wanted, text)

    # What these steps get from the first job, without a condition
    jobs = yaml.safe_load((FLOWS / "promote-stable.yml").read_text())["jobs"]
    step = next(step for step in jobs["promote"]["steps"] if step.get("name") == "Promote")
    wanted = {name.upper(): f"${{{{ matrix.{name} }}}}" for name in ("image", "digest", "left")}
    check("promote works on what the first job picked", "if" not in step and wanted.items() <= step["env"].items(), step["env"])
    check("promote may read the runs", "actions" in jobs["promote"]["permissions"])
    for recall, moved, wanted in (("true", "success", True), ("true", "failure", True), ("true", "cancelled", True),
                                  ("true", "skipped", False), ("false", "success", False)):
        known = {"needs.pick.outputs.recall": recall, "needs.promote.result": moved, "cancelled": moved == "cancelled"}
        check("a recall is reported, for one image too", bool(value(jobs["recall"]["if"], known)) == wanted, known)
    check("... once an image went back", jobs["recall"]["steps"][-1]["if"] == "steps.back.outputs.any == 'true'")
    check("the notes get the version left", jobs["release-notes"]["with"]["old"] == "${{ needs.pick.outputs.left }}")

    del world.state["images"][world.digest(NV, weekly)]["org.opencontainers.image.version"]
    world.write()
    status, text, out = world.step(*pick, pick_env())
    check("a stable without a version stops the run", status != 0 and not out and f"{NV}:stable has no version" in text, text)
    for image in (STD, NV):
        del world.state["tags"][image]["stable"]
    world.write()
    status, text, out = world.step(*pick, pick_env())
    check("the first stable needs none before it", status == 0 and (out["promote"], out["recall"]) == ("true", "false"), text)
    promote_images(world, out)


def notes_of(world):
    """What the release notes of a promotion compare the new stable with."""
    steps = yaml.safe_load((FLOWS / "release-notes.yml").read_text())["jobs"]["notes"]["steps"]
    script = next(step["run"] for step in steps if step.get("id") == "lists")
    script = script[script.index('previous="$('):script.index('new_ref="$(ref_of')] + 'echo "since ${OLD}"'
    old, new = world.digest(STD, "45.20261220"), world.digest(STD, "45.20261222")
    world.state["releases"].append({"tagName": "stable-20261224"})
    world.write()
    for what, before, tag, wanted in (
            ("the release before", "", "stable-20261222", "stable-20261220"),
            ("the stable that a recall leaves", new, "stable-20261222", new),
            ("the release before, for a recall on the day of its release", new, "stable-20261224", "stable-20261220"),
            ("nothing, for the first stable", "", "stable-20261220", "")):
        status, text, _ = world.run(script, {"OLD": before, "NEW": old, "RELEASE_TAG": tag, "REWRITE": "", "PREVIOUS_IMAGE": "",
                                             "REPO": "sterenn-os/sterenn"})
        check(f"the notes start from {what}", status == 0 and text.endswith(f"since {wanted}\n"), text)


    # The highlights of a release written again
    step = next(step for step in steps if step.get("name") == "Write the notes")
    check("the notes know a release written again", step["env"]["REWRITE"] == "${{ inputs.rewrite }}", step["env"])
    script = step["run"]
    script = (script[script.index("highlights=()"):script.index("# The version as people read it")]
              + 'cat "${highlights[1]}"')
    world.state["releases"][0]["body"] = "Kept"
    (world.dir / "notes").mkdir()
    for down, rewrite, wanted in (([], "stable-20261220", "Kept"), (["release view"], "stable-20261220", ""), ([], "", "Kept")):
        world.state["down"] = down
        world.write()
        status, text, _ = world.run(script, {"out": str(world.dir / "notes"), "HIGHLIGHTS": "", "REWRITE": rewrite,
                                             "RELEASE_TAG": "stable-20261220"})
        check("a release written again keeps its highlights, or stops",
              status == 0 and text.strip() == wanted if wanted else status != 0, text)
    world.state["down"] = []


def no_provenance(world):
    """Only a tag given by hand goes on when an image lacks its provenance."""
    pick = ("promote-stable.yml", "pick", "Pick the version to promote")
    build = weekly_build(world)
    world.state["down"] = [f"attestation verify oci://{NV}@"]
    world.write()
    for event in ("schedule", "workflow_dispatch"):
        status, text, out = world.step(*pick, pick_env(EVENT=event))
        check(f"nothing is promoted without a provenance ({event})",
              status != 0 and not out and "No valid build provenance" in text, text)
    status, text, out = world.step(*pick, pick_env(SOURCE_TAG=build))
    check("a tag given by hand goes on without a provenance, and says so",
          status == 0 and out["promote"] == "true" and f"::warning::No valid build provenance for {NV}@" in text, text)


SPDX = "https://spdx.dev/Document/v2.3"


def release_files(world):
    files = world.dir / "iso-files"
    files.mkdir()
    script = '.github/scripts/release-files.sh "$1" stable-20261220'.replace("$1", str(files))
    env = {"GH_TOKEN": "t", "GH_REPO": "sterenn-os/sterenn", "DEFAULT_BRANCH": "main"}
    status, text, _ = world.run(script, env)
    check("no ISO online, nothing to attach", status == 0 and not world.called("upload"), text)
    for name, image in (("sterenn-live-amd64", STD), ("sterenn-nvidia-live-amd64", NV)):
        (files / f"{name}.image").write_text(f"{image}@{world.tag(image, 'stable')}\n")
        (files / f"{name}.iso.sha256").write_text(f"{'a' * 64}  {name}.iso\n")
        (files / f"{name}.iso.sha256.sigstore.json").write_text("{}")
    status, text, _ = world.run(script, env)
    check("an ISO without its SBOM: nothing is attached", status != 0 and not world.called("upload"), text)
    # Under the name that the workflow gives it
    for name in ("sterenn-live-amd64", "sterenn-nvidia-live-amd64"):
        statement = json.dumps({"predicateType": SPDX, "predicate": {"name": f"{name}.iso", "é": 1}}).encode()
        (world.dir / "attestation.json").write_text(
            json.dumps({"dsseEnvelope": {"payload": base64.b64encode(statement).decode()}}) + "\n")
        given = {"BUNDLE": str(world.dir / "attestation.json"), "ISO_NAME": name,
                 "IMAGE_REGISTRY": "", "IMAGE_TAG": "", "FOLLOW_TAG": ""}
        status, text, _ = world.step("build-live-iso.yml", "attest-sbom", "Name the attested SBOM", given, world.dir)
        check(f"the attested SBOM of {name} is kept", status == 0, text)
    for file in (world.dir / "attested").iterdir():
        file.rename(files / file.name)
    world.state["down"] = [SPDX]
    world.write()
    status, text, _ = world.run(script, env)
    check("an SBOM that nobody attested: nothing is attached", status != 0 and not world.called("upload"), text)
    world.state["down"] = []
    world.write()
    status, text, _ = world.run(script, env)
    sent = [Path(f).name for f in (world.called("upload") or [[]])[0] if ".iso" in f]
    check("each ISO's checksum, signature, provenance and SBOM are attached",
          status == 0 and len(set(sent)) == 10 and "sterenn-nvidia-live-amd64.iso.intoto.jsonl" in sent
          and "sterenn-nvidia-live-amd64.iso.spdx.json" in sent, text)
    sbom = json.loads((files / "sterenn-nvidia-live-amd64.iso.spdx.json").read_text())
    check("the SBOM is what the attestation holds", sbom == {"name": "sterenn-nvidia-live-amd64.iso", "é": 1}, sbom)
    checked = [call for call in world.called("verify-blob-attestation") if SPDX in call]
    check("the SBOM must be that of the ISO, attested by the workflow that builds it", checked and all(
        "a" * 64 in call and any(each.endswith("/build-live-iso.yml@refs/heads/main") for each in call) for call in checked), checked)
    provenance = json.loads((files / "sterenn-live-amd64.iso.intoto.jsonl").read_text())
    check("the provenance is that of the ISO", provenance == {"of": "sha256:" + "a" * 64}, provenance)

    # ISOs rebuilt by hand name no release: that of stable. Theirs or not,
    # nothing is attached once stable has moved
    by_hand = script.replace(" stable-20261220", "")
    status, text, _ = world.run(by_hand, env)
    check("the ISOs of stable go to its release", status == 0 and "Attached to stable-20261220" in text, text)
    sent = len(world.called("upload"))
    world.state["tags"][NV]["stable"] = world.digest(NV, "45.20261222")
    world.write()
    for given in (script, by_hand):
        status, text, _ = world.run(given, env)
        check("... and to no newer one", status != 0 and f"{NV}:stable has moved" in text and len(world.called("upload")) == sent, text)


def isos(world, image):
    """A folder with the repository's scripts and the name of the image that its ISO holds."""
    folder = world.dir / "isos"
    (folder / "output").mkdir(parents=True, exist_ok=True)
    if not (folder / ".github").exists():
        (folder / ".github").symlink_to(ROOT / ".github")
    (folder / f"output/{image['name']}-live-amd64.image").write_text(f"{image['image']}@{image['digest']}\n")
    return folder


def live_iso(world):
    """What the ISO build does before and after its long steps."""
    env = {"IMAGE_REGISTRY": "ghcr.io/Sterenn-OS", "IMAGE_NAME": "sterenn", "IMAGE_TAG": "stable", "FOLLOW_TAG": "stable",
           "REGISTRY_CREDS": "a:t"}
    step = ("build-live-iso.yml", "build", "Check the image is published")
    status, text, out = world.step(*step, env | {"REQUIRED": ""})
    check("a published image gets its ISO", status == 0 and out == {"published": "true"}, text)
    for required, wanted in (("", True), ("45.20261299", False)):
        status, text, out = world.step(*step, env | {"IMAGE_TAG": "45.20261299", "REQUIRED": required})
        check("an image never published has none, and a promotion stops there",
              (status == 0) == wanted and out == ({"published": "false"} if wanted else {}), text)
    world.state["down"] = [f"{STD}:stable"]
    world.write()
    status, text, out = world.step(*step, env | {"REQUIRED": ""})
    check("a silent registry is no image never published", status != 0 and not out and "does not answer" in text, text)
    world.state["down"] = []
    world.write()

    # Failed jobs started again once stable has moved
    folder = isos(world, {"name": "sterenn", "image": STD, "digest": world.tag(STD, "stable")})
    env = {"IMAGE_REGISTRY": "ghcr.io/Sterenn-OS", "IMAGE_TAG": "", "FOLLOW_TAG": "", "ISO_NAME": "sterenn-live-amd64"}
    iso = ("build-live-iso.yml", "publish", "Check that stable is still the version of the ISO")
    notes = ("release-notes.yml", "publish", "Check that stable is still the version of the notes")
    held = {"IMAGE_REGISTRY": "ghcr.io/Sterenn-OS", "IMAGE_NAME": "sterenn", "DIGEST": world.tag(STD, "stable")}
    for wanted in (True, False):
        for step, given, cwd in ((iso, env, folder), (notes, held, ROOT)):
            status, text, _ = world.step(*step, given, cwd)
            check(f"{step[0]}: only the version that is stable goes online", (status == 0) == wanted, text)
        world.state["tags"][STD]["stable"] = world.digest(STD, "45.20261222")
        world.write()
    status, text, _ = world.step(*notes, held | {"DIGEST": ""})
    check("notes that name no version do not go online", status != 0, text)

    # Before anything goes online, and not for an older release written again
    for name, job, last in (("build-live-iso.yml", "publish", "Upload ISO to Cloudflare R2"),
                            ("promote-stable.yml", "publish-iso", "Upload ISO to Cloudflare R2"),
                            ("release-notes.yml", "publish", "Publish the release")):
        steps = yaml.safe_load((FLOWS / name).read_text())["jobs"][job]["steps"]
        names = [step.get("name", "") for step in steps]
        guard = next(i for i, step in enumerate(names) if step.startswith("Check that stable is still"))
        check(f"{name}: stable is looked at before anything goes online", guard < names.index(last), names)
        when = {"release-notes.yml": "inputs.rewrite == ''"}.get(name, steps[names.index(last)].get("if"))
        check(f"{name}: ... each time, and its answer counts", steps[guard].get("if") == when
              and "continue-on-error" not in steps[guard], steps[guard])
        if name != "release-notes.yml":
            kept = next(step for step in steps if step.get("name") == "Keep the signed checksum for the release")
            check(f"{name}: the release's files come with their image", "output/*.image" in kept["with"]["path"].split(), kept)
    jobs = yaml.safe_load((FLOWS / "release-notes.yml").read_text())["jobs"]
    lists = next(step["run"] for step in jobs["notes"]["steps"] if step.get("id") == "lists")
    version_of = lists[lists.index("version_of() {"):]
    version_of = version_of[:version_of.index("\n}\n") + 3]
    for field, held in (("new_digest", world.tag(STD, "stable")), ("new_version", "45.20261222")):
        asked = "\n".join(line.strip() for line in lists.splitlines() if f"{field}=" in line)
        for down, wanted in (([], {field: held}), ([f"{STD}:stable"], {})):
            world.state["down"] = down
            world.write()
            status, text, out = world.run(f'new_ref="{STD}:stable"\n{version_of}{asked}', {})
            check(f"the notes say the {field} they read, or stop", (status == 0) == bool(wanted) and out == wanted, text)
    world.state["down"] = []
    world.write()
    build = yaml.safe_load((FLOWS / "build-live-iso.yml").read_text())["jobs"]["build"]["steps"]
    named = next(line.strip() for step in build if step.get("name") == "Build ISO"
                 for line in step["run"].splitlines() if line.endswith('.image"'))
    held = world.tag(STD, "stable")
    status, text, _ = world.run(f'image_ref="{STD}:stable" digest="{held}" name=sterenn-live-amd64; {named}', {}, folder)
    kept = (folder / "output/sterenn-live-amd64.image").read_text()
    check("the ISO comes with the image it holds", kept == f"{STD}@{held}\n", text)
    guard = next(step for step in jobs["publish"]["steps"] if step.get("name") == notes[2])
    check("the notes say which image they read", guard["env"]["DIGEST"] == "${{ needs.notes.outputs.new_digest }}"
          and jobs["notes"]["outputs"]["new_digest"] == "${{ steps.lists.outputs.new_digest }}")
    files = yaml.safe_load((FLOWS / "promote-stable.yml").read_text())["jobs"]["release-files"]["if"]
    for noted, online, wanted in (("success", "success", True), ("failure", "success", True),
                                  ("skipped", "success", False), ("success", "failure", False)):
        known = {"needs.release-notes.result": noted, "needs.publish-iso.result": online}
        check("the release gets its files, also when the README's update failed", bool(value(files, known)) == wanted, known)


def stable_outside(world):
    """The weekly look at the published stable, and each thing it must see"""
    isos = world.dir / "isos"
    isos.mkdir()
    for name in ("sterenn", "sterenn-nvidia"):
        (isos / f"{name}-live-amd64.iso.sha256").write_text(f"{'a' * 64}  {name}-live-amd64.iso\n")
    readme = world.dir / "README.md"
    readme.write_text("In the current `stable` image (Sterenn OS Polaris, F45.20261220):\n")
    env = {"GH_TOKEN": "t", "GH_REPO": "sterenn-os/sterenn", "DEFAULT_BRANCH": "main",
           "ISO_BASE_URL": isos.as_uri(), "README": str(readme)}

    def look():
        world.write()
        return world.run(f".github/scripts/check-stable.sh {STD} {NV}", env)[:2]

    status, text = look()
    check("a whole stable passes", status == 0 and "::error::" not in text, text)
    checked = world.called("attestation", "verify")
    check("each image's provenance names the workflow, the branch and the commit",
          len(checked) == 2 and main_builds(checked), checked)
    check("each ISO's provenance is that of its checksum", len(
        [call for call in world.called("verify-blob-attestation") if "a" * 64 in call]) == 2, world.state["calls"])
    good = copy.deepcopy(world.state)

    def missed(what, wanted, **changes):
        world.state = copy.deepcopy(good) | changes
        status, text = look()
        check(f"stable, {what}: said", status == 1 and wanted in text, text)

    # Each with the program's own words
    missed("an image without a signature", f"Our signature of {NV}@{world.tag(NV, 'stable')} could not be verified: no signature",
           signed=[each for each in good["signed"] if each != world.tag(NV, "stable")])
    missed("no answer about a signature", f"Our signature of {STD}@{world.tag(STD, 'stable')} could not be verified: received",
           down=[f"cosign verify --key cosign.pub {STD}@"])
    missed("an image without a provenance", "provenance of ghcr.io/sterenn-os/sterenn@", down=["gh attestation"])
    missed("an ISO with another provenance", "for the sterenn-live-amd64.iso online: received", down=["verify-blob-attestation"])
    missed("a release without the ISO's provenance", "could not be downloaded from stable-20261220: received", down=["release download"])
    missed("images of two versions", "different versions",
           tags={STD: good["tags"][STD], NV: good["tags"][NV] | {"stable": good["tags"][NV]["testing"]}})
    missed("no NVIDIA image", "sterenn-nvidia has no stable",
           tags={STD: good["tags"][STD], NV: {"testing": good["tags"][NV]["testing"]}})
    missed("a release of another version", "does not name the version of stable",
           releases=[{"tagName": "stable-20261221", "name": "F45.20261221", "body": ""}])
    readme.write_text("In the current `stable` image (Sterenn OS Polaris, F45.20261213):\n")
    missed("a README of another version", "The README does not name")
    (isos / "sterenn-live-amd64.iso.sha256").unlink()
    missed("an ISO that is not online", "The checksum of sterenn-live-amd64.iso could not be downloaded: curl")


def site_shots(world):
    """The screenshots of the website come from stable's own build."""
    out = world.dir / "shots"

    def shots(*artifacts, event="schedule"):
        world.state["event"] = event
        world.state["artifacts"] = [
            {"expired": False, "created_at": f"2026-12-2{run}T00:00:00Z",
             "workflow_run": {"id": run, "repository_id": 1, "head_repository_id": of, "head_sha": sha * 40}}
            for run, of, sha in artifacts]
        world.write()
        status, text, _ = world.run(f"website/fetch-screenshots.sh {out}", {"GH_TOKEN": "t"})
        return status, text, (out / "01-desktop.png").read_text() if status == 0 else ""
    status, text, shot = shots((1, 1, "c"), (2, 9, "c"), (3, 1, "d"), (4, 9, "e"))
    check("the site takes the screenshots of stable's build, not newer ones of the same name",
          status == 0 and shot == "run 1" and "SHOTS_COMMIT=ccccccc" in (out / "info.env").read_text(), text)
    status, text, _ = shots((2, 9, "c"), (3, 1, "d"))
    check("no build of stable's own: no site", status != 0 and "promote a newer testing build" in text, text)
    status, text, _ = shots((1, 1, "c"), event="pull_request")
    check("never those of a pull request", status != 0 and "pull request" in text, text)


def readme(world):
    """The README's own pull request, in a copy of the repository."""
    git = world.git
    git("init", "-q", "--bare", "-b", "main", "origin")
    git("clone", "-q", "origin", "clone")
    clone = world.dir / "clone"
    git("checkout", "-q", "-B", "main", cwd=clone)
    scripts = clone / ".github/scripts"
    scripts.mkdir(parents=True)
    for file in (f for f in (ROOT / ".github/scripts").iterdir() if f.is_file()):
        (scripts / file.name).write_bytes(file.read_bytes())
        (scripts / file.name).chmod(file.stat().st_mode)
    (clone / "README.md").write_text((ROOT / "README.md").read_text())
    git("add", ".", cwd=clone)
    git("commit", "-q", "-m", "first", cwd=clone)
    git("push", "-q", "origin", "main", cwd=clone)
    notes = world.dir / "notes"
    notes.mkdir()
    (notes / "versions.md").write_text("| Sterenn OS | F45.20261222 |\n")
    (notes / "version").write_text("45.20261222\n")
    env = {"IMAGE_NAME": "sterenn", "IMAGE_REGISTRY": "ghcr.io/sterenn-os", "BRANCH": "main",
           "RELEASE_TAG": "stable-20261223", "GH_TOKEN": "t", "GH_REPO": "sterenn-os/sterenn"}
    step = ("release-notes.yml", "publish", "Update the README")
    world.state["all_checks"] = "failure"
    world.write()
    status, text, _ = world.step(*step, env, clone)
    check("a README whose checks fail is not merged", status != 0 and "merged" not in world.state, text)
    world.state["all_checks"] = "success"
    # The runs GitHub held on the bot's pull request, one approved since, and
    # a person's
    world.state["runs"] = [{"id": number, "actor": {"login": actor}, "jobs": jobs} for number, actor, jobs in (
        (1, "github-actions[bot]", 0), (2, "github-actions[bot]", 0), (3, "github-actions[bot]", 1), (4, "someone", 0))]
    world.write()
    status, text, _ = world.step(*step, env, clone)
    check("the runs that never started do not stay as failures", [r["id"] for r in world.state["runs"]] == [3, 4], text)
    head = git("rev-parse", "readme-versions", cwd=world.dir / "origin")
    merged = world.state.get("merged", {})
    check("the README is merged at the commit that passed",
          status == 0 and merged.get("commit") == head and "Signed-off-by:" in merged.get("body", ""), text)
    check("in one pull request, with the title the checks ask for", [p["title"] for p in world.state["pulls"]]
          == ["README: Update versions for stable-20261223"], world.state["pulls"])
    check("the commit is signed off and changes the README alone",
          "Signed-off-by:" in git("log", "-1", "--format=%b", "readme-versions", cwd=world.dir / "origin")
          and git("diff", "--name-only", "main", "readme-versions", cwd=world.dir / "origin") == "README.md")


def cosmic_branch(world):
    """The build and the checks of the branch for a new COSMIC."""
    git = world.git
    git("init", "-q", "-b", "cosmic", "work")
    git("commit", "-q", "--allow-empty", "-m", "a", cwd=world.dir / "work")
    (world.dir / "work/.github").symlink_to(ROOT / ".github")
    git("remote", "add", "origin", world.dir / "work", cwd=world.dir / "work")
    head = git("rev-parse", "HEAD", cwd=world.dir / "work")
    env = {"BRANCH": "cosmic", "GH_REPO": "sterenn-os/sterenn", "GH_TOKEN": "t", "BASE_TAG": "45", "TARGET_TAG": "45",
           "CURRENT": "1.5.0", "PINNED": "1.4.0"}
    for name, more, flow, wanted in (("Build the image from the branch", {}, "build.yml", {"run": "7", "sha": head}),
                                     ("All checks on the branch", {"SHA": head}, "all-checks.yml", {})):
        for result in ("failure", "success"):
            world.state["all_checks"], world.state["calls"] = result, []
            world.write()
            passes = result == "success"
            status, text, out = world.step("check-cosmic-version.yml", "update", name, env | more, world.dir / "work")
            check(f"{flow} counts on the commit of a new COSMIC", (status == 0) == passes and "/actions/runs/7" in text
                  and (passes or re.search(r"::error::.*/actions/runs/7\b", text))
                  and out == (wanted if passes else {}) and len(world.called("workflow", "run", flow, "cosmic")) == 1
                  and (FLOWS / flow).exists() and world.called("run", "list", flow, head), f"{text} {out}")


def older_journeys(world):
    """The journeys of a version older than main, with the words it shows."""
    git, work = world.git, world.dir / "work"
    git("init", "-q", "-b", "main", "work")
    files = ("tests/journeys/a.py", "build_files/po/fr.po", ".github/scripts/a.sh")
    commits = []
    for number, branch in enumerate(("main", "main", "other")):
        git("checkout", "-q", "-B", branch, cwd=work)
        for name in (*files, *(["tests/new.sh"] if number else [])):
            (work / name).parent.mkdir(parents=True, exist_ok=True)
            (work / name).write_text(str(number))
        shutil.copy(ROOT / ".github/scripts/retry.sh", work / ".github/scripts")
        git("add", ".", cwd=work)
        git("commit", "-q", "-m", "a", cwd=work)
        commits.append(git("rev-parse", "HEAD", cwd=work))
    git("checkout", "-q", "main", cwd=work)

    def take(revision):
        clone = tempfile.mkdtemp(dir=world.dir)
        git("clone", "-q", "--depth", "1", work.as_uri(), clone)
        status, text, _ = world.step("journeys.yml", "journeys", "Take the journeys of that version", {
            "WHAT": "testing", "REVISION": revision, "DEFAULT_BRANCH": "main"}, clone)
        return status, text, [(Path(clone) / name).read_text() for name in files], (Path(clone) / "tests/new.sh").exists()
    status, text, held, new = take(commits[0])
    check("the journeys and the texts are the older version's, the scripts main's",
          status == 0 and held == ["0", "0", "1"] and not new, (text, held, new))
    for revision in (commits[2], "main", "--output=a"):
        status, text, held, _ = take(revision)
        check("the journeys never come from outside main",
              status != 0 and "is not a commit of main" in text and held == ["1"] * 3, (text, held))

    def built_from(name="test-journeys.yml", asked=""):
        return world.step(name, "pick", "Read what testing was built from", {"ASKED": asked})
    for name, some in (("test-journeys.yml", '["fr"]'), ("test-system.yml", "network")):
        status, text, out = built_from(name)
        check(f"{name}: the weekly tests are those of testing's commit, all of them",
              status == 0 and out == {"revision": "c" * 40, "whole": "true"}, (text, out))
        status, text, out = built_from(name, some)
        check(f"{name}: some of them do not count as all", status == 0 and out == {"revision": "c" * 40}, (text, out))
    for asked, day, wanted in (("network", "2026-12-15T00:00:00Z", ["network"]), ("", "2026-12-15T00:00:00Z", None)):
        status, text, out = world.step("test-system.yml", "pick", "Pick the parts", {
            "GH_TOKEN": "t", "PR": "", "AS_OF": day, "ASKED": asked})
        parts = json.loads(out["parts"])
        check("the parts asked for, or those of the week", status == 0 and (
            parts == wanted if wanted else len(parts) > 5 and "hardening" not in parts), text)
    world.state["down"] = ["skopeo"]
    world.write()
    check("the weekly journeys do not guess it when the registry does not answer", built_from()[0] != 0)


def a_run(name, conclusion, actor="someone", number=1, created="2026-12-23T00:00:00Z", title="Area: Change",
          event="pull_request"):
    """A run of a workflow, as GitHub lists it. Without a conclusion, it goes on."""
    return {"id": number, "workflow_id": name, "name": name, "path": f".github/workflows/{name}.yml",
            "status": "completed" if conclusion else "in_progress", "conclusion": conclusion,
            "actor": {"login": actor}, "created_at": created, "display_title": title, "event": event, "html_url": "https://github.com"}


ALL_CHECKS = ".github/scripts/all-checks.sh " + "c" * 40
SHORT = "Without the long tests: Area: Change"


def all_checks(world):
    """What "All checks" counts, the README's pull request included."""
    for what, passes, runs in (
            ("runs that passed", True, [a_run("lint", "success"), a_run("build", "skipped")]),
            ("a run that failed", False, [a_run("lint", "failure")]),
            ("a run stopped by a newer one", True, [a_run("lint", "cancelled", number=2), a_run("lint", "success")]),
            ("a run stopped alone", False, [a_run("lint", "cancelled")]),
            ("the short tests of a draft", False, [a_run("build", "success", title=SHORT)]),
            ("the held runs of a bot's pull request", True, [a_run("sign-off", "action_required", "github-actions[bot]")]),
            ("a held run of a person", False, [a_run("sign-off", "action_required")])):
        world.state["runs"] = runs
        world.write()
        status, text, _ = world.run(ALL_CHECKS, {"GH_TOKEN": "t", "GITHUB_EVENT_NAME": "workflow_dispatch"})
        check(f"All checks, {what}", (status == 0) == passes, text)


def all_checks_of_a_pull_request(world):
    """What it waits for there, and what ends it before the last run does."""
    event = world.dir / "event.json"
    lint, going, passed = a_run("lint", "success"), a_run("build", None), a_run("build", "success")
    later = {"number": 2, "created": "2026-12-23T01:00:00Z"}
    by_hand = later | {"event": "workflow_dispatch"}
    named, other = "## Screens\n\n- `tools/Backup`: one more button\n", "tools/Backup\ntools/Update\n"
    for what, says, runs, draft, screens, body in (
            ("its lint, and itself", "passed", [lint, a_run("all-checks", None)], False, None, ""),
            ("no lint", "Did not start", [a_run("fuzz", "success")], False, None, ""),
            ("no run at all", "Did not start", [], False, None, ""),
            ("a failure while the build goes on", "lint.yml did not pass", [a_run("lint", "failure"), going], False, None, ""),
            ("a failure, then a run by hand", "fuzz.yml did not pass",
             [lint, a_run("fuzz", "failure"), a_run("fuzz", "success", **by_hand)], False, None, ""),
            ("a failure of a run by hand after its own", "fuzz.yml did not pass",
             [lint, a_run("fuzz", "success"), a_run("fuzz", "failure", **by_hand)], False, None, ""),
            ("a failure of a run by hand before its own", "passed",
             [lint, a_run("fuzz", "failure", event="workflow_dispatch"), a_run("fuzz", "success", **later)], False, None, ""),
            ("a run by hand stopped after its own", "passed",
             [lint, a_run("fuzz", "success"), a_run("fuzz", "cancelled", **by_hand)], False, None, ""),
            ("a draft", "passed", [lint, a_run("build", "success", title=SHORT)], True, "", ""),
            ("a draft's short tests once it is ready", "Did not start",
             [lint, a_run("build", "success", title=SHORT)], False, "", ""),
            ("a draft's short tests, the long ones stopped", "Did not start",
             [lint, a_run("build", "success", title=SHORT), a_run("build", "cancelled", **later)], False, "", ""),
            ("a draft's failure before the long tests start", "Did not start",
             [lint, a_run("build", "failure", title=SHORT)], False, "", ""),
            ("a draft's failure, then the long tests", "passed",
             [lint, a_run("build", "failure", title=SHORT), a_run("build", "success", **later)], False, "", ""),
            ("a screen to name while the build goes on", "does not name: tools/Update", [lint, going], False, other, named),
            ("a screen named", "passed", [lint, passed], False, "tools/Backup\n", named),
            ("a build without its list", "No list of changed screens", [lint, passed], False, None, "")):
        world.state |= {"runs": runs, "screens": screens}
        world.write()
        event.write_text(json.dumps({"pull_request": {"body": body}}))
        status, text, _ = world.run(ALL_CHECKS, {"GH_TOKEN": "t", "GITHUB_EVENT_NAME": "pull_request",
                                                 "GITHUB_EVENT_PATH": str(event), "DRAFT": str(draft).lower()})
        check(f"All checks of a pull request, {what}", (status == 0) == (says == "passed") and says in text, text)
    # What GitHub lists a little later
    short, late = a_run("build", "success", title=SHORT), a_run("lint", "cancelled")
    for what, says, *lists in (
            ("a run that starts late", "fuzz.yml did not pass", [lint], [lint, a_run("fuzz", "failure")]),
            ("a run stopped, then the newer one", "passed", [late], [late, a_run("lint", "success", **later)]),
            ("the long tests of a ready draft", "passed", [lint, short], [lint, short, a_run("build", None, **later)],
             [lint, short, a_run("build", "success", **later)])):
        world.state |= {"runs": lists[0], "next_runs": lists[1:], "screens": ""}
        world.write()
        status, text, _ = world.run(ALL_CHECKS, {"GH_TOKEN": "t", "GITHUB_EVENT_NAME": "pull_request",
                                                 "GITHUB_EVENT_PATH": str(event)})
        check(f"All checks of a pull request, {what}", (status == 0) == (says == "passed") and says in text, text)
    # The screens of a build by hand are not compared with the same main
    world.state |= {"runs": [lint, passed, a_run("build", "success", **by_hand)], "screens": "", "calls": []}
    world.write()
    world.run(ALL_CHECKS, {"GH_TOKEN": "t", "GITHUB_EVENT_NAME": "pull_request", "GITHUB_EVENT_PATH": str(event)})
    check("All checks of a pull request, the screens of its own build",
          {call[3] for call in world.called("download")} == {"1"}, world.called("download"))


def all_checks_and_codeql(world):
    """Side by side: the first of them that fails ends the wait."""
    lint, going = a_run("lint", "success"), a_run("build", None)
    analyzed = a_run("codeql", "success", event="dynamic") | {"path": "dynamic/github-code-scanning/codeql"}
    for what, says, runs, result, fork in (
            ("both pass", "passed", [lint, analyzed], "success", "false"),
            ("a problem that CodeQL found while the build goes on", "CodeQL did not pass",
             [lint, analyzed, going], "failure", "false"),
            ("a failure beside CodeQL's result", "lint.yml did not pass", [a_run("lint", "failure"), analyzed], "success", "false"),
            ("a fork, without CodeQL", "passed", [lint], "none", "true")):
        world.state |= {"runs": runs, "codeql": [] if result == "none" else [
            {"app": {"slug": "github-advanced-security"}, "conclusion": result, "html_url": "https://github.com",
             "output": {"title": ""}}]}
        world.write()
        status, text, _ = world.step("all-checks.yml", "wait", "Wait for the other workflows and CodeQL",
                                     {"GH_TOKEN": "t", "SHA": "c" * 40, "DRAFT": "false", "FORK": fork})
        check(f"All checks and CodeQL, {what}", (status == 0) == (says == "passed") and says in text, text)


def codeql(world):
    """Which results of CodeQL let a pull request in."""
    script = ".github/scripts/codeql-result.sh " + "c" * 40

    def run(status, conclusion, title=""):
        world.state["runs"] = [] if status is None else [
            {"id": 1, "path": "dynamic/github-code-scanning/codeql", "status": status, "created_at": "2026-12-23T00:00:00Z"}]
        world.state["codeql"] = [] if conclusion == "none" else [
            {"app": {"slug": "github-advanced-security"}, "conclusion": conclusion, "html_url": "https://github.com",
             "output": {"title": title}}]
        world.write()
        return world.run(script, {"GH_TOKEN": "t"})[:2]
    for what, passes, says, seen in (
            ("an analysis that found nothing", True, "CodeQL: success", ("completed", "success")),
            ("an analysis that found a problem", False, "1 new alert", ("completed", "failure", "1 new alert")),
            ("an analysis without its result", False, "no result", ("completed", "none")),
            ("a language without a result", False, "neutral", ("completed", "neutral")),
            ("an analysis that never started", False, "did not start", (None, "none")),
            ("an analysis that never ends, with an early result", False, "did not finish", ("in_progress", "success"))):
        status, text = run(*seen)
        check(f"CodeQL, {what}", (status == 0) == passes and says in text, text)
    world.state["down"] = ["/actions/runs?"]
    check("CodeQL, no answer from GitHub", run("completed", "success")[0] != 0)


def changed_screens(world):
    """The screens of our apps that a pull request may change."""
    script = ".github/scripts/changed-screens.sh 1"
    event = world.dir / "event.json"
    env = {"GH_TOKEN": "t", "GITHUB_EVENT_PATH": str(event), "RUNNER_TEMP": str(world.dir)}
    named = "## Screens\n\n- `tools/Backup`: one more button\n"
    for what, wanted, screens, body in (
            ("no change", 0, "", None),
            ("a change the description names", 0, "tools/Backup\n", named),
            ("a change it does not name", 1, "tools/Backup\ntools/Update\n", named),
            ("a change and no description", 1, "tools/Backup\n", None),
            ("a build without its list yet", 3, None, named)):
        world.state["screens"] = screens
        world.write()
        event.write_text(json.dumps({"pull_request": {"body": body}}))
        status, text, _ = world.run(script, env)
        check(f"Changed screens, {what}", status == wanted, text)


def changes_image(world):
    """Which files of a pull request ask for the longer tests of the image."""
    crate = "build_files/first_steps/"
    for files, wanted in (
            ([crate + "src/main.rs"], "true"),
            ([crate + "src/parental_code_check.rs"], "true"),
            (["Containerfile", crate + ".cargo/mutants.toml"], "true"),
            ([crate + ".cargo/config.toml"], "true"),
            (["system_files/etc/hosts"], "true"),
            ([crate + ".cargo/mutants.toml", crate + "src/main_tests.rs", crate + "src/people_check.rs"], "false"),
            (["build_files/99-tests.sh", "tests/vm-lib.sh"], "false")):
        world.state["files"] = "\n".join(files)
        world.write()
        status, text, _ = world.run(".github/scripts/changes-image.sh 1", {"GH_TOKEN": "t"})
        check(f"changes the image: {', '.join(files)}", status == 0 and text.strip() == wanted, text)
    world.state["down"] = ["pr diff"]
    world.write()
    _, text, _ = world.run(".github/scripts/changes-image.sh 1", {"GH_TOKEN": "t"})
    check("changes the image: no list of files", text.strip().endswith("true"), text)


def mutants_total(world):
    """The mutants of a branch are those of its change, which can have none."""
    def total(since, *shards):
        shutil.rmtree(world.dir / "mutants", ignore_errors=True)
        for number in range(5):
            (world.dir / f"mutants/mutants-{number}").mkdir(parents=True)
        for number, found in enumerate(shards):
            outcomes = [{"scenario": "Baseline", "summary": "Success"}]
            for line, each in enumerate(found):
                *named, summary = each.split()
                file = f"core/../src/{named[0] if named else 'a.rs'}"
                outcomes.append({"scenario": {"Mutant": {"file": file, "name": f"{file}:{line}:1: x"}}, "summary": summary})
            # download-artifact makes no folder for a single one
            folder = world.dir / ("mutants" if len(shards) == 1 else f"mutants/mutants-{number}")
            (folder / "outcomes.json").write_text(json.dumps({"outcomes": outcomes}))
        return world.step("test-measures.yml", "mutants-total", "Total", {"SINCE": since})[:2]
    caught, missed = ["CaughtMutant"], ["MissedMutant"]
    hours, other = ["hours.rs CaughtMutant"] * 4, ["b.rs CaughtMutant"] * 4
    for what, passes, seen in (
            ("all of them, nine noticed out of ten", True, ("", caught * 3600, missed * 400)),
            ("all of them, one more missed", False, ("", caught * 3600, missed * 401)),
            ("all of them, some never tried", False, ("", caught * 1800, caught * 1800)),
            ("all of them, a file under the floor", False, ("", caught * 4000, [*other, "b.rs MissedMutant"])),
            ("all of them, a file that has a lower one", True, ("", caught * 4000, [*hours, "hours.rs MissedMutant"])),
            ("all of them, a file under its lower one", False, ("", caught * 4000, [*hours, *["hours.rs MissedMutant"] * 2])),
            ("all of them, none tested", False, ("", [], [])),
            ("all of them, no outcome", False, ("",)),
            ("those of a change", True, ("origin/main", caught)),
            ("a change with none that builds", True, ("origin/main", ["Unviable"])),
            ("a change without any", True, ("origin/main",))):
        status, text = total(*seen)
        check(f"mutants, {what}", (status == 0) == passes, text)
    # Named, without a floor: one job has them, or two
    for shards in ([missed], [["Unviable"], missed]):
        status, text = total("origin/main", *shards)
        check("mutants, one missed in a change", status == 0 and "missed: a.rs:0:1" in text and "0.00 %" in text, text)


def lines_covered(world):
    """The floors of tests/coverage.py, with made-up reports on three files of the repository."""
    src = ROOT / "build_files/first_steps/src"
    files = {"root": src / "hours.rs", "windowless": src / "extract.rs", "window": src / "help.rs"}
    full = {"root": (9900, 10000), "windowless": (16000, 17000), "window": (30000, 34000)}

    def measure(**lines):
        report = "".join(
            f"SF:{file}\n" + "".join(f"DA:{10 ** 6 + n},{int(n < covered)}\n" for n in range(count)) + "end_of_record\n"
            for name, file in files.items() for covered, count in [lines.get(name, full[name])])
        found = subprocess.run([sys.executable, "-I", ROOT / "tests/coverage.py", "--check"], input=report,
                               capture_output=True, text=True, check=False)
        return found.returncode, found.stdout + found.stderr
    for what, passes, lines in (
            ("everything", True, {}),
            ("the root programs under their floor", False, {"root": (8900, 10000)}),
            ("part of the root programs only", False, {"root": (9000, 9000)}),
            ("part of the windowless code only", False, {"windowless": (15000, 15000), "window": (36000, 36000)}),
            ("part of the windows only", False, {"window": (20000, 20000)}),
            ("nothing", False, dict.fromkeys(files, (0, 0)))):
        status, text = measure(**lines)
        check(f"lines covered, {what}", (status == 0) == passes and "Whole workspace" in text, text)


def mutants_recipe(world):
    """`just mutants`, which the test measures use too, with a stand-in for cargo mutants."""
    lines = (ROOT / "Justfile").read_text().splitlines()
    first = next(i for i, line in enumerate(lines) if line.startswith("mutants "))
    recipe = "\n".join(line.removeprefix("    ") for line in lines[first + 1:lines.index("", first)])
    work, git = world.dir / "work", world.git
    crate = work / "build_files/first_steps"
    (crate / "src").mkdir(parents=True)
    (work / "tests").mkdir()
    shutil.copy(ROOT / "tests/mutants.py", work / "tests")
    source = crate / "src/a.rs"
    source.write_text("one\n")
    git("init", "-q", "-b", "main", str(work))
    git("-C", str(work), "add", ".")
    git("-C", str(work), "commit", "-qm", "one")
    git("-C", str(work), "checkout", "-qb", "change")
    source.write_text("one\ntwo\n")
    git("-C", str(work), "commit", "-qam", "two")
    git("-C", str(work), "checkout", "-q", "main")
    (crate / "src/b.rs").write_text("three\n")
    git("-C", str(work), "add", ".")
    git("-C", str(work), "commit", "-qm", "three")
    git("-C", str(work), "checkout", "-q", "change")
    cargo = world.dir / "bin/cargo"
    cargo.write_text('#!/usr/bin/bash\necho "cargo $* memory $(ulimit -v)"\nexit "${ENDS}"\n')
    cargo.chmod(0o755)

    def run(since, ends="0"):
        text = recipe
        for name, value in {"jobs": "3", "since": since, "more": "--shard 1/5", "justfile_directory()": str(work)}.items():
            text = text.replace(f"{{{{ {name} }}}}", value)
        return world.run(text, {"ENDS": ends}, work)[:2]
    status, text = run("")
    check("just mutants, all of them", status == 0 and "--in-diff" not in text and "--shard 1/5" in text
          and "memory 4194304" in text, text)
    for ends, passes in (("2", True), ("3", True), ("1", False), ("4", False), ("70", False)):
        check(f"just mutants, cargo mutants ends with {ends}", (run("", ends)[0] == 0) == passes)
    status, text = run("main")
    change = (work / "output/since.diff").read_text()
    check("just mutants, those of a branch", status == 0 and "--in-diff" in text and "+two" in change
          and "three" not in change and "+++ b/core/../src/a.rs" in change, (text, change))


def failure_issue(world):
    action = yaml.safe_load((ROOT / ".github/actions/failure-issue/action.yml").read_text())
    script = action["runs"]["steps"][0]["run"]
    title = "CI failure: Build image"
    world.state["issues"].append({"number": 1, "title": title, "user": "someone", "state": "open", "comments": []})
    world.write()

    def report(result, **env):
        status, text, _ = world.run(script, {"RESULT": result, "GH_TOKEN": "t", "DEFAULT_BRANCH": "main",
                                             "GITHUB_REF": "refs/heads/main", **env})
        check(f"the report of a run that is {result} works", status == 0, text)
        return [i for i in world.state["issues"] if i["user"] == "bot"]
    check("a run that passes opens nothing", report("success") == [])
    for ref in ("refs/pull/7/merge", "refs/heads/work"):
        check(f"a failure on {ref} opens nothing", report("failure", GITHUB_REF=ref) == [])
    mine = report("failure")
    check("a failure opens an issue for the maintainers, whoever else used its title",
          len(mine) == 1 and mine[0]["title"] == title and mine[0]["assignee"], mine)
    mine = report("cancelled")
    check("a second one comments on it", len(mine) == 1 and "time limit" in mine[0]["comments"][0], mine)
    world.state["issues"][-1]["assignee"] = None
    world.write()
    mine = report("failure")
    check("... and assigns it again when nobody is", len(mine[0]["comments"]) == 2 and mine[0]["assignee"], mine)
    mine = report("success", GITHUB_REF="refs/heads/work")
    check("a run of a branch closes nothing", mine[0]["state"] == "open", mine)
    mine = report("success")
    check("a run that passes closes it, and no other", mine[0]["state"] == "closed"
          and world.state["issues"][0]["state"] == "open", world.state["issues"])
    world.state["unknown_people"] = [mine[0]["assignee"]]
    world.write()
    mine = report("failure")
    check("an issue opens even when nobody can be assigned", len(mine) == 2 and not mine[1]["assignee"], mine)


def secrets():
    flows = {f.name: yaml.safe_load(f.read_text()) for f in sorted(FLOWS.glob("*.yml"))}
    # Jobs that a call never runs (their condition): run by hand on main
    never_called = {("build-live-iso.yml", "publish")}

    def used(name, job):
        found = re.findall(r"secrets\.([A-Z0-9_]+)", json.dumps(flows[name]["jobs"][job]))
        return set(found) - {"GITHUB_TOKEN"} if (name, job) not in never_called else set()
    for name, flow in flows.items():
        for job, data in flow["jobs"].items():
            called = str(data.get("uses", "")).removeprefix("./.github/workflows/")
            if called not in flows:
                continue
            needs = set().union(*(used(called, j) for j in flows[called]["jobs"]))
            # "on" is a boolean for YAML 1.1
            declared = set((flows[called][True]["workflow_call"] or {}).get("secrets") or {})
            check(f"{called} declares the secrets it uses", needs <= declared, needs - declared)
            check(f"{name}, {job}: passes {called} its secrets", needs <= set(data.get("secrets") or {}), needs)


def artifact_faults(flows):
    """The artifacts of an ISO that a job looks for under a name that no job
    gives them. The build and the publishing are in two workflows."""
    def names(action):
        for name in ("build-live-iso.yml", "promote-stable.yml"):
            for title, job in flows[name]["jobs"].items():
                for step in job.get("steps", []):
                    if step.get("uses", "").startswith(f"actions/{action}-artifact@"):
                        given = step["with"].get("name") or step["with"]["pattern"]
                        yield f"{name}, {title}", re.sub(r"\$\{\{.*?\}\}", "X", given)
    given = {name for _, name in names("upload")}
    faults = []
    for where, wanted in names("download"):
        # {a,b}: each of them must be there
        start, one_of, end = re.fullmatch(r"([^{]*)(?:\{(.*)\})?(.*)", wanted).groups()
        faults += [f"{where}: nothing uploads {start}{part}{end}" for part in (one_of or "").split(",")
                   if not fnmatch.filter(given, f"{start}{part}{end}")]
    return faults


def artifacts():
    real = {name: yaml.safe_load((FLOWS / name).read_text()) for name in ("build-live-iso.yml", "promote-stable.yml")}
    check("each artifact of an ISO is found under the name it was given", not artifact_faults(real), artifact_faults(real))
    for name, title, job in (("build-live-iso.yml", "Upload the attested SBOM", "attest-sbom"),
                             ("build-live-iso.yml", "Upload the SBOM", "build"),
                             ("build-live-iso.yml", "Download the attested SBOMs", "release-files"),
                             ("promote-stable.yml", "Download the attested SBOMs", "release-files")):
        changed = copy.deepcopy(real)
        given = next(step for step in changed[name]["jobs"][job]["steps"] if step.get("name") == title)["with"]
        key = "name" if "name" in given else "pattern"
        given[key] = given[key].replace("sbom", "list")
        check(f"{name}: another name in \"{title}\" is refused", artifact_faults(changed))


# What the jobs that hold the token of a provenance use: nothing that builds
SIGNERS = {"actions/attest", "actions/checkout", "actions/download-artifact", "actions/upload-artifact",
           "docker/login-action", "sigstore/cosign-installer"}
BUILDS = re.compile(r"(?<![\w.-])(just|podman|buildah|docker|cargo|rustc|gcc|make|dnf5?|npm|npx|node|python3?|(ba)?sh)\b"
                    r"|(?!\.github/scripts/retry\.sh)(?<![\w./-])[\w./-]+\.(sh|py)\b")
# The ISOs made for a tag given by hand are tested, not attested ("attest"
# below). The two others change no image
BY_HAND = {"promote-stable.yml": {"source_tag", "skip_tests", "highlights"}}
# Their provenance names the event, not what came with it
EVENTS = {"pull_request", "push", "schedule", "workflow_call", "workflow_dispatch"}
MAIN = "${{ github.event_name != 'pull_request' && github.ref == format('refs/heads/{0}', github.event.repository.default_branch) }}"


# On main, computers installed from the ISOs follow stable
FOLLOW_TAG = "github.ref == format('refs/heads/{0}', github.event.repository.default_branch) && 'stable' || 'testing'"


def rights(job):
    return {right for right, level in (job.get("permissions") or {}).items() if level == "write"}


def provenance_faults(flows):
    """What GitHub's provenance would not tell of an image or ISO, or what
    could forge it (docs/maintaining.md, "Signing and secrets")."""
    faults = [f"{name}: rights for every job" for name, flow in flows.items() if flow.get("permissions") != {}]
    for name, flow in flows.items():
        if not any("attestations" in rights(job) for job in flow["jobs"].values()):
            continue
        by_hand = (flow[True].get("workflow_dispatch") or {}).get("inputs") or {}
        faults += [f"{name}: the provenance does not say that a run had the input {each}"
                   for each in set(by_hand) - BY_HAND.get(name, set())]
        faults += [f"{name}: the provenance does not say what came with {each}" for each in set(flow[True]) - EVENTS]
        # Outside its jobs, for all of them
        parts = {"env": {"env": flow.get("env")}, **flow["jobs"]}
        for title, job in parts.items():
            where = f"{name}, {title}"
            if not re.fullmatch(r"ubuntu-(\d\d\.04|latest)", job.get("runs-on", "ubuntu-latest")):
                faults.append(f"{where}: not on a runner of GitHub's")
            # A job that calls a workflow hands the secrets over in "secrets"
            steps = job.get("steps", [])
            read = " ".join([*re.findall(r"\$\{\{.*?\}\}", json.dumps({k: v for k, v in job.items() if k != "secrets"})),
                             *(str(each.get("if", "")) for each in (job, *steps))])
            if job.get("environment") != "release" and re.search(r"\b(vars|secrets)\b(?!\.GITHUB_TOKEN)", read):
                faults.append(f"{where}: the provenance does not say which variable or secret it read")
            for step in steps:
                used, run = step.get("uses", "").split("@")[0], re.sub(r"(?m)^\s*#.*", "", step.get("run", ""))
                if rights(job) & {"attestations", "id-token"} and (used not in SIGNERS | {""} or BUILDS.search(run)):
                    faults.append(f"{where}: {step.get('name')}, beside the token that signs the provenance")
                cached = "cache" in used or (step.get("with") or {}).get("cache")
                if name in ("build-image.yml", "build-live-iso.yml") and cached:
                    faults.append(f"{where}: {step.get('name')}, from a cache that any run on main can write to")
    if flows["promote-stable.yml"]["jobs"]["iso"]["with"].get("attest") != "${{ inputs.source_tag == '' }}":
        faults.append("promote-stable.yml: the ISOs of a tag given by hand are attested")
    tags = {name: flows["build-live-iso.yml"]["env"].get(name) for name in ("FOLLOW_TAG", "IMAGE_TAG")}
    if tags != {"FOLLOW_TAG": f"${{{{ {FOLLOW_TAG} }}}}", "IMAGE_TAG": f"${{{{ inputs.image_tag || ({FOLLOW_TAG}) }}}}"}:
        faults.append("build-live-iso.yml: the ISOs of main are not those of stable, or of the tag asked for")
    if [step["with"].get("verify") for step in flows["build-image.yml"]["jobs"]["build"]["steps"]
            if step.get("uses") == "./.github/actions/helper-stages"] != [MAIN]:
        faults.append("build-image.yml: main takes helper stages from the cache without their attestation")
    # Mozilla's key: for the runs that a person starts, nothing else
    for name, flow in flows.items():
        if "mozilla" in str([job.get("environment") for job in flow["jobs"].values()]) or "secrets.AMO_" in str(flow):
            if name != "sign-addon.yml" or set(flow[True]) != {"workflow_dispatch"}:
                faults.append(f"{name}: sends to Mozilla what nobody asked to send")
    return faults


def provenance():
    real = {f.name: yaml.safe_load(f.read_text()) for f in sorted(FLOWS.glob("*.yml"))}
    check("the provenance says all of what made an image or ISO", not provenance_faults(real), provenance_faults(real))

    def build(flows):
        return flows["build-image.yml"]["jobs"]["build"]

    def stages(flows):
        return next(step for step in build(flows)["steps"] if step.get("uses") == "./.github/actions/helper-stages")["with"]

    def signs(flows, **step):
        flows["build-image.yml"]["jobs"]["sign"]["steps"].append({"name": "Build", **step})
    # Each rule finds what it is there for
    for what, change in (
            ("rights for every job", lambda flows: flows["build-image.yml"].update(permissions={"attestations": "write"})),
            ("an input", lambda flows: flows["build.yml"][True].update(workflow_dispatch={"inputs": {"base": {}}})),
            ("another event", lambda flows: flows["build.yml"][True].update(repository_dispatch=None)),
            ("a variable", lambda flows: flows["build-image.yml"].update(env={"BASE": "${{ vars.BASE }}"})),
            ("all variables", lambda flows: build(flows).update(env={"ALL": "${{ toJSON(vars) }}"})),
            ("a secret", lambda flows: build(flows).update(env={"BASE": "${{ secrets['BASE'] }}"})),
            ("a variable in a condition", lambda flows: build(flows)["steps"].append({"if": "vars.BASE != ''", "run": "true"})),
            ("another runner", lambda flows: build(flows).update({"runs-on": "ubuntu-ours"})),
            ("the token in the build", lambda flows: flows["build-live-iso.yml"]["jobs"]["build"]["permissions"].update(
                {"id-token": "write"})),
            ("a build in a signing job", lambda flows: signs(flows, run="just build")),
            ("a program by its path in a signing job", lambda flows: signs(flows, run="/usr/bin/podman build .")),
            ("a script in a signing job", lambda flows: signs(flows, run="build_files/build.sh")),
            ("an action in a signing job", lambda flows: signs(flows, uses="someone/build@v1")),
            ("a cache of our own", lambda flows: build(flows)["steps"].append({"uses": "actions/cache/restore@v6"})),
            ("the cache of an action", lambda flows: build(flows)["steps"].append(
                {"uses": "actions/setup-node@v6", "with": {"cache": "npm"}})),
            ("the ISOs of any tag", lambda flows: flows["promote-stable.yml"]["jobs"]["iso"]["with"].update(attest=True)),
            ("testing in the ISOs of main", lambda flows: flows["build-live-iso.yml"]["env"].update(FOLLOW_TAG="testing")),
            ("stages not checked", lambda flows: stages(flows).pop("verify")),
            ("stages checked elsewhere", lambda flows: stages(flows).update(verify=MAIN.replace("==", "!="))),
            ("Mozilla after a push", lambda flows: flows["sign-addon.yml"][True].update(push=None)),
            ("Mozilla's key elsewhere", lambda flows: flows["lint.yml"]["jobs"]["lint"].update(environment="mozilla"))):
        changed = copy.deepcopy(real)
        change(changed)
        check(f"provenance: {what} is refused", provenance_faults(changed))


CHECK = ".github/scripts/check-inputs.sh"
# For each form that a typed value can have, some that it has and some that
# would do harm or nothing
TYPED = {
    "tag": (["stable", "45.20261220.1", "stable-20261117"],
            ["a b", "../stable", "sha256:abc", "stable\n", "x\n::set-output name=a::b", "$(id)", "-x", "é", "a" * 129]),
    "branch": (["main", "claude/theme-2.0", "a_b"],
               ["-x", "a..b", "a/", "a//b", "a.lock", "a b", "a;id", "main\n", "a?ref=b", "$(id)", "refs/heads/" + "a" * 200]),
    "run": (["52062852897"], ["0", "-1", "1.5", "0x1f", "12 34", "12\n", "../1", "1" * 20]),
    "languages": (['["en"]', '["en", "fr"]', '["de","pt_BR"]'],
                  ["en", "[]", '["en",]', '["en"]\n', '["en", {"a": 1}]', '["$(id)"]', '["en"], "x": ["y"]']),
    "words": (["faults", "accounts two-machines"], ["a;id", "a  b", " a", "a\n", "$(id)", "A", "../a"]),
    "text": (["- A **new** theme, `ujust`\n- Été à 100 %\n"], ["a\x1b[31m", "a\x07", "a <!-- highlights:end --> b"]),
}


def text_inputs(flow):
    """The inputs of its form that hold any text: GitHub refuses the other
    values of a choice or a boolean itself."""
    asked = (flow[True].get("workflow_dispatch") or {}).get("inputs") or {}
    return {name for name, what in asked.items() if (what or {}).get("type", "string") not in ("boolean", "choice")}


def checked_inputs(steps):
    """For each input that a step of these checks: the index of the step, and
    the form it asks for."""
    found = {}
    for index, step in enumerate(steps):
        # Without a condition, and with nothing that hides its failure
        if set(step) == {"name", "env", "run"} and step["run"].split()[0] == CHECK:
            for pair in step["run"].split()[1:]:
                variable, form = pair.split("=")
                name = re.fullmatch(r"\$\{\{ inputs\.([\w-]+) \}\}", step["env"].get(variable, ""))
                # Any text passes for the one that is a text
                if name and form in TYPED and (form == "text") == (name[1] == "highlights"):
                    found[name[1]] = index, form
    return found


def expressions(part):
    """What GitHub computes in a part of a workflow, a job or a step."""
    return " ".join(re.findall(r"\$\{\{.*?\}\}", json.dumps(part)) + [str(s.get("if", "")) for s in part.get("steps", [])])


def goes_on(part):
    """Its condition holds after a failure too."""
    return re.search(r"\b(always|cancelled|failure)\(", str(part.get("if", "")))


def typed_faults(flows):
    """Values typed by hand that something uses before they are checked."""
    faults = []
    for name, flow in flows.items():
        jobs = flow["jobs"]
        # A job that may pass without its check, or not run at all, checks nothing
        checked = {job: checked_inputs(data.get("steps", [])) for job, data in jobs.items()
                   if "continue-on-error" not in data and re.match(
                       r"$|github\.event_name != '(?!workflow_dispatch')\w+'(\s*\|\||$)", str(data.get("if", "")))}

        def behind(job, others):
            needs = jobs[job].get("needs", [])
            return {n for n in ([needs] if isinstance(needs, str) else needs) if n in others or behind(n, others)}
        for each in text_inputs(flow):
            # This input, all of them, or the event that holds them
            uses = re.compile(rf"\binputs\b(?!\.(?!({re.escape(each)}(?![\w-])|\*))|-)"
                              r"|\bgithub\.event(?![\w.-])|\bgithub\s*\)", re.IGNORECASE)
            at = {job for job, found in checked.items() if each in found}
            if not at:
                faults.append(f"{name}: nothing checks {each}")
            # Its name in the list of runs is only shown
            if uses.search(expressions({k: v for k, v in flow.items() if k not in ("jobs", "run-name", True)})):
                faults.append(f"{name}: {each} is used for every job")
            for job, data in jobs.items():
                steps, first = data.get("steps", []), checked[job][each][0] if job in at else None
                if job in at:
                    early = {**data, "steps": steps[:first] + [step for step in steps[first + 1:] if goes_on(step)]}
                else:
                    # A condition alone only compares it
                    waits = behind(job, at)
                    passed = any(f"needs.{n}.result == 'success'" in str(data.get("if", "")) for n in waits)
                    early = data if not waits or goes_on(data) and not passed else {}
                if uses.search(expressions({k: v for k, v in early.items() if k != "if"})):
                    faults.append(f"{name}, {job}: uses {each} before {CHECK} looks at it")
    return faults


def typed(world):
    real = {f.name: yaml.safe_load(f.read_text()) for f in sorted(FLOWS.glob("*.yml"))}
    check("what is typed by hand is checked before its use", not typed_faults(real), typed_faults(real))
    # The steps themselves, with one value at a time, the others left empty
    for name, flow in real.items():
        for job, data in flow["jobs"].items():
            steps = data.get("steps", [])
            for each, (index, form) in checked_inputs(steps).items():
                step = steps[index]
                variable = next(k for k, v in step["env"].items() if v == f"${{{{ inputs.{each} }}}}")
                for values, wanted in zip(TYPED[form], (0, 1)):
                    for value in ["", *values] if not wanted else values:
                        code, said, _ = world.run(step["run"], dict.fromkeys(step["env"], "") | {variable: value})
                        check(f"{name}: {each} {'takes' if not wanted else 'refuses'} {value!r}", code == wanted, said)
                        check(f"{name}: {each}, one line about {value!r}", said.count("\n") == wanted
                              and (not wanted or said.startswith(f"::error::{variable} ")), said)

    def steps(flows, name, job):
        return flows[name]["jobs"][job]["steps"]

    def look(flows, name, job):
        return next(step for step in steps(flows, name, job) if CHECK in step.get("run", ""))
    for what, change in (
            ("a value nobody checks", lambda flows: flows["build.yml"][True].update(workflow_dispatch={"inputs": {"base": {}}})),
            ("one left out", lambda flows: look(flows, "test-update.yml", "images").update(run=f"{CHECK} FROM_TAG=tag")),
            ("another value", lambda flows: look(flows, "pages.yml", "build")["env"].update(REF="${{ github.ref }}")),
            ("an unknown form", lambda flows: look(flows, "pages.yml", "build").update(run=f"{CHECK} REF=ref")),
            ("a check with a condition", lambda flows: look(flows, "pages.yml", "build").update({"if": "false"})),
            ("a check that may fail", lambda flows: look(flows, "pages.yml", "build").update({"continue-on-error": True})),
            ("a use before the check", lambda flows: steps(flows, "pages.yml", "build").insert(
                0, {"run": "echo ${{ inputs.ref }}"})),
            ("all values before the check", lambda flows: steps(flows, "pages.yml", "build").insert(
                0, {"run": "echo '${{ toJSON(inputs) }}'"})),
            ("a use for every job", lambda flows: flows["pages.yml"].update(env={"REF": "${{ inputs.ref }}"})),
            ("the whole event before the check", lambda flows: steps(flows, "pages.yml", "build").insert(
                0, {"run": "echo '${{ toJSON(github.event) }}'"})),
            ("each value before the check", lambda flows: steps(flows, "pages.yml", "build").insert(
                0, {"run": "echo '${{ join(INPUTS.*) }}'"})),
            ("a use after a check that failed", lambda flows: steps(flows, "pages.yml", "build").append(
                {"if": "always()", "run": "echo ${{ inputs.ref }}"})),
            ("any text for a tag", lambda flows: look(flows, "promote-stable.yml", "pick").update(
                run=f"{CHECK} SOURCE_TAG=text HIGHLIGHTS=text")),
            ("a job that may fail", lambda flows: flows["pages.yml"]["jobs"]["build"].update({"continue-on-error": True})),
            ("a check left out by hand", lambda flows: flows["test-journeys.yml"]["jobs"]["pick"].update(
                {"if": "github.event_name == 'pull_request'"})),
            ("a job that starts all the same", lambda flows: flows["test-journeys.yml"]["jobs"]["journeys"].update(
                {"if": "always() && needs.pick.result != 'failure'"})),
            ("a job that does not wait", lambda flows: flows["test-update.yml"]["jobs"]["update_test"].pop("needs"))):
        changed = copy.deepcopy(real)
        change(changed)
        check(f"typed by hand: {what} is refused", typed_faults(changed))


def value(expression, known):
    """What GitHub computes from an expression of these workflows, with what
    is known of the run: anything else is empty."""
    text = str(expression).strip().removeprefix("${{").removesuffix("}}").strip()
    text = re.sub(r"!(?!=)", " not ", text.replace("&&", " and ").replace("||", " or "))
    text = re.sub(r"\b(?:github|inputs|needs)\.[\w.-]+", lambda name: f"known.get({name[0]!r})", text)
    return eval(f"({text})", {"known": known, "cancelled": lambda: known.get("cancelled", False), "always": lambda: True,
                              "format": lambda form, *what: form.format(*what)})


# A run of each kind, as its expressions see it
REPO, MAIN_REF = "sterenn-os/sterenn", "refs/heads/main"
RUN = {"github.repository": REPO, "github.event.repository.default_branch": "main", "github.ref": MAIN_REF,
       "inputs.image_suffix": "", "needs.version.outputs.changes_image": "true", "needs.helpers.result": "success"}
READY = RUN | {"github.event_name": "pull_request", "github.ref": "refs/pull/5/merge",
               "github.event.pull_request.head.repo.full_name": REPO, "github.event.pull_request.title": "Area: Change",
               "github.event.pull_request.draft": False}
DRAFT = READY | {"github.event.pull_request.draft": True}
FORK = READY | {"github.event.pull_request.head.repo.full_name": "someone/sterenn"}
MERGED, DAILY = RUN | {"github.event_name": "push"}, RUN | {"github.event_name": "schedule"}
BRANCH = RUN | {"github.event_name": "workflow_dispatch", "github.ref": "refs/heads/change"}


def draft_faults(flows):
    """Tests that a draft leaves out and that could be missing at the merge,
    and what "All checks" could take for a pass."""
    faults = []
    build, image, gate = flows["build.yml"], flows["build-image.yml"], flows["all-checks.yml"]["jobs"]
    # GitHub counts a job left out as passed
    if [job.get("if") for job in gate.values()] != [None]:
        faults.append("all-checks.yml: the job that the rule on main requires can be left out")
    wait = next(step for step in gate["wait"]["steps"] if "all-checks.sh" in step.get("run", ""))["env"]
    boot = next(step for step in image["jobs"]["build"]["steps"] if step.get("name") == "Boot test")["env"]["BOOT_TEST"]
    update = flows["test-update.yml"]
    mark = re.search(r'startswith\("(.+?)"\)', (ROOT / ".github/scripts/all-checks.sh").read_text())[1]
    title = f"{mark}Area: Change"
    # Each expression, and what it gives on a draft, once ready, after a
    # merge, every day and by hand on a branch
    for what, expression, wanted in (
            ("the name of the check", gate["wait"]["name"], ("Checks of the draft", *["All checks"] * 4)),
            ("what all-checks.sh knows of a draft", wait["DRAFT"], (True, False, None, None, None)),
            ("the boot test", boot, ("short", "full", "short", "full", "full")),
            ("the journeys", build["jobs"]["journeys"]["if"], (False, True, True, True, True)),
            ("the update from stable", build["jobs"]["update"]["if"], (False, True, True, True, True)),
            ("the update test", update["jobs"]["update_test"].get("if", True), (False, True, True, True, True)),
            ("the title of a build", build.get("run-name"), (title, "", "", "", "")),
            ("the title of an update test", update.get("run-name"), (title, "", "", "", ""))):
        given = tuple(value(expression, known) for known in (DRAFT, READY, MERGED, DAILY, BRANCH))
        if given != wanted:
            faults.append(f"{what}: {given}, not {wanted}")
    if [value(wait["FORK"], known) for known in (READY, FORK, BRANCH)] != [False, True, False]:
        faults.append("all-checks.yml: CodeQL's result is not awaited, or is on a fork")
    # The events that start them: one more in the list replaces GitHub's own
    usual = {"opened", "synchronize", "reopened", "ready_for_review"}
    for name, needs in (("build.yml", usual), ("test-update.yml", usual), ("all-checks.yml", usual | {"edited"})):
        missing = needs - set(flows[name][True]["pull_request"].get("types", []))
        faults += [f"{name}: does not start when a pull request is {each}" for each in sorted(missing)]

    def calls(name):
        uses = [str(job.get("uses", "")) for job in flows[name]["jobs"].values()]
        return {name}.union(*(calls(Path(each).name) for each in uses if each.startswith("./")))
    known = calls("build.yml") | {"test-update.yml", "all-checks.yml"}
    faults += [f"{name}: leaves something out on a draft, which nothing here checks" for name, flow in flows.items()
               if "pull_request.draft" in str(flow) and name not in known]
    return faults


def drafts():
    real = {f.name: yaml.safe_load(f.read_text()) for f in sorted(FLOWS.glob("*.yml"))}
    check("what a draft leaves out runs before its merge", not draft_faults(real), draft_faults(real))

    def turned(part, key):
        """The condition on a draft the other way round"""
        text = part[key]
        draft = "github.event.pull_request.draft"
        part[key] = text.replace(f"!{draft}", draft) if f"!{draft}" in text else text.replace(draft, f"!{draft}")
        assert part[key] != text, text

    def step(flows, name, job, word):
        return next(step for step in flows[name]["jobs"][job]["steps"] if word in str(step.get("run", "")))["env"]
    for what, change in (
            ("a condition on the required check", lambda flows: flows["all-checks.yml"]["jobs"]["wait"].update({"if": "true"})),
            ("the required check on a draft", lambda flows: flows["all-checks.yml"]["jobs"]["wait"].update(name="${{ 'All checks' }}")),
            ("a draft that all-checks.sh takes for another", lambda flows: turned(
                step(flows, "all-checks.yml", "wait", "all-checks.sh"), "DRAFT")),
            ("CodeQL never awaited", lambda flows: step(flows, "all-checks.yml", "wait", "all-checks.sh").update(
                FORK="${{ github.event_name == 'pull_request' }}")),
            ("a short boot test before a merge", lambda flows: turned(
                step(flows, "build-image.yml", "build", "vm-boot-test.sh"), "BOOT_TEST")),
            ("no journeys before a merge", lambda flows: turned(flows["build.yml"]["jobs"]["journeys"], "if")),
            ("no update from stable before a merge", lambda flows: turned(flows["build.yml"]["jobs"]["update"], "if")),
            ("no update test before a merge", lambda flows: turned(flows["test-update.yml"]["jobs"]["update_test"], "if")),
            ("a build with the title of the other", lambda flows: turned(flows["build.yml"], "run-name")),
            ("a short test without its title", lambda flows: flows["test-update.yml"].update({"run-name": "''"})),
            ("a ready draft that starts no build", lambda flows: flows["build.yml"][True]["pull_request"].pop("types")),
            ("a push that starts no build", lambda flows: flows["build.yml"][True]["pull_request"]["types"].remove(
                "synchronize")),
            ("an edit that starts no check", lambda flows: flows["all-checks.yml"][True]["pull_request"]["types"].remove(
                "edited")),
            ("another workflow", lambda flows: flows["fuzz.yml"]["jobs"].update(
                more={"if": "!github.event.pull_request.draft"}))):
        changed = copy.deepcopy(real)
        change(changed)
        check(f"drafts: {what} is refused", draft_faults(changed))
    # The mutants of a branch started by hand, all of them on main
    since = real["test-measures.yml"]["env"]["SINCE"]
    given = [value(since, known) for known in (BRANCH, BRANCH | {"inputs.all_mutants": True}, DAILY)]
    check("mutants: those of a branch's change, all of them on main", given == ["origin/main", "", ""], given)


def weekly_by_hand():
    """A weekly test started by hand on main, for `testing`, reports as the weekly one."""
    hand = RUN | {"github.event_name": "workflow_dispatch", "inputs.tag": "testing"}
    for name, tests in (("test-journeys.yml", "journeys"), ("test-system.yml", "system")):
        jobs = yaml.safe_load((FLOWS / name).read_text())["jobs"]
        reads = next(step for step in jobs["pick"]["steps"] if step.get("id") == "testing")["if"]
        for known, wanted in ((DAILY, True), (hand, True), (hand | {"inputs.tag": "stable"}, False),
                              (hand | {"github.ref": "refs/heads/change"}, False), (READY, False)):
            check(f"{name}: which runs are the weekly one", bool(value(reads, known)) == wanted, known)
        report = jobs["report"]
        for event, picked, revision, wanted in (
                ("schedule", "failure", "", True), ("workflow_dispatch", "success", "c", True),
                ("workflow_dispatch", "failure", "c", False), ("workflow_dispatch", "success", "", False),
                ("pull_request", "success", "", False)):
            known = {"github.event_name": event, "needs.pick.result": picked, "needs.pick.outputs.revision": revision}
            check(f"{name}: which runs report", bool(value(report["if"], known)) == wanted, known)
        for picked, passed, whole, wanted in (
                ("success", "success", "true", "success"), ("success", "failure", "true", "failure"),
                ("success", "success", "", "none"), ("success", "failure", "", "failure"),
                ("success", "cancelled", "", "cancelled"), ("failure", "skipped", "", "failure")):
            found = value(report["steps"][-1]["with"]["result"], {
                "needs.pick.result": picked, f"needs.{tests}.result": passed, "needs.pick.outputs.whole": whole})
            check(f"{name}: what a run reports", found == wanted, (picked, passed, whole, found))
        # The week of the issue, by hand too
        weeks = [step["if"] for step in jobs["pick"]["steps"] if step.get("id") == "week"]
        check(f"{name}: the week to do again", weeks == ["steps.testing.outputs.revision != ''"] * (tests == "system"), weeks)
    languages = yaml.safe_load((FLOWS / "test-journeys.yml").read_text())["jobs"]["journeys"]["with"]["languages"]
    for known, wanted in ((DAILY, 8), (hand, 8), (hand | {"inputs.build": True}, 2), (READY, 2),
                          (hand | {"inputs.languages": '["pl"]'}, 1)):
        check("the languages of the journeys", len(json.loads(value(languages, known))) == wanted, known)


def main():
    def run(case):
        with tempfile.TemporaryDirectory() as folder:
            case(World(folder))
    # Side by side: each has a world of its own
    with ThreadPoolExecutor() as pool:
        list(pool.map(run, (sign, publish, update_test, update_test_tags, promote, summary, recall, images_apart,
                            notes_of, no_provenance, release_files, live_iso, stable_outside, site_shots, readme, cosmic_branch, older_journeys,
                            all_checks, all_checks_of_a_pull_request, all_checks_and_codeql, codeql,
                            changed_screens, changes_image, mutants_total, lines_covered, mutants_recipe,
                            failure_issue, typed)))
    secrets()
    artifacts()
    provenance()
    drafts()
    weekly_by_hand()
    for problem in problems:
        print(f"release steps: {problem}")
    print(f"release steps: {checks} checks, {len(problems)} problem(s) found")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
