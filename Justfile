set dotenv-filename := "image-template.env"
set dotenv-load

export image_name := env_var("IMAGE_NAME")
export repo_organization := env_var("REPO_ORGANIZATION")
export repo_name := env_var("REPO_NAME")
export image_desc := env_var("IMAGE_DESC")
export image_keywords := env_var("IMAGE_KEYWORDS")
export image_logo_url := env_var("IMAGE_LOGO_URL")
export default_tag := env_var("DEFAULT_TAG")
export bib_image := env_var("BIB_IMAGE")

alias build-vm := build-qcow2
alias rebuild-vm := rebuild-qcow2
alias run-vm := run-vm-qcow2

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

# Clean Repo
[group('Utility')]
clean:
    #!/usr/bin/env bash
    set -eoux pipefail
    touch _build
    find *_build* -exec rm -rf {} \;
    rm -f previous.manifest.json
    rm -f changelog.md
    rm -f output.env
    rm -rf output/

# Sudo Clean Repo
[group('Utility')]
[private]
sudo-clean:
    just sudoif just clean

# sudoif bash function
[group('Utility')]
[private]
sudoif command *args:
    #!/usr/bin/env bash
    set -euo pipefail
    function sudoif(){
        if [[ "${UID}" -eq 0 ]]; then
            "$@"
        elif [[ "$(command -v sudo)" && -n "${SSH_ASKPASS:-}" ]] && [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
            sudo --askpass "$@" || exit 1
        elif [[ "$(command -v sudo)" ]]; then
            sudo "$@" || exit 1
        else
            exit 1
        fi
    }
    sudoif {{ command }} {{ args }}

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

    # Image metadata for https://artifacthub.io/ - This is optional but is highly recommended so we all can get a index of all the custom images
    # The metadata by itself is not going to do anything, you choose if you want your image to be on ArtifactHub or not.
    LABELS+=("--label" "io.artifacthub.package.deprecated=false")
    LABELS+=("--label" "io.artifacthub.package.keywords={{ image_keywords }}")
    LABELS+=("--label" "io.artifacthub.package.license=Apache-2.0")
    LABELS+=("--label" "io.artifacthub.package.logo-url={{ image_logo_url }}")
    LABELS+=("--label" "io.artifacthub.package.prerelease=false")
    LABELS+=("--label" "org.opencontainers.image.created=$(date -u +%Y\-%m\-%d\T%H\:%M\:%S\Z)")
    LABELS+=("--label" "org.opencontainers.image.description={{ image_desc }}")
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
    # The base image whose signature `just verify-sources` checked (CI)
    if [[ -n "${BASE_IMAGE_REF:-}" ]]; then
        PODMAN_BUILD_ARGS+=(--build-arg "BASE_IMAGE=${BASE_IMAGE_REF}")
    fi

    podman build "${PODMAN_BUILD_ARGS[@]}" .

# Helper stages of Containerfile.helpers, in build order
helper-stages:
    @echo theme tour greeter compositor store filemanager applets plymouth icons cursors uupd

# Build helper stages of Containerfile.helpers (all of them, or the ones
# given) and write the output of each one to <dest>/<stage>, used by `just
# build` as the "helpers" build context
build-helpers $dest *stages:
    #!/usr/bin/env bash
    set -euxo pipefail

    stages="{{ stages }}"
    [[ -n "${stages}" ]] || stages="$(just helper-stages)"
    base_tag="$(just fedora-version)"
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
# Fedora image, rebuilt every few days for the same result; the tour, which
# links to Fedora's libraries without a package of its own to follow, is
# rebuilt once a week instead.
helpers-keys:
    #!/usr/bin/env bash
    set -euo pipefail

    base_tag="$(just fedora-version)"
    fedora="registry.fedoraproject.org/fedora:${base_tag}"
    # Fedora packages: source packages rebuilt, Plymouth spinner recolored,
    # and cosmic-settings for the COSMIC version. Tried 3 times: a registry
    # or mirror that fails once must not stop the build.
    query() {
        podman run --rm --pull=newer "${fedora}" \
            dnf5 -q repoquery --enablerepo=fedora-source --enablerepo=updates-source \
            --latest-limit=1 --queryformat '%{full_nevra}\n' \
            cosmic-applets cosmic-comp cosmic-files cosmic-greeter cosmic-settings cosmic-store plymouth-theme-spinner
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
                        'website/guide/*/start.txt'
                    echo "week $(date -u +%G-W%V)" ;;
                greeter)
                    files build_files/greeter system_files/usr/share/backgrounds/sterenn/sterenn-45-polaris.jpg
                    package cosmic-greeter ;;
                compositor)
                    files build_files/compositor
                    package cosmic-comp ;;
                store)
                    files build_files/store
                    package cosmic-store ;;
                filemanager)
                    files build_files/filemanager
                    package cosmic-files ;;
                applets)
                    files build_files/applets
                    package cosmic-applets ;;
                plymouth)
                    files build_files/plymouth
                    package plymouth-theme-spinner ;;
                icons)
                    files build_files/icon_theme/tela.sh ;;
                cursors)
                    files build_files/cursor_theme ;;
                uupd)
                    files build_files/uupd ;;
                *)
                    echo "No cache key inputs for the helper stage ${stage}" >&2
                    exit 1 ;;
            esac
        } > "${inputs}"
        # The inputs, for the CI log
        sed "s/^/${stage}: /" "${inputs}" >&2
        echo "${stage} $(sha256sum < "${inputs}" | cut -c1-32)"
    done

# Splits the image into layers for smaller updates, with chunkah
# (https://github.com/coreos/chunkah, rpm-ostree's successor), 127 layers. Two
# builds with only our own changes differ by about 200 MB (docs/maintaining.md,
# "Update size"). The image config (labels included) is kept; the ostree
# labels go, as the result is a plain image (--prune /sysroot/). Files without
# an RPM build time are clamped to a fixed time (SOURCE_DATE_EPOCH=1): chunkah
# would otherwise clamp them to the build time, and every build would change
# their layers. The image creation time, which SOURCE_DATE_EPOCH also sets, is
# then set again to the build time by a configuration-only rebuild (no new
# layer).
# Pinned by digest (Renovate, weekly), signature checked by
# `just verify-sources`.
chunkah_image := "quay.io/coreos/chunkah:latest@sha256:71e593421c5de7dcc7c8c5c50e98d3bac572055a76f399f61a491d123c20a523"

chunkah-rechunk $target_image=image_name $tag=default_tag:
    #!/usr/bin/env bash
    set -xeuo pipefail

    image="localhost/${target_image}:${tag}"
    work="$(mktemp -d)"
    trap 'rm -rf "${work}"' EXIT
    # The manifest's annotations: our image's OCI labels (version, revision...),
    # not the base image's ones that podman passes on (its version, its
    # ostree commit, a Quay expiry)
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
      --config /chunkah-config.json \
      --output oci:/run/out/chunked

    chunked="$(podman pull -q "oci:${work}/out/chunked")"
    # The label is already there: it only makes podman commit a new config
    printf 'FROM %s\nLABEL containers.bootc=1\n' "${chunked}" > "${work}/Containerfile"
    podman build --pull=never --tag "${image}" "${work}"
    podman image inspect "${image}" --format '{{ '{{len .RootFS.Layers}}' }} layers'
    podman image inspect "${image}" | jq -e '.[0] | .Annotations["ostree.commit"] == null
      and .Annotations["org.opencontainers.image.version"] == .Labels["org.opencontainers.image.version"]' >/dev/null

# Fedora release of the image (BASE_TAG in the Containerfile)
[group('Utility')]
fedora-version:
    #!/usr/bin/env bash
    set -euo pipefail

    sed -n 's/^ARG BASE_TAG="\([0-9]*\)"$/\1/p' Containerfile | grep -x '[0-9][0-9]*'

# Checks the signatures of the images the build starts from (idea from
# Aurora and Bluefin), so that a registry or account compromise upstream
# cannot slip into Sterenn OS: base-main and brew are signed with the
# Universal Blue key (.github/keys/ublue-os.pub, ublue-os/main cosign.pub),
# projectbluefin/common keyless by its own workflows. base-main is followed by
# tag: its digest is resolved and verified here, and printed (stdout) for
# `just build` (BASE_IMAGE_REF), so that the build uses that very image. The
# NVIDIA modules (35-nvidia.sh) are verified by skopeo during the build
# (policy.json requires the Universal Blue signature for ghcr.io/ublue-os).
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
    # keyless IMAGE IDENTITY-REGEXP: a signature made by a GitHub workflow.
    # cosign reads the sigstore bundles attached to an image and, only when
    # it has none, a signature in the earlier format (the ".sig" tag).
    # projectbluefin/common has both: its signature in the earlier format,
    # and bundles that are provenance and SBOM attestations, which cosign no
    # longer takes for signatures since 3.1.6 ("no matching signatures
    # exist"). So the earlier format is asked for when the bundles have none.
    keyless() {
        local issuer=https://token.actions.githubusercontent.com
        cosign verify --certificate-oidc-issuer "${issuer}" \
            --certificate-identity-regexp "$2" "$1" && return 0
        echo "No signature among the bundles of $1: checking the earlier format" >&2
        cosign verify --new-bundle-format=false --certificate-oidc-issuer "${issuer}" \
            --certificate-identity-regexp "$2" "$1"
    }
    key=.github/keys/ublue-os.pub

    base="$(arg BASE_IMAGE)"
    digest="$(skopeo inspect --retry-times 3 --format '{{{{ .Digest }}' "docker://${base}")"
    base_ref="${base}@${digest}"
    retry cosign verify --key "${key}" "${base_ref}"
    echo "Signature OK: ${base_ref}" >&2

    brew="$(arg BREW_IMAGE)"
    retry cosign verify --key "${key}" "${brew}"
    echo "Signature OK: ${brew}" >&2

    common="$(arg COMMON_IMAGE)"
    retry keyless "${common}" '^https://github\.com/projectbluefin/(common|actions)/\.github/workflows/'
    echo "Signature OK: ${common}" >&2

    # chunkah (the rechunker): keyless, by its own CI
    retry keyless "{{ chunkah_image }}" '^https://github\.com/coreos/chunkah/\.github/workflows/'
    echo "Signature OK: {{ chunkah_image }}" >&2

    echo "${base_ref}"

# Version of the next published image, as in Bluefin: <Fedora>.<YYYYMMDD>
# (UTC), then .1, .2... for the later builds of the same day. A version is
# taken if any of the given images (default: the main one) has it as a tag
# on the registry, so that all variants built together share one version.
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
            # A repository that was never pushed has no tags; any other error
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

# Generate Default Tag
[group('Utility')]
generate-default-tag $tag=default_tag:
    #!/usr/bin/env bash
    set -eoux pipefail

    echo "${tag}"

# Generate Tags
[group('Utility')]
generate-build-tags $target_image=image_name $tag=default_tag $version="":
    #!/usr/bin/env bash
    set -eoux pipefail

    # The first tag is the build's own (the CI pushes and signs it first):
    # testing: its version (44.20261113.1), then the date (20261113, the last
    # testing build of that day, promoted to stable a week later by
    # promote-stable.yml), testing, latest (the systems installed before the
    # testing channel follow it), and dev, which build.yml only moves to a
    # testing build of a later commit. dev: dev-<commit>, then dev.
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

# Tag Images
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

# Image Name
[group('Utility')]
[private]
image_name $target_image=image_name:
    #!/usr/bin/env bash
    set -eoux pipefail

    echo "${image_name}"

# Copies the image built as the current user into root's Podman storage
# (podman image scp), or pulls it from the registry when it was not built
# here. Does nothing when already running as root.
_rootful_load_image $target_image=image_name $tag=default_tag:
    #!/usr/bin/env bash
    set -eoux pipefail

    # Check if already running as root or under sudo
    if [[ -n "${SUDO_USER:-}" || "${UID}" -eq "0" ]]; then
        echo "Already root or running under sudo, no need to load image from user podman."
        exit 0
    fi

    # Try to resolve the image tag using podman inspect
    set +e
    resolved_tag=$(podman inspect -t image "${target_image}:${tag}" | jq -r '.[].RepoTags.[0]')
    return_code=$?
    set -e

    USER_IMG_ID=$(podman images --filter reference="${target_image}:${tag}" --format "'{{ '{{.ID}}' }}'")

    if [[ $return_code -eq 0 ]]; then
        # If the image is found, load it into rootful podman
        ID=$(just sudoif podman images --filter reference="${target_image}:${tag}" --format "'{{ '{{.ID}}' }}'")
        if [[ "$ID" != "$USER_IMG_ID" ]]; then
            # If the image ID is not found or different from user, copy the image from user podman to root podman
            COPYTMP=$(mktemp -p "${PWD}" -d -t _build_podman_scp.XXXXXXXXXX)
            just sudoif TMPDIR=${COPYTMP} podman image scp ${UID}@localhost::"${target_image}:${tag}" root@localhost::"${target_image}:${tag}"
            rm -rf "${COPYTMP}"
        fi
    else
        # If the image is not found, pull it from the repository
        just sudoif podman pull "${target_image}:${tag}"
    fi

# Build a bootc bootable image using Bootc Image Builder (BIB)
# Converts a container image to a bootable image
# Parameters:
#   target_image: The name of the image to build (ex. localhost/fedora)
#   tag: The tag of the image to build (ex. latest)
#   type: The type of image to build (qcow2 or raw)
#   config: The configuration file to use for the build (default: disk_config/disk.toml)

# Example: just _rebuild-bib localhost/fedora latest qcow2 disk_config/disk.toml
_build-bib $target_image $tag $type $config: (_rootful_load_image target_image tag)
    #!/usr/bin/env bash
    set -euo pipefail

    args="--type ${type} "
    args+="--use-librepo=True "
    args+="--rootfs=btrfs"

    BUILDTMP=$(mktemp -p "${PWD}" -d -t _build-bib.XXXXXXXXXX)

    sudo podman run \
      --rm \
      -it \
      --privileged \
      --pull=newer \
      --net=host \
      --security-opt label=type:unconfined_t \
      -v $(pwd)/${config}:/config.toml:ro \
      -v $BUILDTMP:/output \
      -v /var/lib/containers/storage:/var/lib/containers/storage \
      "${bib_image}" \
      ${args} \
      "${target_image}:${tag}"

    mkdir -p output
    sudo mv -f $BUILDTMP/* output/
    sudo rmdir $BUILDTMP
    sudo chown -R $USER:$USER output/

# Podman builds the image from the Containerfile and creates a bootable image
# Parameters:
#   target_image: The name of the image to build (ex. localhost/fedora)
#   tag: The tag of the image to build (ex. latest)
#   type: The type of image to build (qcow2 or raw)
#   config: The configuration file to use for the build (default: disk_config/disk.toml)

# Example: just _rebuild-bib localhost/fedora latest qcow2 disk_config/disk.toml
_rebuild-bib $target_image $tag $type $config: (build target_image tag) && (_build-bib target_image tag type config)

# Build a QCOW2 virtual machine image
[group('Build Virtual Machine Image')]
build-qcow2 $target_image=("localhost/" + image_name) $tag=default_tag: && (_build-bib target_image tag "qcow2" "disk_config/disk.toml")

# Build a RAW virtual machine image
[group('Build Virtual Machine Image')]
build-raw $target_image=("localhost/" + image_name) $tag=default_tag: && (_build-bib target_image tag "raw" "disk_config/disk.toml")

# Rebuild a QCOW2 virtual machine image
[group('Build Virtual Machine Image')]
rebuild-qcow2 $target_image=("localhost/" + image_name) $tag=default_tag: && (_rebuild-bib target_image tag "qcow2" "disk_config/disk.toml")

# Rebuild a RAW virtual machine image
[group('Build Virtual Machine Image')]
rebuild-raw $target_image=("localhost/" + image_name) $tag=default_tag: && (_rebuild-bib target_image tag "raw" "disk_config/disk.toml")

# Run a virtual machine with the specified image type and configuration
_run-vm $target_image $tag $type $config:
    #!/usr/bin/env bash
    set -eoux pipefail

    # Determine the image file based on the type
    image_file="output/${type}/disk.${type}"

    # Build the image if it does not exist
    if [[ ! -f "${image_file}" ]]; then
        just "build-${type}" "$target_image" "$tag"
    fi

    # Determine an available port to use
    port=8006
    while grep -q :${port} <<< $(ss -tunalp); do
        port=$(( port + 1 ))
    done
    echo "Using Port: ${port}"
    echo "Connect to http://localhost:${port}"

    # Set up the arguments for running the VM
    run_args=()
    run_args+=(--rm --privileged)
    run_args+=(--pull=newer)
    run_args+=(--publish "127.0.0.1:${port}:8006")
    run_args+=(--env "CPU_CORES=4")
    run_args+=(--env "RAM_SIZE=8G")
    run_args+=(--env "DISK_SIZE=64G")
    run_args+=(--env "TPM=Y")
    run_args+=(--env "GPU=Y")
    run_args+=(--device=/dev/kvm)
    run_args+=(--volume "${PWD}/${image_file}":"/boot.${type}")
    run_args+=(docker.io/qemux/qemu)

    # Run the VM and open the browser to connect
    (sleep 30 && xdg-open http://localhost:"$port") &
    podman run "${run_args[@]}"

# Run a virtual machine from a QCOW2 image
[group('Run Virtual Machine')]
run-vm-qcow2 $target_image=("localhost/" + image_name) $tag=default_tag: && (_run-vm target_image tag "qcow2" "disk_config/disk.toml")

# Run a virtual machine from a RAW image
[group('Run Virtual Machine')]
run-vm-raw $target_image=("localhost/" + image_name) $tag=default_tag: && (_run-vm target_image tag "raw" "disk_config/disk.toml")

# Run a virtual machine using systemd-vmspawn
[group('Run Virtual Machine')]
spawn-vm rebuild="0" type="qcow2" ram="6G":
    #!/usr/bin/env bash

    set -euo pipefail

    [ "{{ rebuild }}" -eq 1 ] && echo "Rebuilding the ISO" && just build-vm {{ rebuild }} {{ type }}

    systemd-vmspawn \
      -M "bootc-image" \
      --console=gui \
      --cpus=2 \
      --ram=$(echo {{ ram }}| numfmt --from=iec) \
      --network-user-mode \
      --vsock=false --pass-ssh-key=false \
      -i ./output/**/*.{{ type }}

# The static checks of pull requests (tests/lint.sh, tests/check-personal-info.py)
lint:
    tests/lint.sh
    tests/check-personal-info.py

# Lines of the apps covered by their unit tests, and the modules under the
# floors of tests/coverage.py (needs cargo-llvm-cov; the weekly measure,
# test-measures.yml, runs it too)
coverage:
    cd build_files/first_steps && cargo llvm-cov --workspace --no-fail-fast --lcov \
        | python3 -I ../../tests/coverage.py

# Mutation tests of the root programs' code and of the linked computers'
# service: the small changes to it that no unit test notices, against a floor
# of 90 % noticed (needs cargo-mutants; more than an hour with 3 jobs;
# .cargo/mutants.toml leaves out those no test can notice). Survivors:
# build_files/first_steps/mutants.out/missed.txt. The crate's copies are in
# output/, next to system_files, which some tests read.
mutants jobs="3":
    mkdir -p output
    cd build_files/first_steps && { env -u CARGO_TARGET_DIR TMPDIR="{{ justfile_directory() }}/output" cargo mutants -p sterenn-core \
        -p sterenn-family-keys -p sterenn-family-link -p sterenn-pam-parental -j {{ jobs }} || true; } && python3 -I ../../tests/mutants.py mutants.out/outcomes.json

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
