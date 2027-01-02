#!/usr/bin/bash
# Static checks, run on pull requests (.github/workflows/lint.yml) and by
# `just lint`. Each one below says what it guards. actionlint, zizmor, ruff
# and cargo deny only run when they are installed (the workflow runs them
# separately).
set -euo pipefail
cd "$(dirname "$0")/.."

mapfile -t scripts < <(
    git ls-files '*.sh'
    # Scripts without the .sh extension, found by their #! line
    git ls-files -z system_files iso_files | while IFS= read -r -d '' file; do
        [[ -f "${file}" && ! -L "${file}" ]] || continue
        head -n 1 "${file}" | grep -qE '^#!.*\b(ba)?sh\b' && echo "${file}"
    done
)
echo "shellcheck: ${#scripts[@]} scripts"
shellcheck --severity=warning "${scripts[@]}"

# Rust: the crate roots (rustfmt follows their modules). No build needed.
# A package may keep its sources next to another's (path = "../src/...").
mapfile -t crates < <(git ls-files 'build_files/*/Cargo.toml')
roots=()
for manifest in "${crates[@]}"; do
    dir="${manifest%/Cargo.toml}"
    while IFS= read -r root; do
        roots+=("$(realpath -m --relative-to=. "${dir}/${root}")")
    done < <(sed -n 's/^path = "\(.*\.rs\)"$/\1/p' "${manifest}")
    if [[ -f "${dir}/src/main.rs" ]]; then
        roots+=("${dir}/src/main.rs")
    fi
done
mapfile -t roots < <(printf '%s\n' "${roots[@]}" | sort -u)
# A check that cannot fail, or a test left out without a word, looks like one
# that passes: `|| true` after a check, `#[ignore]` with no reason
if git grep -nE '(^|[ /])(check-[a-z-]+\.(sh|py)|shellcheck|actionlint|zizmor|rustfmt|ruff|cargo (test|clippy|deny|fmt)|[^ ]+\.(sh|py) --(check|self-test|lint))( .*)?\|\| *(true|:)( |$|;|\))' \
    -- '*.sh' '*.yml' Justfile 'Containerfile*'; then
    echo "A check followed by || true never fails: let it, or say why in a condition"
    exit 1
fi
if git grep -nE '#\[ignore\]' -- '*.rs'; then
    echo 'Say why the test is left out: #[ignore = "the reason"]'
    exit 1
fi
roots+=(tests/greeter/*.rs)
echo "rustfmt: ${#roots[@]} crate roots"
rustfmt --edition 2024 --check "${roots[@]}"
# What runs as root (the parental service, the Family folder, the family
# backup, the names in the boot menu, the torrent gate, the login check, the
# linked computers' keys) is built from core/, pam/ and keys/ alone: a new
# crate there is code that runs as root, so it is reviewed and added to this
# list first
python3 -I - <<'EOF'
import sys
import tomllib
from pathlib import Path

APPS = Path("build_files/first_steps")
ALLOWED = {
    "core": {"serde_json"},
    "pam": set(),
    "keys": {"serde_json", "sterenn-core", "curve25519-dalek", "ed25519-dalek", "hmac", "sha2"},
}


def crates(manifest, shared):
    """The crates a manifest names, by their own name when it renames them"""
    for part in (manifest, *manifest.get("target", {}).values()):
        for kind in ("dependencies", "build-dependencies"):
            for name, value in part.get(kind, {}).items():
                value = value if isinstance(value, dict) else {}
                if value.get("workspace"):
                    value = shared[name] if isinstance(shared[name], dict) else {}
                yield value.get("package", name)


shared = tomllib.loads((APPS / "Cargo.toml").read_text())["workspace"]["dependencies"]
found = {folder: set(crates(tomllib.loads((APPS / folder / "Cargo.toml").read_text()), shared)) for folder in ALLOWED}
for folder, names in found.items():
    for crate in sorted(names - ALLOWED[folder]):
        sys.exit(f"{APPS / folder}/Cargo.toml: {crate} would run as root: tests/lint.sh lists the crates allowed there")
assert "sha2" in found["keys"], "the crates of keys/ were not read"
EOF

# The Fedora release the image is built on has a Sterenn OS release name, and
# each name is one word without accents (build_files/release-names)
fedora="$(sed -n 's/^ARG BASE_TAG="\([0-9]*\)"$/\1/p' Containerfile)"
if ! awk -v fedora="${fedora}" '$1 == fedora { found = 1 } END { exit !found }' build_files/release-names; then
    echo "No release name for Fedora ${fedora} in build_files/release-names: add one"
    exit 1
fi
# docs/roadmap.md names the two releases that follow
for next in $((fedora + 1)) $((fedora + 2)); do
    name="$(awk -v fedora="${next}" '$1 == fedora { print $2 }' build_files/release-names)"
    if ! grep -qF "Fedora ${next}, named ${name:?no name for Fedora ${next}}" docs/roadmap.md; then
        echo "docs/roadmap.md: say when Fedora ${next}, named ${name} is planned, and what else the coming year brings"
        exit 1
    fi
done
if grep -v '^#' build_files/release-names | grep -vxE '[0-9]+ [A-Z][a-z]+'; then
    echo "build_files/release-names: one line per Fedora release, its number and one word (Polaris)"
    exit 1
fi
# Every release's star has its constellation for its wallpaper
# (branding/wallpaper/stars.py), and the image's release has its wallpaper
# (release.py), the default one: COSMIC's, for both themes, and the login
# screen's
while read -r _ name; do
    if ! grep -q "^    \"${name}\": ($" branding/wallpaper/stars.py; then
        echo "branding/wallpaper/stars.py: add the stars of ${name}'s constellation"
        exit 1
    fi
done < <(grep -v '^#' build_files/release-names)
release="$(awk -v fedora="${fedora}" '$1 == fedora { print tolower($2) }' build_files/release-names)"
wallpaper="/usr/share/backgrounds/sterenn/sterenn-${fedora}-${release}.jpg"
if [[ ! -s "system_files${wallpaper}" ]]; then
    echo "No wallpaper for the ${release^} release: run branding/wallpaper/build.sh"
    exit 1
fi
for file in system_files/usr/share/cosmic/com.system76.CosmicBackground{,.Dark,.Light}/v1/all \
        Containerfile.helpers Justfile; do
    if ! grep -qF "${wallpaper}" "${file}"; then
        echo "${file}: the default wallpaper is the release's, ${wallpaper}"
        exit 1
    fi
done

# A source file stays short enough to be read in one go: past 1,000 lines, a
# part of it moves to a file of its own (as tools.rs did with tool_list.rs
# and tools_view.rs)
long=0
while IFS= read -r file; do
    lines=$(wc -l <"${file}")
    if ((lines > 1000)); then
        echo "${file}: ${lines} lines, more than 1000: move a part of it to a file of its own"
        long=1
    fi
done < <(git ls-files 'build_files/*/src/*.rs')
((long == 0))

# CONTRIBUTING.md's build steps install what the image build installs for
# the apps (Containerfile.helpers), so that they build on a fresh Fedora
build_packages="$(awk '/dnf5 -y install cargo/,/&&/' Containerfile.helpers \
    | sed 's/&&.*//; s/RUN dnf5 -y install//; s/\\//g' | xargs)"
[[ -n "${build_packages}" ]] || { echo "Containerfile.helpers: no package found"; exit 1; }
doc_packages=" $(grep -m 1 '^sudo dnf install cargo' CONTRIBUTING.md | sed 's/^sudo dnf install//') "
for package in ${build_packages}; do
    [[ "${doc_packages}" == *" ${package} "* ]] \
        || { echo "CONTRIBUTING.md: the dnf line misses ${package} (Containerfile.helpers)"; exit 1; }
done
# So does the development container, which is on the image's Fedora release
# and has the linters of the Lint workflow and the cargo tools of the Fuzzing
# and Test measures workflows, at the same versions
container=.devcontainer/Containerfile
container_words=" $(grep -v '^ *#' "${container}" | tr -s '[:space:]' ' ') "
for package in ${build_packages}; do
    [[ "${container_words}" == *" ${package} "* ]] \
        || { echo "${container}: ${package} is missing (Containerfile.helpers)"; exit 1; }
done
grep -qxF "ARG BASE_TAG=\"${fedora}\"" "${container}" \
    || { echo "${container}: the image is on Fedora ${fedora} (Containerfile)"; exit 1; }
lint_images="$(sed -n 's|^ *uses: docker://\([^ ]*\).*|\1|p' .github/workflows/lint.yml)"
[[ -n "${lint_images}" ]] || { echo ".github/workflows/lint.yml: no image found"; exit 1; }
for image in ${lint_images}; do
    grep -qF "${image}" "${container}" \
        || { echo "${container}: ${image} is missing (.github/workflows/lint.yml)"; exit 1; }
done
measure_tools="$(sed -n 's/^ *tool: \(cargo-[^ ]*\)$/\1/p' .github/workflows/test-measures.yml)"
[[ -n "${measure_tools}" ]] || { echo ".github/workflows/test-measures.yml: no cargo tool found"; exit 1; }
for tool in "cargo-fuzz@$(sed -n 's/^  CARGO_FUZZ_VERSION: "\(.*\)"$/\1/p' .github/workflows/fuzz.yml)" ${measure_tools}; do
    [[ "${container_words}" == *" ${tool} "* ]] \
        || { echo "${container}: ${tool} is missing (.github/workflows)"; exit 1; }
done
# ... the lint's own tools, and Node.js as in the workflows
node="$(sed -n 's/^ *node-version: //p' .github/workflows/*.yml | sort -u)"
for package in ShellCheck just python3-pyyaml cargo-deny "nodejs${node}" "nodejs${node}-npm"; do
    [[ "${container_words}" == *" ${package} "* ]] \
        || { echo "${container}: ${package} is missing (tests/lint.sh, Node.js of .github/workflows)"; exit 1; }
done
# ... and a session in the account made for it, whose cache is the volume
python3 -I - "${container}" .devcontainer/devcontainer.json <<'EOF'
import json, re, sys
container = open(sys.argv[1]).read()
settings = json.loads(re.sub(r"(?m)^\s*//.*$", "", open(sys.argv[2]).read()))
account = re.search(r"(?m)^RUN useradd --create-home (\S+)", container)[1]
cache = f"/home/{account}/.cache"
wanted = {
    "remoteUser": account,
    "build": {"dockerfile": "Containerfile"},
    "mounts": [{"type": "volume", "source": "sterenn-cache-${devcontainerId}", "target": cache}],
}
wrong = [f"{key} is {settings.get(key)}, not {value}" for key, value in wanted.items() if settings.get(key) != value]
wrong += [f"{path} is not in {cache}" for path in re.findall(r"=(/home/[^\s:]+)", container)
          if not path.startswith(f"{cache}/")]
if wrong:
    sys.exit("\n".join(f"{sys.argv[2]}: {line}" for line in wrong))
EOF
mutants_tool="$(grep -m 1 '^cargo-mutants@' <<< "${measure_tools}")"
grep -qF "tool: ${mutants_tool}" .github/workflows/lint.yml \
    || { echo ".github/workflows/lint.yml: ${mutants_tool} is missing (test-measures.yml)"; exit 1; }

# The image enables a socket for each browser that Downloads knows, and
# checks it (the apps' tests cannot: the image builds them without these)
browsers="$(sed -n 's/^ *id: "\([^"]*\)",$/\1/p' build_files/first_steps/src/downloads_browser_list.rs)"
[[ -n "${browsers}" ]] || { echo "downloads_browser_list.rs: no browser found"; exit 1; }
for id in ${browsers}; do
    for script in build_files/50-services.sh build_files/99-tests.sh; do
        grep -qF "${id}" "${script}" || { echo "${script}: no socket for ${id}"; exit 1; }
    done
done

# The cache key of a helper stage (`just helpers-keys`) holds every file the
# stage copies: a change to one that is missing would take the stage from the
# cache, without the tests that read that file
python3 -I - <<'EOF'
import fnmatch, re, subprocess, sys
stages = re.split(r"(?m)^FROM ", open("Containerfile.helpers").read())
keys = open("Justfile").read().split("\nhelpers-keys:\n")[1]
tracked = subprocess.run(["git", "ls-files"], capture_output=True, text=True, check=True).stdout.split()
missing = 0
for stage in stages[1:]:
    name = re.match(r"\S+ AS (\S+)-build", stage)
    if not name:
        continue
    case = re.search(rf"(?ms)^ +{name[1]}\)$(.*?);;", keys)
    wanted = re.sub(r"(?m)^\s*#.*$|['\\]", "", case[1]).split() if case else []
    for copy in re.findall(r"(?m)^COPY (?!--from)((?:.*\\\n)*.*)$", stage):
        for source in copy.replace("\\\n", " ").split()[:-1]:
            for path in (f for f in tracked if fnmatch.fnmatch(f, source) or f.startswith(source + "/")):
                if not any(fnmatch.fnmatch(path, w) or path.startswith(w + "/") for w in wanted):
                    print(f"Justfile: helpers-keys: {path} is copied by the {name[1]} stage and is not in its key")
                    missing += 1
sys.exit(1 if missing else 0)
EOF

# What starts by itself or gives rights says there why (packages and the files
# of Homebrew's image need no reason)
if grep -HnvE '^#|^$| # [^ ]|^([+-] )?(package|brew) ' build_files/image-diff/*.txt; then
    echo "build_files/image-diff: no reason on these lines, after \" # \""
    exit 1
fi

# The NVIDIA image is the standard one with a driver added: what the
# standard image changes in its base, the NVIDIA one changes too. Pull
# requests build the NVIDIA image only when they name it
# (.github/actions/pr-images), so a line missing there would only fail
# main's build.
image_diff() {
    grep -v '^#' "build_files/image-diff/$1" | sed -E 's/[[:space:]]+# .*$//' | grep . | LC_ALL=C sort -u
}
missing="$(LC_ALL=C comm -23 <(image_diff sterenn.txt) <(image_diff sterenn-nvidia.txt))"
if [[ -n "${missing}" ]]; then
    echo "build_files/image-diff/sterenn-nvidia.txt misses these lines of sterenn.txt:"
    echo "${missing}"
    exit 1
fi

# Every unit and script of system_files/ and of the live ISO is named in
# docs/architecture.md
for file in $(git ls-files 'system_files/usr/lib/systemd/system/sterenn-*' \
    'system_files/usr/lib/systemd/user/sterenn-*' 'system_files/usr/libexec/sterenn-*' \
    'system_files/usr/lib/systemd/system-generators/*' 'system_files/usr/bin/sterenn-*' \
    'iso_files/live/sterenn-*' 'iso_files/welcome/sterenn-*' \
    | grep -v '\.svg$'); do
    name="${file##*/}"
    name="${name%.*}"
    grep -qE "${name//./\\.}([^a-z-]|$)" docs/architecture.md \
        || { echo "docs/architecture.md: ${file} is in none of its tables"; exit 1; }
done
# and so is every command-line mode: an option the parsers compare the
# arguments with, a subcommand of the service or of the Family folder
src=build_files/first_steps/src
modes="$(grep -ohE --exclude='*_tests.rs' '(arg == |Some\()"--[a-z-]+"|^ +"--[a-z-]+" =>' "${src}"/*.rs \
    | grep -oE -- '--[a-z-]+')
$(for file in "${src}/parental_daemon.rs" "${src}/family_folder.rs"; do
    sed -En '/^fn (main|command)\(/,/^}/p' "${file}" | grep -oE 'Some\("[a-z-]+"\)' | cut -d'"' -f2
done)"
for mode in ${modes}; do
    grep -qE -- "[\` ]${mode}([\` ]|$)" docs/architecture.md \
        || { echo "docs/architecture.md: the mode ${mode} is in none of its tables"; exit 1; }
done
# and so is what the programs keep in /var/lib/sterenn
for name in $(git grep -hoE '/var/lib/sterenn/[a-z][a-z-]*' -- 'system_files/usr' \
    "${src}/*.rs" ":!${src}/*_tests.rs" | sed 's|.*/||' | sort -u); do
    grep -qE "^\\| .*\`([a-z-]+/)?${name}([\`/.]|$)" docs/architecture.md \
        || { echo "docs/architecture.md: /var/lib/sterenn/${name} is in none of its tables"; exit 1; }
done

# Every module of the apps that draws no window has unit tests, in it or
# beside it (<name>_tests.rs), which `just coverage` measures against the
# floors of tests/coverage.py. Not these: the list of core's modules (core), texts only
# (parental_texts) and the tests' own measure (text_width).
untested=" core parental_texts text_width "
for file in "${src}"/*.rs; do
    name="$(basename "${file}" .rs)"
    [[ "${name}" == *_tests || "${untested}" == *" ${name} "* ]] && continue
    grep -qE '\b(cosmic|iced)::|\bElement<|\bwidget::' "${file}" && continue
    if ! grep -q '#\[test\]' "${file}" && [[ ! -e "${src}/${name}_tests.rs" ]]; then
        echo "${file}: no unit tests (a module without a window comes with its tests)"
        exit 1
    fi
done

# Each capsule's credit, page and license, as capsules.tsv gives them, are in
# the CREDITS file the image ships (capsule/make.py thumbs writes it)
python3 -I - <<'EOF'
import csv
import sys
from pathlib import Path

tsv = Path("build_files/first_steps/capsule/capsules.tsv")
credits = Path("system_files/usr/share/licenses/sterenn-capsule/CREDITS").read_text(encoding="utf-8")
for row in csv.DictReader(tsv.open(encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE):
    block = (f"{row['n']}. {row['title']} ({row['slug']}.jpg)\n   Source: {row['page']}\n"
             f"   Credit: {row['credit']}\n   Licence: {row['licence']}\n")
    if block not in credits:
        sys.exit(f"CREDITS: capsule {row['n']} ({row['slug']}) is not as in capsules.tsv: run capsule/make.py thumbs")
EOF

# A comment stays short too: a block of more than 12 lines is documentation
# (docs/, a script's --help). The files and functions it names are there
python3 -I tests/check-comments.py --self-test
python3 -I tests/check-comments.py

# No new copy of what a shared function or module already holds. What there
# is today is in tests/shared-code.toml
python3 -I tests/check-shared-code.py --self-test
python3 -I tests/check-shared-code.py

# The files copied from other projects are where their list says
python3 -I tests/check-copied-files.py

# Every tr("...") of the apps is in its program's translation template
tests/check-translations.py

# Every place that lists the languages has those of po/LINGUAS
python3 -I tests/check-languages.py

# The apps' windows follow docs/interface.md, where a program can tell
python3 -I tests/check-interface.py

# The Downloads extension asks for no more than it needs, in every language,
# and the image ships it signed by Mozilla, as it is here
python3 -I build_files/downloads_extension/build.py --lint
signed_extension=system_files/usr/share/sterenn/firefox/sterenn-downloads.xpi
if [[ -f "${signed_extension}" ]]; then
    python3 -I build_files/downloads_extension/build.py --check "${signed_extension}"
fi
# Its Chrome Web Store listing: a reason for each permission, every language
python3 -I build_files/downloads_chrome/build.py --lint

# ujust install-dev-tools offers the same list as the tour and Tools
tests/check-dev-tools.py

# The texts Sterenn OS adds to packaged apps' translations keep their
# placeholders, line breaks and mnemonics (the image build merges them)
python3 -I build_files/app_translations/apply.py --check build_files/app_translations

# The COSMIC settings Sterenn OS ships and changes are in the table of
# versions that check-cosmic-version.yml compares with each new COSMIC
tests/check-cosmic-config.sh

# The helpers that run as root through pkexec refuse anything but the
# changes they document (stubs, nothing touches the machine). Every script
# that runs as root has tests, measured each week
tests/check-helpers.sh
tests/shell-mutants.py --scripts

# A new version that never shows the login screen: back to the earlier one
# (stubs too)
tests/check-start-watch.sh
tests/check-update-versions.sh

# The steps that only main runs (sign, publish, promote, recall, release),
# with stand-ins for the registry and GitHub
tests/check-release-steps.py

# The scripts of the session: the documentation opens in the session
# language, "Switch user" never shows the login screen over an unlocked
# session (stubs too)
tests/check-scripts.sh
# ... the terminal's welcome message fits every terminal, and a missing
# command gets a message only when there is something to add
python3 -I tests/check-welcome.py
python3 -I tests/check-command-not-found.py

# The website's links lead to pages and parts that exist, and so do the pages
# the apps open ("?" in Control Center, the tours, the guide launcher)
python3 -I tests/check-site-links.py
# ... and the guide's copy for a computer without internet can be made: the
# image build does it (10-system-files.sh), from the files of the repository
# that the Containerfile gives it
one_page="$(mktemp -d)"
sed -n '/^FROM scratch AS ctx$/,/^FROM /{/^COPY --/d; s/^COPY \([^ ]*\) .*/\1/p}' Containerfile \
    | xargs cp -r --parents -t "${one_page}"
python3 -I "${one_page}/website/guide/one_page.py" "${one_page}/out"
rm -rf "${one_page}"

# The files, links, `just` recipes and `ujust` commands that the documents
# and the guide name exist
python3 -I tests/check-doc-names.py
# `just --list` shows one line of each recipe: its [doc], or a comment of one
# line. Of a longer comment, it would show the end
awk '
    /^#/ { comment++; next }
    /^\[/ { told = told || /^\[(doc\(|private\])/; next }
    /^@?[a-z][a-z0-9_-]*( .*)?:( |$)/ && !/^[^:]*:=/ && !told && comment != 1 {
        print FILENAME ":" FNR ": say in one line what the recipe does, in [doc(\"...\")] below a longer comment"
        wrong = 1
    }
    { comment = 0; told = 0 }
    END { exit wrong }' Justfile

# Every picture, font and data file is ours or credited
# (branding/assets.txt)
python3 -I tests/check-assets.py

# Every screenshot the site shows says what it must show (the boot test
# reads them: tests/check-site-pictures.py)
python3 -I tests/check-site-pictures.py --list

# Every text of the website's pages is translated in every language, and no
# translation is left that no page uses (website/i18n/)
python3 -I website/render.py --check
# The website's text takes the named sizes of style.css (--fs-*), so that the
# pages share one scale. A drawing (svg) keeps its own units
awk '
    /\{/ { rule = $0 }
    {
        line = $0
        while (match(line, /font(-size)?: *[^;}]*/)) {
            size = substr(line, RSTART, RLENGTH)
            if (size ~ /[0-9.](rem|px)/ && rule !~ /svg/) {
                print FILENAME ":" FNR ": " size ": use one of the --fs-* sizes"
                wrong = 1
            }
            line = substr(line, RSTART + RLENGTH)
        }
    }
    END { exit wrong }' website/style.css
# The guide quotes our apps' buttons as they read in each language
python3 -I tests/check-guide-labels.py
# The guide's dock picture numbers each app pinned to the dock, and each
# language lists them under it: as many as the dock has. The picture is cut
# from stable's screenshot, so a pull request's Website check cannot see a
# change to the dock (website/crop.sh)
dock_apps="$(grep -c '^ *"' system_files/usr/share/cosmic/com.system76.CosmicAppList/v1/favorites)"
if ! grep -qE "^dock +desktop +dock:${dock_apps}$" website/guide/images.txt; then
    echo "website/guide/images.txt: the dock has ${dock_apps} apps, give dock:${dock_apps}"
    exit 1
fi
for page in website/guide/*/start.txt; do
    listed="$(awk '/^!shot dock /{ shot = 1; next }
        shot && /^[0-9]+\. /{ n++; next }
        shot && n { exit }
        END { print n + 0 }' "${page}")"
    if (( listed != dock_apps )); then
        echo "${page}: the dock has ${dock_apps} apps, the list under its picture ${listed}"
        exit 1
    fi
done

# The release notes list what changes the system, and only that
python3 -I .github/scripts/release-notes.py --check

# What the check of Fedora's image finds in one that was tampered with
python3 -I tests/check-verify-base.py

# What the image's SBOM gets beside the packages Syft finds, and an ISO's
# beside the image's
python3 -I .github/scripts/sbom-additions.py --self-test
python3 -I .github/scripts/iso-sbom.py --self-test

# A known flaw accepted by name has its reason in the VEX document too
python3 -I .github/scripts/check-vex.py

# Which missing Fedora fixes need a person, and the issue that lists them
python3 -I .github/scripts/fedora-fixes.py --self-test
python3 -I .github/scripts/crate-fixes.py --self-test
python3 -I .github/scripts/upstream-ages.py --self-test

# The exchange with Mozilla that signs our Firefox add-ons, against a stand-in
python3 -I .github/scripts/mozilla-sign.py --self-test

# The pull request title rule holds its own examples
python3 -I tests/check-pr-title.py --self-test

# The screens of our apps that a description names, the fixes that come with
# a test, and the files an update must keep
python3 -I tests/app-screens.py --self-test
python3 -I tests/check-fix-has-test.py --self-test
python3 -I tests/kept-files.py --self-test
python3 -I tests/check-published-state.py --self-test
python3 -I tests/check-programs.py --self-test

# What the system test's lists are compared with (tests/system, looks.py runs
# its own there: it needs Pillow)
for script in hardening network rights starts; do
    python3 -I "tests/system/${script}.py" --self-test
done

# So do the sign-off and personal information rules
python3 -I tests/check-sign-off.py --self-test
python3 -I tests/check-personal-info.py --self-test

if command -v actionlint >/dev/null; then
    SHELLCHECK_OPTS="--severity=warning" actionlint
fi
if command -v zizmor >/dev/null; then
    zizmor --offline --no-progress --min-severity medium .github
fi
# The Python scripts' mistakes (ruff.toml)
if command -v ruff >/dev/null; then
    ruff check --no-cache .
fi
# Each mutant that .cargo/mutants.toml excuses still exists: a line named
# there may have moved. Lists them, builds none
if command -v cargo-mutants >/dev/null; then
    read -ra packages <<< "$(sed -n 's/^ *packages=(\(-p .*\))$/\1/p' Justfile)"
    (cd build_files/first_steps && cargo mutants --list --no-config "${packages[@]}") \
        | python3 -I tests/mutants.py --exclusions
fi
# Licenses, sources and known vulnerabilities of the Rust dependencies
# (deny.toml). Needs the network
if command -v cargo-deny >/dev/null; then
    for manifest in "${crates[@]}"; do
        # A workspace's members are checked with its root, which has the lock
        [[ -f "${manifest%.toml}.lock" ]] || continue
        cargo deny --manifest-path "${manifest}" check
    done
fi
