# Sterenn OS: an independent image with the COSMIC desktop, built on the
# Universal Blue base, inspired by Bluefin (not affiliated with or endorsed by
# Universal Blue or Bluefin).

# Fedora release: the one of Bluefin's stable tag. check-cosmic-version.yml
# opens the pull request that moves BASE_TAG and BASE_IMAGE together when
# Bluefin stable moves to a new release: by then the new Fedora works for it,
# the live ISO installer included.
# The base image is followed by tag: every daily build takes the latest
# base-main (Fedora package updates). The Bluefin common and brew images are
# pinned by digest: they bring scripts, services and ujust recipes that
# change without notice and can break every build, so
# Renovate moves them once a week in a pull request that must build and pass
# the boot test (see .github/renovate.json5).
# BASE_TAG is the Fedora release of Containerfile.helpers (`just fedora-version`).
ARG BASE_TAG="45"
ARG BASE_IMAGE="ghcr.io/ublue-os/base-main:45"
ARG COMMON_IMAGE="ghcr.io/projectbluefin/common:latest@sha256:29b760ff88616dc873e383e90d5af4fa7e5a56536958734220089ddd053b8411"
ARG BREW_IMAGE="ghcr.io/ublue-os/brew:latest@sha256:f125ff47eccf26582d808605a6ec432e9c26fd1a98f1f45658fcd29e683abd4b"

# Bluefin shared files (ujust, uupd, setup, signing, udev...) and Homebrew
FROM ${COMMON_IMAGE} AS common
FROM ${BREW_IMAGE} AS brew

# Build context: scripts + system files, never copied as-is into the final image
FROM scratch AS ctx
COPY build_files /build_files
COPY --from=common /system_files/shared /system_files/common
COPY --from=common /system_files/bluefin /system_files/common-bluefin
COPY --from=brew /system_files /system_files/brew
# Our own files, applied last so they take precedence
COPY system_files /system_files/sterenn
# The guide, for the copy on the computer (10-system-files.sh), and this
# file, which says of which release it speaks (website/guide/build.py)
COPY Containerfile /Containerfile
COPY website/render.py /website/render.py
COPY website/i18n /website/i18n
COPY website/guide /website/guide
# Outputs of Containerfile.helpers (build context "helpers", see `just build`),
# as root's: files of a directory context keep the owner they have on the
# machine that builds
COPY --chown=0:0 --from=helpers /theme/cosmic /system_files/sterenn/usr/share/cosmic
COPY --chown=0:0 --from=helpers /theme/previous /previous_defaults/theme
COPY --chown=0:0 --from=helpers /tour/sterenn-apps /system_files/sterenn/usr/libexec/sterenn-apps
COPY --chown=0:0 --from=helpers /tour/sterenn-parental-daemon /system_files/sterenn/usr/libexec/sterenn-parental-daemon
COPY --chown=0:0 --from=helpers /tour/sterenn-downloads-engine /system_files/sterenn/usr/libexec/sterenn-downloads-engine
COPY --chown=0:0 --from=helpers /tour/sterenn-downloads-relay /system_files/sterenn/usr/libexec/sterenn-downloads-relay
COPY --chown=0:0 --from=helpers /tour/sterenn-family-folder /system_files/sterenn/usr/libexec/sterenn-family-folder
COPY --chown=0:0 --from=helpers /tour/sterenn-backup /system_files/sterenn/usr/libexec/sterenn-backup
COPY --chown=0:0 --from=helpers /tour/sterenn-boot-names /system_files/sterenn/usr/libexec/sterenn-boot-names
COPY --chown=0:0 --from=helpers /tour/sterenn-torrent-gate /system_files/sterenn/usr/libexec/sterenn-torrent-gate
COPY --chown=0:0 --from=helpers /tour/sterenn-family-keys /system_files/sterenn/usr/libexec/sterenn-family-keys
COPY --chown=0:0 --from=helpers /tour/sterenn-family-link /system_files/sterenn/usr/libexec/sterenn-family-link
COPY --chown=0:0 --from=helpers /tour/pam_sterenn_parental.so /system_files/sterenn/usr/lib64/security/pam_sterenn_parental.so
COPY --chown=0:0 --from=helpers /tour/THIRD-PARTY.txt /system_files/sterenn/usr/share/licenses/sterenn-os/THIRD-PARTY.txt
COPY LICENSE /system_files/sterenn/usr/share/licenses/sterenn-os/LICENSE
COPY --chown=0:0 --from=helpers /greeter /greeter
COPY --chown=0:0 --from=helpers /compositor /compositor
COPY --chown=0:0 --from=helpers /store /store
COPY --chown=0:0 --from=helpers /filemanager /filemanager
COPY --chown=0:0 --from=helpers /applets /applets
COPY --chown=0:0 --from=helpers /osd /osd
COPY --chown=0:0 --from=helpers /plymouth /system_files/sterenn/usr/share/plymouth/themes/sterenn
COPY --chown=0:0 --from=helpers /icons /icons
COPY --chown=0:0 --from=helpers /cursors /system_files/sterenn/usr/share/icons
COPY --chown=0:0 --from=helpers /uupd /uupd
# Public key used to verify the image signature on update
COPY cosign.pub /system_files/sterenn/etc/pki/containers/sterenn.pub

FROM ${BASE_IMAGE}

ARG IMAGE_NAME="sterenn"
ARG IMAGE_VENDOR="sterenn-os"
ARG UBLUE_IMAGE_TAG="latest"
ARG VERSION=""
# "warn": package names that differ from build_files/image-diff only warn
# (testing builds of main, 99-tests.sh)
ARG PACKAGE_DRIFT="fail"

RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=cache,dst=/var/cache \
    --mount=type=cache,dst=/var/log \
    --mount=type=tmpfs,dst=/tmp \
    IMAGE_NAME="${IMAGE_NAME}" IMAGE_VENDOR="${IMAGE_VENDOR}" \
    UBLUE_IMAGE_TAG="${UBLUE_IMAGE_TAG}" VERSION="${VERSION}" \
    PACKAGE_DRIFT="${PACKAGE_DRIFT}" \
    /ctx/build_files/build.sh

RUN bootc container lint
