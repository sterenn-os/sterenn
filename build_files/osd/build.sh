#!/usr/bin/bash
# Rebuilds Fedora's cosmic-osd package (the password dialog of the system, the
# volume and brightness display, the power dialogs) with the Sterenn OS patch,
# from the same source package and build flags as Fedora. Runs in a Fedora
# container of the same release as the image. The binary is written to /out
# and installed by build_files/24-osd.sh.
#
# session-language.patch: the password dialog says why it asks, and names its
# field, in the language of the session. cosmic-osd tells polkit that every
# session is in American English ("XXX locale" in polkit_agent.rs). It is
# applied with no fuzz: when a new cosmic-osd no longer takes it, this build
# fails and the COSMIC update pull request waits for the patch to be adapted.
# It goes once cosmic-osd gives polkit the session's language.
set -euox pipefail

TOPDIR=/rpmbuild
SPEC="${TOPDIR}/SPECS/cosmic-osd.spec"

dnf5 -y install rpm-build dnf5-plugins patch
mkdir -p /srpm "${TOPDIR}"
dnf5 -y download --srpm --destdir /srpm \
    --enablerepo=fedora-source --enablerepo=updates-source \
    cosmic-osd
dnf5 -y builddep /srpm/cosmic-osd-*.src.rpm
rpm -i --define "_topdir ${TOPDIR}" /srpm/cosmic-osd-*.src.rpm

# Unpack the sources (vendored crates included) and apply Fedora's patches
rpmbuild --define "_topdir ${TOPDIR}" -bp "${SPEC}"

src=""
while IFS= read -r manifest; do
    if grep -q '^name = "cosmic-osd"' "${manifest}"; then
        src="$(dirname "${manifest}")"
        break
    fi
done < <(find "${TOPDIR}/BUILD" -name Cargo.toml -not -path '*/vendor/*')
test -n "${src}"

patch --directory="${src}" --strip=1 --forward --fuzz=0 \
    < "$(dirname "$0")/session-language.patch"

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
bin="$(find "${src}/target/" -type f -newer /tmp/build-start -name cosmic-osd -perm -u+x | head -n1)"
test -n "${bin}"
mkdir -p /out
install -m 0755 -s "${bin}" /out/cosmic-osd
# The patch is in the program
grep -q 'password = Mot de passe' /out/cosmic-osd
# The version the binary was built from, checked against the image's package
rpm -qp --qf '%{VERSION}-%{RELEASE}\n' /srpm/cosmic-osd-*.src.rpm > /out/version
cat /out/version
