#!/usr/bin/bash
# Build uupd (Universal Blue's update tool) into /out from its source at a
# pinned release, with its own Makefile: the binary, its systemd units and its
# default config, as in the ublue-os/packages COPR package. Built here so that
# the image build does not depend on the COPR servers.
set -euxo pipefail

# Release built, and the commit of its tag, checked after the clone (a tag
# can be moved). Renovate (see .github/renovate.json5) opens a pull request
# on a new release tag, with both.
UUPD_REPO="https://github.com/ublue-os/uupd.git"
UUPD_VERSION="v1.5.10"
UUPD_COMMIT="63f97b0a61b06b39e683993f03c7a096775ede13"

dnf5 -y install git golang make

# Tried 3 times: GitHub failing once must not stop the build
for try in 1 2 3; do
    git clone --quiet --depth 1 --branch "${UUPD_VERSION}" "${UUPD_REPO}" /src && break
    (( try < 3 )) || exit 1
    rm -rf /src
    sleep 30
done
cd /src
test "$(git rev-parse HEAD)" = "${UUPD_COMMIT}"
# Go modules come from the vendor directory of the repository: no download
make build VERSION="${UUPD_VERSION#v}" GO_BUILD_FLAGS="-trimpath -mod=vendor"
make install DESTDIR=/out PREFIX=/usr
# Its rule lets anybody start, stop or restart its units, from any session.
# 20-sterenn-update-check.rules says who may start an update
rm /out/usr/share/polkit-1/rules.d/uupd.rules
# Its license, and those of the Go modules built in (vendor/)
find . -type f \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' \) -not -path './.git/*' \
    -exec install -Dpm 0644 {} /out/usr/share/licenses/uupd/{} \;
test -n "$(find /out/usr/share/licenses/uupd -maxdepth 1 -type f)"

test "$(/out/usr/bin/uupd --version 2>&1 | grep -o '[0-9][0-9.]*' | head -n 1)" = "${UUPD_VERSION#v}"
