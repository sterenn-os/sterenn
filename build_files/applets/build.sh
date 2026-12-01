#!/usr/bin/bash
# Rebuilds Fedora's cosmic-applets package (all the panel applets, one
# program) with the Sterenn OS patch, from the same source package and build
# flags as Fedora. Runs in a Fedora container of the same release as the
# image; the binary is written to /out and installed by
# build_files/24-applets.sh.
#
# power-switch-user.patch adds "Switch user" to the power menu, between
# "Lock screen" and "Log out", with at least two accounts that can log in
# (cosmic-applet-power/src/switch_user.rs, see
# /usr/libexec/sterenn-switch-user). It is applied with no fuzz: when a new
# cosmic-applets no longer takes it, this build fails and the COSMIC update
# pull request waits for the patch to be adapted.
set -euox pipefail

TOPDIR=/rpmbuild
SPEC="${TOPDIR}/SPECS/cosmic-applets.spec"

dnf5 -y install rpm-build dnf5-plugins patch
mkdir -p /srpm "${TOPDIR}"
dnf5 -y download --srpm --destdir /srpm \
    --enablerepo=fedora-source --enablerepo=updates-source \
    cosmic-applets
dnf5 -y builddep /srpm/cosmic-applets-*.src.rpm
rpm -i --define "_topdir ${TOPDIR}" /srpm/cosmic-applets-*.src.rpm

# Unpack the sources (vendored crates included) and apply Fedora's patches
rpmbuild --define "_topdir ${TOPDIR}" -bp "${SPEC}"

src=""
while IFS= read -r manifest; do
    if [[ -d "$(dirname "${manifest}")/cosmic-applet-power" ]]; then
        src="$(dirname "${manifest}")"
        break
    fi
done < <(find "${TOPDIR}/BUILD" -name Cargo.toml -not -path '*/vendor/*')
test -n "${src}"

# COSMIC has no way to switch user (https://github.com/pop-os/cosmic-greeter/issues/465):
# once it has one, it replaces ours, which is then removed from the patch
# (and from the lock and login screens, build_files/greeter)
if grep -rqiE 'switch[-_ ]?user|user[-_ ]?switch|fast[-_ ]?user' \
    "${src}/cosmic-applet-power/src" "${src}/cosmic-applet-power/i18n/en"; then
    echo "cosmic-applet-power now has its own way to switch user: use it and remove Sterenn OS's" >&2
    exit 1
fi

patch --directory="${src}" --strip=1 --forward --fuzz=0 \
    < "$(dirname "$0")/power-switch-user.patch"
grep -q 'Sterenn OS: "Switch user"' "${src}/cosmic-applet-power/src/lib.rs"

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
# Build only (no new %prep, which would undo the patch)
rpmbuild --define "_topdir ${TOPDIR}" -bc --short-circuit "${SPEC}"

# Without debug data: Fedora's Rust build flags keep it (-Cdebuginfo=2), and
# only its %install step, which is not run here, strips it
bin="$(find "${src}/target/" -type f -newer /tmp/build-start -name cosmic-applets -perm -u+x | head -n1)"
test -n "${bin}"
mkdir -p /out
install -m 0755 -s "${bin}" /out/cosmic-applets
# The text of the new entry is in the program
grep -q 'sterenn-switch-user' /out/cosmic-applets
# The version the binary was built from, checked against the image's package
rpm -qp --qf '%{VERSION}-%{RELEASE}\n' /srpm/cosmic-applets-*.src.rpm > /out/version
cat /out/version
