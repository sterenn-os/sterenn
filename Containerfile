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
ARG COMMON_IMAGE="ghcr.io/projectbluefin/common:latest@sha256:493d7e45ab0f9d1018cf2c83296ee240781a6878472f306b0d71058a0155ecb5"
ARG BREW_IMAGE="ghcr.io/ublue-os/brew:latest@sha256:24e334c634da33caac0b4e740780477195a1ef23651810edd89e3da3a519cd75"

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
# Outputs of Containerfile.helpers (build context "helpers", see `just build`),
# as root's: files of a directory context keep the owner they have on the
# machine that builds
COPY --chown=0:0 --from=helpers /theme/cosmic /system_files/sterenn/usr/share/cosmic
COPY --chown=0:0 --from=helpers /theme/previous /previous_defaults/theme
COPY --chown=0:0 --from=helpers /tour/sterenn-tour /system_files/sterenn/usr/libexec/sterenn-tour
COPY --chown=0:0 --from=helpers /tour/sterenn-tools /system_files/sterenn/usr/libexec/sterenn-tools
COPY --chown=0:0 --from=helpers /tour/sterenn-parental-controls /system_files/sterenn/usr/libexec/sterenn-parental-controls
COPY --chown=0:0 --from=helpers /tour/sterenn-parental-daemon /system_files/sterenn/usr/libexec/sterenn-parental-daemon
COPY --chown=0:0 --from=helpers /tour/sterenn-family-folder /system_files/sterenn/usr/libexec/sterenn-family-folder
COPY --chown=0:0 --from=helpers /tour/sterenn-backup /system_files/sterenn/usr/libexec/sterenn-backup
COPY --chown=0:0 --from=helpers /tour/pam_sterenn_parental.so /system_files/sterenn/usr/lib64/security/pam_sterenn_parental.so
COPY --chown=0:0 --from=helpers /tour/THIRD-PARTY.txt /system_files/sterenn/usr/share/licenses/sterenn-os/THIRD-PARTY.txt
COPY LICENSE /system_files/sterenn/usr/share/licenses/sterenn-os/LICENSE
COPY --chown=0:0 --from=helpers /greeter /greeter
COPY --chown=0:0 --from=helpers /compositor /compositor
COPY --chown=0:0 --from=helpers /store /store
COPY --chown=0:0 --from=helpers /filemanager /filemanager
COPY --chown=0:0 --from=helpers /applets /applets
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

RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=cache,dst=/var/cache \
    --mount=type=cache,dst=/var/log \
    --mount=type=tmpfs,dst=/tmp \
    IMAGE_NAME="${IMAGE_NAME}" IMAGE_VENDOR="${IMAGE_VENDOR}" \
    UBLUE_IMAGE_TAG="${UBLUE_IMAGE_TAG}" VERSION="${VERSION}" \
    /ctx/build_files/build.sh

RUN bootc container lint
