#!/usr/bin/bash
# Build uwelcome, which prints the welcome banner of a terminal, into /out from
# its source at a pinned release. Its settings are ours (/etc/uwelcome).
set -euxo pipefail

# Release built, and the commit of its tag, checked after the clone (a tag
# can be moved). Renovate (see .github/renovate.json5) opens a pull request
# on a new release tag, with both.
UWELCOME_REPO="https://github.com/projectbluefin/uwelcome.git"
UWELCOME_VERSION="v0.5.1"
UWELCOME_COMMIT="c0a8748cb00eebfe313a985e6d3e47b0aa99795b"

dnf5 -y install git golang

# Tried 3 times: GitHub failing once must not stop the build
for try in 1 2 3; do
    git clone --quiet --depth 1 --branch "${UWELCOME_VERSION}" "${UWELCOME_REPO}" /src && break
    (( try < 3 )) || exit 1
    rm -rf /src
    sleep 30
done
cd /src
test "$(git rev-parse HEAD)" = "${UWELCOME_COMMIT}"

# The Go modules, each one checked against go.sum. Fedora's Go builds them: a
# release that needs a newer one fails here rather than downloads it
export GOFLAGS="-mod=readonly -trimpath" GOTOOLCHAIN=local CGO_ENABLED=0
for try in 1 2 3; do
    go mod download && break
    (( try < 3 )) || exit 1
    sleep 30
done
go build -ldflags="-s -w" -o /out/usr/bin/uwelcome .

# Its license, and those of the Go modules built in
licenses=/out/usr/share/licenses/uwelcome
install -Dpm 0644 -t "${licenses}" LICENSE
go list -deps -f '{{with .Module}}{{if .Dir}}{{.Path}} {{.Dir}}{{end}}{{end}}' . | sort -u | while read -r module dir; do
    [[ "${dir}" != /src ]] || continue
    find "${dir}" -maxdepth 1 -type f \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' \) \
        -exec install -Dpm 0644 -t "${licenses}/${module}" {} +
    test -d "${licenses}/${module}" || { echo "${module}: no license found"; exit 1; }
done

test "$(/out/usr/bin/uwelcome version)" = "${UWELCOME_VERSION#v}"
