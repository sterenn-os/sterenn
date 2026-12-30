set dotenv-filename := "image-template.env"
set dotenv-load

export image_name := env_var("IMAGE_NAME")
export repo_organization := env_var("REPO_ORGANIZATION")
export repo_name := env_var("REPO_NAME")
export image_desc := env_var("IMAGE_DESC")
export image_keywords := env_var("IMAGE_KEYWORDS")
export image_logo_url := env_var("IMAGE_LOGO_URL")
export default_tag := env_var("DEFAULT_TAG")

[private]
default:
    @just --list

# Check Just Syntax
[group('Just')]
check:
    #!/usr/bin/env bash
    set -euo pipefail
    find . -type f -name "*.just" | while read -r file; do
    	echo "Checking syntax: ${file}"
    	just --unstable --fmt --check -f "${file}"
    done
    echo "Checking syntax: Justfile"
    just --unstable --fmt --check -f Justfile

# Fix Just Syntax
[group('Just')]
fix:
    #!/usr/bin/env bash
    set -euo pipefail
    find . -type f -name "*.just" | while read -r file; do
    	echo "Checking syntax: ${file}"
    	just --unstable --fmt -f "${file}"
    done
    echo "Checking syntax: Justfile"
    just --unstable --fmt -f Justfile

# Remove what the recipes, the tests and the website's build write here
[group('Utility')]
clean:
    rm -rf output/ _site/ build_files/first_steps/mutants.out*/
    rm -rf build_files/first_steps/target/ build_files/theme/target/
    cd tests/fuzz && rm -rf target*/ corpus/ artifacts/ coverage/
    find . -type d -name __pycache__ -prune -exec rm -rf {} +

# `just build [image] [tag] [version]`. The version (see the `version`
# recipe) defaults to the Fedora release and today's date, without looking at
# the registry. With a clean git working directory, the labels also point to
# the commit.

# Build the image using the specified parameters
build $target_image=image_name $tag=default_tag $version="":
    #!/usr/bin/env bash

    set -euox pipefail

    if [[ -z "${version}" ]]; then
        version="$(just fedora-version).$(date -u +%Y%m%d)"
    fi

    # The image name selects the variant (e.g. sterenn-nvidia). PACKAGE_DRIFT:
    # see 99-tests.sh
    BUILD_ARGS=("--build-arg" "IMAGE_NAME=${target_image}" "--build-arg" "VERSION=${version}")
    BUILD_ARGS+=("--build-arg" "PACKAGE_DRIFT=${PACKAGE_DRIFT:-fail}")
    # Read by bootc (bootc status) and written to the aleph file by bootc install
    LABELS=("--label" "org.opencontainers.image.version=${version}")
    if [[ -z "$(git status -s)" ]]; then
        GIT_SHA=$(git rev-parse --short HEAD)
        # The commit the image was built from (read by release-notes.yml)
        LABELS+=("--label" "org.opencontainers.image.revision=$(git rev-parse HEAD)")
        LABELS+=("--label" "io.artifacthub.package.readme-url=https://raw.githubusercontent.com/{{ repo_organization }}/{{ repo_name }}/${GIT_SHA}/README.md")
        LABELS+=("--label" "org.opencontainers.image.documentation=https://raw.githubusercontent.com/{{ repo_organization }}/{{ repo_name }}/${GIT_SHA}/README.md")
        LABELS+=("--label" "org.opencontainers.image.source=https://github.com/{{ repo_organization }}/{{ repo_name }}/blob/${GIT_SHA}/Containerfile")
        LABELS+=("--label" "org.opencontainers.image.url=https://github.com/{{ repo_organization }}/{{ repo_name }}/tree/${GIT_SHA}")
    fi

    # The image of Fedora's that this one is built from, as build_files/verify-base
    # checked it (CI)
    if [[ -n "${BASE_IMAGE_REF:-}" ]]; then
        LABELS+=("--label" "org.opencontainers.image.base.name=${BASE_IMAGE_REF%@*}")
        LABELS+=("--label" "org.opencontainers.image.base.digest=${BASE_IMAGE_REF#*@}")
    fi

    # Image metadata for https://artifacthub.io/ - This is optional but is highly recommended so we all can get a index of all the custom images
    # The metadata by itself is not going to do anything, you choose if you want your image to be on ArtifactHub or not.
    LABELS+=("--label" "io.artifacthub.package.deprecated=false")
    LABELS+=("--label" "io.artifacthub.package.keywords={{ image_keywords }}")
    LABELS+=("--label" "io.artifacthub.package.license=Apache-2.0")
    LABELS+=("--label" "io.artifacthub.package.logo-url={{ image_logo_url }}")
    LABELS+=("--label" "io.artifacthub.package.prerelease=false")
    LABELS+=("--label" "org.opencontainers.image.created=$(date -u +%Y\-%m\-%d\T%H\:%M\:%S\Z)")
    LABELS+=("--label" "org.opencontainers.image.description={{ image_desc }}")
    LABELS+=("--label" "org.opencontainers.image.licenses=Apache-2.0")
    LABELS+=("--label" "org.opencontainers.image.title=${target_image}")
    LABELS+=("--label" "org.opencontainers.image.vendor={{ repo_organization }}")

    # The helper stages (Containerfile.helpers): already built in HELPERS_DIR
    # (e.g. restored from the CI cache), or built now
    if [[ -z "${HELPERS_DIR:-}" ]]; then
        HELPERS_DIR="$(mktemp -d)"
        trap 'rm -rf "${HELPERS_DIR}"' EXIT
        just build-helpers "${HELPERS_DIR}"
    fi
    test -d "${HELPERS_DIR}/theme"

    # This actually builds the image!
    PODMAN_BUILD_ARGS=("${BUILD_ARGS[@]}" "${LABELS[@]}" --pull=newer --tag "${target_image}:${tag}" --file Containerfile)
    PODMAN_BUILD_ARGS+=(--build-context "helpers=${HELPERS_DIR}")
    # The base image that build_files/verify-base checked (CI)
    if [[ -n "${BASE_IMAGE_REF:-}" ]]; then
        PODMAN_BUILD_ARGS+=(--build-arg "BASE_IMAGE=${BASE_IMAGE_REF}")
    fi

    podman build "${PODMAN_BUILD_ARGS[@]}" .

# Helper stages of Containerfile.helpers, in build order
helper-stages:
    @echo theme tour greeter compositor store filemanager applets osd plymouth icons cursors uupd

# Build helper stages of Containerfile.helpers (all of them, or the ones
# given) and write the output of each one to <dest>/<stage>, used by `just
# build` as the "helpers" build context
[doc("Build the helper stages of Containerfile.helpers to a folder")]
build-helpers $dest *stages:
    #!/usr/bin/env bash
    set -euxo pipefail

    stages="{{ stages }}"
    [[ -n "${stages}" ]] || stages="$(just helper-stages)"
    base_tag="$(just fedora-version)"
    # Fedora's image is checked first, and its digest goes with the release
    # (the theme's stage has an image of its own, pinned by digest)
    if [[ "${stages}" != theme && "${VERIFY_BASE:-}" != false ]]; then
        fedora="$(just verify-base helpers)"
        base_tag="${fedora#*:}"
    fi
    for stage in ${stages}; do
        rm -rf "${dest:?}/${stage}"
        mkdir -p "${dest}/${stage}"
        # Rust stages: compiled dependencies kept in HELPERS_CARGO_CACHE/<stage>
        # if set (see Containerfile.helpers)
        volume=()
        if [[ -n "${HELPERS_CARGO_CACHE:-}" ]] && grep -qE "^ENV CARGO_(HOME|CACHE_DIR)=/cargo" \
                <(awk -v build="AS ${stage}-build" 'index($0, build) { on = 1 } on && /^FROM / && !index($0, build) { exit } on' Containerfile.helpers); then
            mkdir -p "${HELPERS_CARGO_CACHE}/${stage}"
            volume=(--volume "$(realpath "${HELPERS_CARGO_CACHE}/${stage}"):/cargo")
        fi
        podman build --pull=newer --build-arg "BASE_TAG=${base_tag}" "${volume[@]}" \
            --file Containerfile.helpers --target "${stage}" \
            --output "type=local,dest=${dest}/${stage}" .
    done

# Cache keys of the helper stages, one "<stage> <key>" line each. A stage's
# key changes with its own part of Containerfile.helpers, the files it copies
# and what it builds from outside the repository: the Fedora release, the
# Fedora package it rebuilds or recolors (Fedora updates them without any
# change here), the Rust image of the theme stage. Not the digest of the
# Fedora image, rebuilt every few days for the same result. The tour, which
# links to Fedora's libraries without a package of its own to follow, is
# rebuilt once a week instead.
[doc("Print the cache keys of the helper stages")]
helpers-keys:
    #!/usr/bin/env bash
    set -euo pipefail

    base_tag="$(just fedora-version)"
    fedora="registry.fedoraproject.org/fedora:${base_tag}"
    # Fedora packages: source packages rebuilt, Plymouth spinner recolored, Go,
    # whose library is part of the programs it builds, and cosmic-settings for
    # the COSMIC version. Tried 3 times: a registry or mirror that fails once
    # must not stop the build.
    query() {
        podman run --rm --pull=newer "${fedora}" \
            dnf5 -q repoquery --enablerepo=fedora-source --enablerepo=updates-source \
            --latest-limit=1 --queryformat '%{full_nevra}\n' \
            cosmic-applets cosmic-comp cosmic-files cosmic-greeter cosmic-osd cosmic-settings cosmic-store \
            golang plymouth-theme-spinner
    }
    for try in 1 2 3; do
        packages="$(query | sort)" && [[ -n "${packages}" ]] && break
        (( try < 3 )) || { echo "::error::Failed 3 times: the Fedora packages of ${fedora}" >&2; exit 1; }
        echo "::warning::Try ${try} of 3 failed: the Fedora packages of ${fedora}, next one in 30 s" >&2
        sleep 30
    done
    # COSMIC must be the version Sterenn OS is tested against
    # (build_files/cosmic-version): a new one first goes through the pull
    # request of check-cosmic-version.yml, which moves that file. Checked here,
    # before the helper stages that patch COSMIC programs, so the build stops
    # with this message rather than a patch that no longer applies.
    pinned="$(grep -v '^#' build_files/cosmic-version | tr -d '[:space:]')"
    fedora_cosmic="$(sed -nE 's/^cosmic-settings-([0-9]+:)?([^-]+)-.*/\2/p' <<< "${packages}" | sort -u)"
    if [[ "${fedora_cosmic}" != "${pinned}" ]]; then
        echo "::error::Fedora ${base_tag} now ships COSMIC ${fedora_cosmic:-?}, but Sterenn OS is pinned to ${pinned} (build_files/cosmic-version): merge the COSMIC update pull request of check-cosmic-version.yml first" >&2
        exit 1
    fi
    package() {
        # Found, or a stale cache could be used
        grep "^${1}-[0-9]" <<< "${packages}"
    }
    files() {
        git ls-files -z "$@" | sort -z | xargs -0 sha256sum
    }
    inputs="$(mktemp)"
    trap 'rm -f "${inputs}"' EXIT
    for stage in $(just helper-stages); do
        {
            echo "stage ${stage}, fedora ${base_tag}"
            # How the digest that build-helpers.yml attests is made
            files .github/scripts/stage-tar.sh
            awk -v build="AS ${stage}-build" -v copy="COPY --from=${stage}-build /out /" \
                'index($0, build) { on = 1 } on { print } on && $0 == copy { exit }' \
                Containerfile.helpers
            case "${stage}" in
                theme)
                    # (the compiler's image: its digest, in the stage above)
                    files build_files/theme ;;
                tour)
                    files build_files/first_steps \
                        system_files/usr/share/cosmic/com.system76.CosmicAppLibrary/v1/groups \
                        'system_files/usr/share/applications/io.github.sterenn_os.*.desktop' \
                        system_files/usr/share/applications/documentation.desktop \
                        system_files/usr/share/cosmic/com.system76.CosmicAppList/v1/favorites \
                        system_files/usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom \
                        system_files/usr/lib/systemd/system/sterenn-family-link.service \
                        system_files/usr/share/sterenn/firefox/policies/policies.json \
                        system_files/usr/share/sterenn/nvidia-oldest-card \
                        'website/guide/*/start.txt'
                    echo "week $(date -u +%G-W%V)" ;;
                greeter)
                    files build_files/greeter build_files/english_only.py system_files/usr/share/backgrounds/sterenn/sterenn-45-polaris.jpg
                    package cosmic-greeter ;;
                compositor)
                    files build_files/compositor build_files/cosmic_source.py
                    package cosmic-comp ;;
                store)
                    files build_files/store build_files/cosmic_source.py build_files/english_only.py
                    package cosmic-store ;;
                filemanager)
                    files build_files/filemanager build_files/cosmic_source.py build_files/english_only.py
                    package cosmic-files ;;
                applets)
                    files build_files/applets
                    package cosmic-applets ;;
                osd)
                    files build_files/osd
                    package cosmic-osd ;;
                plymouth)
                    files build_files/plymouth
                    package plymouth-theme-spinner ;;
                icons)
                    files build_files/icon_theme/tela.sh ;;
                cursors)
                    files build_files/cursor_theme ;;
                uupd)
                    files build_files/uupd
                    package golang ;;
                *)
                    echo "No cache key inputs for the helper stage ${stage}" >&2
                    exit 1 ;;
            esac
        } > "${inputs}"
        # The inputs, for the CI log
        sed "s/^/${stage}: /" "${inputs}" >&2
        echo "${stage} $(sha256sum < "${inputs}" | cut -c1-32)"
    done

# Pinned by digest (Renovate, weekly), signature checked by
# `just verify-sources`.
chunkah_image := "quay.io/coreos/chunkah:latest@sha256:71e593421c5de7dcc7c8c5c50e98d3bac572055a76f399f61a491d123c20a523"

# Splits the image into layers for smaller updates, with chunkah
# (https://github.com/coreos/chunkah, rpm-ostree's successor), 127 layers. Two
# builds with only our own changes differ by about 200 MB (docs/maintaining.md,
# "Update size"). The image config (labels included) is kept. The ostree
# labels go, as the result is a plain image (--prune /sysroot/). Files without
# an RPM build time are clamped to a fixed time (SOURCE_DATE_EPOCH=1): chunkah
# would otherwise clamp them to the build time, and every build would change
# their layers. The image creation time, which SOURCE_DATE_EPOCH also sets, is
# then set again to the build time by a configuration-only rebuild (no new
# layer).
[doc("Split the image into layers for smaller updates")]
chunkah-rechunk $target_image=image_name $tag=default_tag:
    #!/usr/bin/env bash
    set -xeuo pipefail

    image="localhost/${target_image}:${tag}"
    work="$(mktemp -d)"
    trap 'rm -rf "${work}"' EXIT
    # The manifest's annotations: our image's OCI labels (version, revision...),
    # not the base image's ones that podman passes on (its version, its
    # kernel, its ostree commit)
    podman inspect "${image}" \
      | jq '.[0].Annotations = ((.[0].Labels // .[0].Config.Labels // {})
          | with_entries(select(.key | startswith("org.opencontainers.image."))))' \
      > "${work}/config.json"
    mkdir "${work}/out"

    podman run --rm --pull=missing --security-opt=label=disable \
      --mount=type=image,src="${image}",target=/chunkah \
      -v "${work}/config.json:/chunkah-config.json:ro" \
      -v "${work}/out:/run/out" \
      -e SOURCE_DATE_EPOCH=1 \
      "{{ chunkah_image }}" \
      build \
      --compressed \
      --max-layers 127 \
      --prune /sysroot/ \
      --label ostree.commit- --label ostree.final-diffid- \
      --label ostree.linux- --label rpmostree.inputhash- \
      --config /chunkah-config.json \
      --output oci:/run/out/chunked

    chunked="$(podman pull -q "oci:${work}/out/chunked")"
    # The label is already there: it only makes podman commit a new config. Its
    # base is Fedora's image, not the one that chunkah made
    readarray -t base < <(jq -r '.[0].Annotations | to_entries[]
      | select(.key | startswith("org.opencontainers.image.base.")) | "--annotation=\(.key)=\(.value)"' "${work}/config.json")
    printf 'FROM %s\nLABEL containers.bootc=1\n' "${chunked}" > "${work}/Containerfile"
    podman build --pull=never "${base[@]}" --tag "${image}" "${work}"
    podman image inspect "${image}" --format '{{ '{{len .RootFS.Layers}}' }} layers'
    podman image inspect "${image}" | jq -e --arg base "${BASE_IMAGE_REF:-}" '.[0] | .Annotations["ostree.commit"] == null
      and .Annotations["org.opencontainers.image.version"] == .Labels["org.opencontainers.image.version"]
      and ($base == "" or ([.Labels, .Annotations]
        | all(."org.opencontainers.image.base.name" + "@" + ."org.opencontainers.image.base.digest" == $base)))' >/dev/null

# Fedora release of the image (BASE_TAG in the Containerfile)
[group('Utility')]
fedora-version:
    #!/usr/bin/env bash
    set -euo pipefail

    sed -n 's/^ARG BASE_TAG="\([0-9]*\)"$/\1/p' Containerfile | grep -x '[0-9][0-9]*'

# Checks the signatures of the images the build takes files from, so that a
# registry or account compromise upstream cannot slip into Sterenn OS: brew is
# signed with the Universal Blue key (.github/keys/ublue-os.pub, ublue-os/main
# cosign.pub), the rechunker by its own workflows. Fedora does not sign its
# images, only the packages in them: see `just verify-base`. The NVIDIA
# modules (35-nvidia.sh) are verified by skopeo during the build (policy.json
# requires the Universal Blue signature for ghcr.io/ublue-os).
[doc("Check the signatures of the images the build takes files from")]
[group('Utility')]
verify-sources:
    #!/usr/bin/env bash
    set -euo pipefail

    retry() {
        local try
        for try in 1 2 3; do
            "$@" >/dev/null && return 0
            echo "Attempt ${try} failed: $*" >&2
            sleep 20
        done
        return 1
    }
    arg() {
        sed -n "s/^ARG $1=\"\(.*\)\"$/\1/p" Containerfile | grep .
    }
    key=.github/keys/ublue-os.pub

    brew="$(arg BREW_IMAGE)"
    retry cosign verify --key "${key}" "${brew}"
    echo "Signature OK: ${brew}"

    # chunkah (the rechunker): without a key, by its own GitHub workflows
    retry cosign verify --certificate-oidc-issuer https://token.actions.githubusercontent.com \
        --certificate-identity-regexp '^https://github\.com/coreos/chunkah/\.github/workflows/' "{{ chunkah_image }}"
    echo "Signature OK: {{ chunkah_image }}"

# Checks an image of Fedora's, which is followed by tag, before anything in it
# runs: all its files against the packages that Fedora signed, and its
# configuration (build_files/verify-base). "base" is the one that Sterenn OS is
# made from, "helpers" the one that Containerfile.helpers compiles in.
# Its digest is printed (stdout) for the build, so that it uses that very image.
[doc("Check Fedora's images against the packages that Fedora signed")]
[group('Utility')]
verify-base $which="base":
    #!/usr/bin/env bash
    set -euo pipefail

    # Some files are root's alone: without root, podman gives its own
    (( EUID == 0 )) || exec podman unshare just verify-base "${which}"
    case "${which}" in
        base) image="$(sed -n 's/^ARG BASE_IMAGE="\(.*\)"$/\1/p' Containerfile | grep .)" ;;
        helpers) image="registry.fedoraproject.org/fedora:$(just fedora-version)" ;;
        *) echo "verify-base: base or helpers, not ${which}" >&2; exit 2 ;;
    esac
    digest="$(skopeo inspect --retry-times 3 --format '{{{{ .Digest }}' "docker://${image}")"
    image_ref="${image}@${digest}"
    .github/scripts/retry.sh podman pull -q "${image_ref}" >&2
    root="$(podman image mount "${image_ref}")"
    config="$(mktemp)"
    trap 'podman image unmount "${image_ref}" >/dev/null; rm -f "${config}"' EXIT
    skopeo inspect --config --raw "containers-storage:${image_ref}" > "${config}"
    dir=build_files/verify-base
    "${dir}/verify-base.py" "${root}" "${dir}/fedora-$(just fedora-version).asc" "${dir}/verify-${which}.txt" \
        "${config}" >&2
    echo "Contents OK: ${image_ref}" >&2
    echo "${image_ref}"

# Version of the next published image: <Fedora>.<YYYYMMDD> (UTC), then .1,
# .2... for the later builds of the same day. A version is taken if any of
# the given images (default: the main one) has it as a tag on the registry,
# so that all variants built together share one version.
[doc("Print the version of the next published image")]
[group('Utility')]
version *images:
    #!/usr/bin/env bash
    set -euo pipefail

    base="$(just fedora-version).$(date -u +%Y%m%d)"
    images=({{ images }})
    if (( ${#images[@]} == 0 )); then
        images=("{{ image_name }}")
    fi

    tags="$(mktemp)"
    trap 'rm -f "${tags}"' EXIT
    for image in "${images[@]}"; do
        ref="docker://ghcr.io/{{ lowercase(repo_organization) }}/${image,,}"
        # With GHCR_CREDS (user:token, set by build.yml) the registry also
        # answers for a repository not pushed yet, or private
        creds=()
        [[ -n "${GHCR_CREDS:-}" ]] && creds=(--creds "${GHCR_CREDS}")
        if ! out="$(skopeo list-tags --retry-times 3 "${creds[@]}" "${ref}" 2>&1)"; then
            # A repository that was never pushed has no tags. Any other error
            # could hide a taken version, so it stops the build.
            if grep -qiE 'name unknown|repository name not known|not found' <<< "${out}"; then
                echo "No tags yet for ${ref}" >&2
                continue
            fi
            echo "${out}" >&2
            exit 1
        fi
        jq -r '.Tags[]' <<< "${out}" >> "${tags}"
    done

    version="${base}"
    point=0
    while grep -qxF "${version}" "${tags}"; do
        point=$((point + 1))
        version="${base}.${point}"
    done
    echo "${version}"

# Print the tags of a build, its own first
[group('Utility')]
generate-build-tags $target_image=image_name $tag=default_tag $version="":
    #!/usr/bin/env bash
    set -eoux pipefail

    # The first tag is the build's own (the CI pushes and signs it first):
    # testing: its version (44.20261113.1), then the date (20261113, the last
    # testing build of that day, promoted to stable days later by
    # promote-stable.yml), testing, latest (what a pull without a tag takes),
    # and dev, which build.yml only moves to a testing build of a later
    # commit. dev: dev-<commit>, then dev.
    case "${tag}" in
        testing)
            [[ -n "${version}" ]] || { echo "testing needs a version" >&2; exit 1; }
            # The date of the version (44.20261113.1 -> 20261113), so that
            # both stay the same when a build runs past midnight
            DATE="$(cut -d. -f2 <<< "${version}")"
            BUILD_TAGS=("${version}" "${DATE}" testing latest dev)
            ;;
        dev)
            BUILD_TAGS=("dev-$(git rev-parse --short HEAD)" dev)
            ;;
        *)
            # Local builds
            BUILD_TAGS=("${tag}")
            ;;
    esac

    echo "${BUILD_TAGS[@]}"

# Give an image its tags, in place of the one it was built with
[group('Utility')]
tag-images $target_image=image_name $tag=default_tag tags="":
    #!/usr/bin/env bash
    set -eoux pipefail

    # Get Image, and untag
    IMAGE=$(podman inspect ${target_image}:${tag} | jq -r .[].Id)
    podman untag ${IMAGE}

    # Tag Image
    for tag in {{ tags }}; do
        podman tag $IMAGE "${target_image}:${tag}"
    done

    # Show Images
    podman images

# The name of the image to build, for the workflows
[group('Utility')]
[private]
image_name $target_image=image_name:
    #!/usr/bin/env bash
    set -eoux pipefail

    echo "${image_name}"

# The static checks of pull requests (tests/lint.sh, tests/check-personal-info.py)
lint: check
    tests/lint.sh
    tests/check-personal-info.py

# Make git refuse personal information in a commit's message and in a push
hooks:
    git config core.hooksPath tests/hooks

# Lines of the apps covered by their unit tests, and the modules under the
# floors of tests/coverage.py (needs cargo-llvm-cov, the weekly measure,
# test-measures.yml, runs it too)
[doc("Measure the lines of the apps that their unit tests cover")]
coverage:
    cd build_files/first_steps && cargo llvm-cov --workspace --no-fail-fast --lcov \
        | python3 -I ../../tests/coverage.py

# Mutation tests of the root programs' code and of the linked computers'
# service: the small changes to it that no unit test notices, against a floor
# of 90% noticed (needs cargo-mutants, more than an hour with 3 jobs,
# .cargo/mutants.toml leaves out those no test can notice). With a commit or
# a branch in `since`, only in what changed since their common commit. `more`
# goes to cargo mutants. Survivors: build_files/first_steps/mutants.out/missed.txt.
# The crate's copies are in output/, next to system_files, which some tests read.
[doc("Test the unit tests of the root programs with small faults (over an hour)")]
mutants jobs="3" since="" *more:
    #!/usr/bin/bash
    set -euo pipefail
    mkdir -p output
    cd build_files/first_steps
    rm -rf mutants.out
    packages=(-p sterenn-core -p sterenn-family-keys -p sterenn-family-link -p sterenn-pam-parental)
    changed=()
    if [[ -n "{{ since }}" ]]; then
        base="$(git merge-base HEAD "{{ since }}")"
        # A mutant's file is named from its package's folder (core/../src/...)
        for folder in core keys link pam; do
            git diff --relative "${base}" -- . | sed -E "s#^(---|\+\+\+) ([ab])/src/#\1 \2/${folder}/../src/#"
        done > ../../output/since.diff
        changed=(--in-diff ../../output/since.diff)
    fi
    # A mutant that loops for ever fails at 4 GB, before the computer slows down
    ulimit -v 4194304
    # (missed mutants make it end with 2, timeouts with 3)
    status=0
    env -u CARGO_TARGET_DIR TMPDIR="{{ justfile_directory() }}/output" \
        cargo mutants "${packages[@]}" "${changed[@]}" -j {{ jobs }} {{ more }} || status=$?
    [[ "${status}" == [023] ]] || exit "${status}"
    if [[ -f mutants.out/outcomes.json ]]; then
        python3 -I ../../tests/mutants.py mutants.out/outcomes.json
    else
        echo "No mutant was tested"
    fi

# The same for the Shell scripts that run as root, all of them or those
# named: the small faults put in them that no test notices (not as root,
# `just shell-mutants sterenn-bootc` takes a few minutes)
[doc("Test the tests of the Shell scripts that run as root with small faults")]
shell-mutants *scripts:
    tests/shell-mutants.py {{ scripts }}

# Startup time, memory and sizes of main's last builds, from the notices of
# their boot tests (needs gh, signed in)
[doc("Print the startup time, memory and sizes of main's last builds")]
boot-figures count="20":
    .github/scripts/boot-figures.sh {{ count }}

# Runs shfmt on all Bash scripts
format:
    #!/usr/bin/env bash
    set -eoux pipefail
    # Check if shfmt is installed
    if ! command -v shfmt &> /dev/null; then
        echo "shfmt could not be found. Please install it."
        exit 1
    fi
    # Run shfmt on all Bash scripts
    find . -iname "*.sh" -type f -exec shfmt --write "{}" ';'
