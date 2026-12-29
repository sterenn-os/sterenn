#!/usr/bin/env python3
"""Runs the steps that only main can run, taken from the workflow files:
sign, publish, promote, recall, the journeys of an older version, release
files, the weekly look at stable, README, failure issues. The
registry and GitHub are stand-ins kept in a file, so a fault in these steps
shows on the pull request that brings it, not at the next promotion.

Also checks that a workflow called by another one gets each secret it uses:
one that is not passed is empty, and the run only fails once on main. And
that the provenance of the images and ISOs still says all of what made them. And
that what a person types in the form of a workflow is checked before its use.

Usage: tests/check-release-steps.py (needs bash, git, jq and PyYAML)
"""
import base64
import copy
import fnmatch
import hashlib
import json
import os
import re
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
import json, os, subprocess, sys
path = os.environ["STATE"]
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
        if "/actions/runs?" in where or "/build.yml/runs?" in where:
            end({"workflow_runs": state["runs"]})
        if "/check-runs?" in where:
            end({"check_runs": state["codeql"]})
        if "/actions/artifacts?" in where:
            end({"artifacts": state["artifacts"]})
        if "/actions/runs/" in where:
            end({"event": state["event"]})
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
        if state["screens"] is None:
            end("no artifact matches any of the names or patterns provided", 1)
        os.mkdir(option("-D"))
        open(option("-D") + "/changed.txt", "w").write(state["screens"])
        end()
    if what == "run download":
        open(option("-D") + "/01-desktop.png", "w").write("run " + args[2])
        end()
    if what == "run view":
        end({"status": "completed", "conclusion": state["all_checks"]})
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
        self.state = {"calls": [], "signed": [], "issues": [], "runs": [], "pulls": [], "unknown_people": [],
                      "down": [], "artifacts": [], "screens": None, "event": "schedule",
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
            self.state["tags"][image] |= {tag: digest for tag in [version, *tags]}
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

    def step(self, flow, job, name, env, cwd=ROOT):
        """Runs a step of a workflow. ENV gives every variable that the step,
        its job and its workflow compute, and no other."""
        data = yaml.safe_load((FLOWS / flow).read_text())
        step = next(s for s in data["jobs"][job]["steps"] if s.get("name") == name)
        given = {}
        for part in (data, data["jobs"][job], step):
            given |= part.get("env") or {}
        computed = {k for k, v in given.items() if "${{" in str(v)}
        assert computed == set(env), f"{flow}, {name}: the step computes {sorted(computed)}, not {sorted(env)}"
        return self.run(step["run"], {k: str(v) for k, v in given.items()} | env, cwd)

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


def pick_env(**more):
    return {"IMAGE_REGISTRY": "ghcr.io/sterenn-os", "SOURCE_TAG": "", "EVENT": "workflow_dispatch", "GH_ACTOR": "a",
            "GH_TOKEN": "t", "NAME": "sterenn", "DEFAULT_BRANCH": "main", **more}


def promote_images(world, picked):
    for image in json.loads(picked["images"]):
        status, text, _ = world.step("promote-stable.yml", "promote", "Promote", {
            "IMAGE_REGISTRY": "ghcr.io/sterenn-os", "GH_ACTOR": "a", "GH_TOKEN": "t", "IMAGE": image["image"],
            "DIGEST": image["digest"], "LEFT": image["stable"] if picked["recall"] == "true" else "",
            "RELEASE_TAG": picked["release_tag"], "VERSION": picked["version"]})
        check(f"{image['name']} is promoted", status == 0, text)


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
    world.state["tags"][STD]["45.20261211"] = world.tag(STD, "45.20261222-dev.abc1234")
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
    note = world.state["releases"][0]["body"]
    check("the release left says so", note.startswith("> [!WARNING]") and note.endswith("old notes\n"), note)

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
    today = datetime.now(timezone.utc).date()
    tuesday = today - timedelta(days=(today.weekday() - 1) % 7)
    for days in (7, 4, 3, 2):
        day = f"{tuesday - timedelta(days=days):%Y%m%d}"
        world.publish(f"45.{day}.10", [day])
    world.write()
    status, text, out = world.step(*pick, pick_env(EVENT="schedule"))
    check("the weekly run takes the build of the Saturday before",
          status == 0 and out["version"] == f"45.{tuesday - timedelta(days=3):%Y%m%d}.10", text)


SPDX = "https://spdx.dev/Document/v2.3"


def release_files(world):
    files = world.dir / "iso-files"
    files.mkdir()
    script = '.github/scripts/release-files.sh "$1" stable-20261220'.replace("$1", str(files))
    env = {"GH_TOKEN": "t", "GH_REPO": "sterenn-os/sterenn", "DEFAULT_BRANCH": "main"}
    status, text, _ = world.run(script, env)
    check("no ISO online, nothing to attach", status == 0 and not world.called("upload"), text)
    for name in ("sterenn-live-amd64", "sterenn-nvidia-live-amd64"):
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
    checked = [call for call in world.called("attestation", "verify")]
    check("each image's provenance names the workflow, the branch and the commit", len(checked) == 2 and all(
        "c" * 40 in call and "refs/heads/main" in call and call[-1] == "--deny-self-hosted-runners"
        and any(word.endswith("/build-image.yml") for word in call) for call in checked), checked)
    check("each ISO's provenance is that of its checksum", len(
        [call for call in world.called("verify-blob-attestation") if "a" * 64 in call]) == 2, world.state["calls"])
    good = copy.deepcopy(world.state)

    def missed(what, wanted, **changes):
        world.state = copy.deepcopy(good) | changes
        status, text = look()
        check(f"stable, {what}: said", status == 1 and wanted in text, text)

    missed("an image without a signature", "is not signed with our key",
           signed=[each for each in good["signed"] if each != world.tag(NV, "stable")])
    missed("an image without a provenance", "has no valid build provenance", down=["gh attestation"])
    missed("an ISO with another provenance", "is not that of the ISO online", down=["verify-blob-attestation"])
    missed("a release without the ISO's provenance", "has no provenance for", down=["release download"])
    missed("images of two versions", "different versions",
           tags={STD: good["tags"][STD], NV: good["tags"][NV] | {"stable": good["tags"][NV]["testing"]}})
    missed("no NVIDIA image", "sterenn-nvidia has no stable",
           tags={STD: good["tags"][STD], NV: {"testing": good["tags"][NV]["testing"]}})
    missed("a release of another version", "does not name the version of stable",
           releases=[{"tagName": "stable-20261221", "name": "F45.20261221", "body": ""}])
    readme.write_text("In the current `stable` image (Sterenn OS Polaris, F45.20261213):\n")
    missed("a README of another version", "The README does not name")
    (isos / "sterenn-live-amd64.iso.sha256").unlink()
    missed("an ISO that is not online", "sterenn-live-amd64.iso has no checksum online")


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

    def built_from():
        return world.step("test-journeys.yml", "pick", "Read what testing was built from", {})
    status, text, out = built_from()
    check("the weekly journeys are those of testing's commit", status == 0 and out.get("revision") == "c" * 40, (text, out))
    world.state["down"] = ["skopeo"]
    world.write()
    check("the weekly journeys do not guess it when the registry does not answer", built_from()[0] != 0)


def all_checks(world):
    """What "All checks" counts, the README's pull request included."""
    script = ".github/scripts/all-checks.sh " + "c" * 40
    lint = {"GH_TOKEN": "t", "GITHUB_EVENT_NAME": "pull_request"}

    def run(name, conclusion, actor="someone", number=1, created="2026-12-23T00:00:00Z"):
        return {"id": number, "workflow_id": name, "name": name, "path": f".github/workflows/{name}.yml",
                "status": "completed", "conclusion": conclusion, "actor": {"login": actor}, "created_at": created,
                "html_url": "https://github.com"}
    for what, passes, runs in (
            ("runs that passed", True, [run("lint", "success"), run("build", "skipped")]),
            ("a run that failed", False, [run("lint", "failure")]),
            ("a run stopped by a newer one", True, [run("lint", "cancelled", number=2), run("lint", "success")]),
            ("a run stopped alone", False, [run("lint", "cancelled")]),
            ("the held runs of a bot's pull request", True, [run("sign-off", "action_required", "github-actions[bot]")]),
            ("a held run of a person", False, [run("sign-off", "action_required")])):
        world.state["runs"] = runs
        world.write()
        status, text, _ = world.run(script, {"GH_TOKEN": "t", "GITHUB_EVENT_NAME": "workflow_dispatch"})
        check(f"All checks, {what}", (status == 0) == passes, text)
    for what, passes, runs in (("a pull request with its lint", True, [run("lint", "success")]),
                               ("a pull request without its lint", False, [run("build", "success")]),
                               ("a pull request without any run", False, [])):
        world.state["runs"] = runs
        world.write()
        status, text, _ = world.run(script, lint)
        check(f"All checks, {what}", (status == 0) == passes, text)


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
    script = ".github/scripts/changed-screens.sh " + "c" * 40
    event = world.dir / "event.json"
    env = {"GH_TOKEN": "t", "GITHUB_EVENT_PATH": str(event), "RUNNER_TEMP": str(world.dir)}
    named = "## Screens\n\n- `tools/Backup`: one more button\n"
    build = {"id": 1, "conclusion": "success", "created_at": "2026-12-23T00:00:00Z"}
    for what, passes, runs, screens, body in (
            ("no image build", True, [], None, None),
            ("no change", True, [build], "", None),
            ("a change the description names", True, [build], "tools/Backup\n", named),
            ("a change it does not name", False, [build], "tools/Backup\ntools/Update\n", named),
            ("a change and no description", False, [build], "tools/Backup\n", None),
            ("a build without its list", False, [build], None, named)):
        world.state |= {"runs": runs, "screens": screens}
        world.write()
        event.write_text(json.dumps({"pull_request": {"body": body}}))
        status, text, _ = world.run(script, env)
        check(f"Changed screens, {what}", (status == 0) == passes, text)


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


def main():
    def run(case):
        with tempfile.TemporaryDirectory() as folder:
            case(World(folder))
    # Side by side: each has a world of its own
    with ThreadPoolExecutor() as pool:
        list(pool.map(run, (sign, publish, update_test, promote, summary, recall, release_files, stable_outside,
                            site_shots, readme, older_journeys, all_checks, codeql, changed_screens, failure_issue,
                            typed)))
    secrets()
    artifacts()
    provenance()
    for problem in problems:
        print(f"release steps: {problem}")
    print(f"release steps: {checks} checks, {len(problems)} problem(s) found")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
