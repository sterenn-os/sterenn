#!/usr/bin/bash
# Rebuilds Fedora's cosmic-greeter package (the login and lock screens) from
# the same source package and build flags as Fedora, with three changes: the
# Sterenn OS wallpaper as its built-in background, user-switch.patch
# (docs/maintaining.md lists what it changes) and zbus.patch. Runs in a Fedora
# container of the same release as the image. The login screen and its service
# (cosmic-greeter-daemon) are written to /out and installed by
# build_files/23-greeter.sh.
#
# The background: until a user has opened a session once, and on a screen
# that user never used, the login screen has no saved wallpaper to show and
# falls back to the image compiled into it.
# Usage: build.sh <wallpaper.jpg> [tests/greeter]
set -euox pipefail

WALLPAPER="$1"
TOPDIR=/rpmbuild
SPEC="${TOPDIR}/SPECS/cosmic-greeter.spec"

dnf5 -y install rpm-build dnf5-plugins python3 patch
mkdir -p /srpm "${TOPDIR}"
dnf5 -y download --srpm --destdir /srpm \
    --enablerepo=fedora-source --enablerepo=updates-source \
    cosmic-greeter
dnf5 -y builddep /srpm/cosmic-greeter-*.src.rpm
rpm -i --define "_topdir ${TOPDIR}" /srpm/cosmic-greeter-*.src.rpm

# Unpack the sources (vendored crates included) and apply Fedora's patches
rpmbuild --define "_topdir ${TOPDIR}" -bp "${SPEC}"

src=""
while IFS= read -r manifest; do
    if grep -q '^name = "cosmic-greeter"' "${manifest}"; then
        src="$(dirname "${manifest}")"
        break
    fi
done < <(find "${TOPDIR}/BUILD" -name Cargo.toml -not -path '*/vendor/*')
test -n "${src}"

# The fallback compiled in must be a single res/background.* file, or the
# replacement would do nothing. The JPEG is copied as is, even over a .png:
# the greeter (iced) reads the image format from the content, not the name.
fallback="$(grep -o 'include_bytes!("\.\./res/background\.[a-z]*")' "${src}/src/common.rs" \
    | sed 's|^include_bytes!("\.\./\(.*\)")$|\1|' | sort -u)"
test "$(printf '%s\n' "${fallback}" | grep -c .)" = 1
test -f "${src}/${fallback}"
install -m 0644 "${WALLPAPER}" "${src}/${fallback}"

# COSMIC has no way to switch user (https://github.com/pop-os/cosmic-greeter/issues/465):
# once it has one, it replaces ours, which is then removed from the patch
# (and from the power menu, build_files/applets)
if grep -rqiE 'switch[-_ ]?user|user[-_ ]?switch|fast[-_ ]?user' "${src}/src" "${src}/i18n/en"; then
    echo "cosmic-greeter now has its own way to switch user: use it and remove Sterenn OS's" >&2
    exit 1
fi

# user-switch.next.patch, when there is one, is the same change for the code
# of the next COSMIC. No fuzz: when a new cosmic-greeter takes neither, this
# build fails and the COSMIC update pull request waits for it to be adapted.
switch_user="$(dirname "$0")/user-switch.patch"
next="$(dirname "$0")/user-switch.next.patch"
if [ -f "${next}" ] && ! patch --directory="${src}" --strip=1 --forward --fuzz=0 --dry-run \
    < "${switch_user}" >/dev/null; then
    echo "::warning::cosmic-greeter takes user-switch.next.patch: rename it to user-switch.patch"
    switch_user="${next}"
fi
patch --directory="${src}" --strip=1 --forward --fuzz=0 < "${switch_user}"
grep -q 'Sterenn OS: with 2 accounts or more' "${src}/src/greeter.rs"
grep -q 'Sterenn OS: "Switch user"' "${src}/src/lib.rs"
python3 "$(dirname "$0")/english_only.py" "${src}/i18n"

# zbus.patch gives Cargo.lock the zbus that fixes RUSTSEC-2026-0740. Fedora's
# vendor/ only holds the crates of its own lock, so it is filled again from
# the patched one. Skipped once Fedora's cosmic-greeter has zbus 6.10.0 and
# 5.19.2 or later: this step and the patch can go then.
if "$(dirname "$0")/old-zbus.sh" "${src}/Cargo.lock"; then
    patch --directory="${src}" --strip=1 --forward --fuzz=0 \
        < "$(dirname "$0")/zbus.patch"
    (
        cd "${src}"
        # Fedora's configuration replaces crates.io with vendor/: aside meanwhile
        mv .cargo/config.toml /tmp/cargo-config.toml
        rm -rf vendor
        CARGO_HOME=/tmp/cargo-home CARGO_NET_RETRY=10 cargo vendor --locked vendor >/dev/null
        mv /tmp/cargo-config.toml .cargo/config.toml
    )
    grep -qx 'version = "6.11.0"' "${src}/vendor/zbus/Cargo.toml"
else
    grep -qx 'name = "zbus"' "${src}/Cargo.lock"
    echo "cosmic-greeter has fixed zbus (6.10.0, 5.19.2 or later): remove zbus.patch" >&2
fi

# The tests, each at the end of the source file of the same name: they run,
# and nothing is built (check-cosmic-patches.yml)
if [ -n "${2:-}" ]; then
    for tests in "$2"/*.rs; do
        cat "${tests}" >> "${src}/src/$(basename "${tests}")"
    done
    written="$(cat "$2"/*.rs | grep -cE '#\[(tokio::)?test\]')"
    cd "${src}"
    # (its build script asks git for the last two, set by Fedora's build)
    CARGO_PROFILE_DEV_DEBUG=0 VERGEN_GIT_COMMIT_DATE=none VERGEN_GIT_SHA=none \
        cargo test --offline --locked --lib sterenn_tests | tee "${TOPDIR}/tests.log"
    # (cargo is content with no test at all)
    [ "$(grep -c '^test .* ok$' "${TOPDIR}/tests.log")" -eq "${written}" ]
    exit
fi

# Compiled crates kept from the previous build in CARGO_CACHE_DIR
# (Containerfile.helpers). The package's own sources are touched, so they
# always compile again even when the unpacked files carry older dates.
if [ -n "${CARGO_CACHE_DIR:-}" ]; then
    mkdir -p "${CARGO_CACHE_DIR}/target"
    rm -rf "${src}/target"
    ln -s "${CARGO_CACHE_DIR}/target" "${src}/target"
    find "${src}" \( -path '*/vendor' -o -path "${src}/target" \) -prune -o -type f -exec touch {} +
fi

# Binaries older than this build (kept in CARGO_CACHE_DIR) are not used
touch /tmp/build-start
# Build only (no new %prep, which would undo the replacement)
rpmbuild --define "_topdir ${TOPDIR}" -bc --short-circuit "${SPEC}"

built() { # <program>: its path
    find "${src}/target/" -type f -newer /tmp/build-start -name "$1" -perm -u+x | head -n1
}
bin="$(built cosmic-greeter)"
daemon="$(built cosmic-greeter-daemon)"
test -n "${bin}"
test -n "${daemon}"
# The wallpaper really is inside the binary
python3 - "${bin}" "${WALLPAPER}" <<'PY'
import sys
binary = open(sys.argv[1], "rb").read()
image = open(sys.argv[2], "rb").read()
if image not in binary:
    sys.exit("the Sterenn OS wallpaper is not embedded in cosmic-greeter")
PY
mkdir -p /out
# Without debug data: Fedora's Rust build flags keep it (-Cdebuginfo=2), and
# only its %install step, which is not run here, strips it (about 0.1 GB per
# program in the image and the ISO)
install -m 0755 -s "${bin}" /out/cosmic-greeter
install -m 0755 -s "${daemon}" /out/cosmic-greeter-daemon
# The version they were built from, checked against the image's package
rpm -qp --qf '%{VERSION}-%{RELEASE}\n' /srpm/cosmic-greeter-*.src.rpm > /out/version
cat /out/version
