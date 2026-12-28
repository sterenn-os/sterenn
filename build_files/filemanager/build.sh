#!/usr/bin/bash
# Rebuilds Fedora's cosmic-files package with the Sterenn OS patch (see
# patch.py), from the same source package and build flags as Fedora. Runs in a
# Fedora container of the same release as the image. The binary is written to
# /out and installed by build_files/24-filemanager.sh.
set -euox pipefail

TOPDIR=/rpmbuild
SPEC="${TOPDIR}/SPECS/cosmic-files.spec"

dnf5 -y install rpm-build dnf5-plugins python3
mkdir -p /srpm "${TOPDIR}"
dnf5 -y download --srpm --destdir /srpm \
    --enablerepo=fedora-source --enablerepo=updates-source \
    cosmic-files
dnf5 -y builddep /srpm/cosmic-files-*.src.rpm
rpm -i --define "_topdir ${TOPDIR}" /srpm/cosmic-files-*.src.rpm

# Unpack the sources (vendored crates included) and apply Fedora's patches
rpmbuild --define "_topdir ${TOPDIR}" -bp "${SPEC}"

src=""
while IFS= read -r manifest; do
    if grep -q '^name = "cosmic-files"' "${manifest}"; then
        src="$(dirname "${manifest}")"
        break
    fi
done < <(find "${TOPDIR}/BUILD" -name Cargo.toml -not -path '*/vendor/*')
test -n "${src}"

python3 /filemanager/patch.py "${src}"
python3 /filemanager/english_only.py "${src}/i18n"

# Compiled crates kept from the previous build in CARGO_CACHE_DIR
# (Containerfile.helpers). The package's own sources are touched, so they
# always compile again even when the unpacked files carry older dates.
if [ -n "${CARGO_CACHE_DIR:-}" ]; then
    mkdir -p "${CARGO_CACHE_DIR}/target"
    rm -rf "${src}/target"
    ln -s "${CARGO_CACHE_DIR}/target" "${src}/target"
    find "${src}" \( -path '*/vendor' -o -path "${src}/target" \) -prune -o -type f -exec touch {} +
    # cargo does not look at the dates of vendored crates: the one patch.py
    # changes is compiled again by forgetting it (old and new layouts of
    # cargo's build directory)
    find "${CARGO_CACHE_DIR}/target" \( -path '*/.fingerprint/iced_tiny_skia-*' \
        -o -path '*/build/iced_tiny_skia' \) -prune -exec rm -rf {} +
fi

# Binaries older than this build (kept in CARGO_CACHE_DIR) are not used
touch /tmp/build-start
# Build only (no new %prep, which would undo the patch)
rpmbuild --define "_topdir ${TOPDIR}" -bc --short-circuit "${SPEC}"

# The file manager, and the applet (desktop icons) that shares its code.
# Without debug data: Fedora's Rust build flags keep it (-Cdebuginfo=2), and
# only its %install step, which is not run here, strips it (about 0.1 GB per
# program in the image and the ISO)
mkdir -p /out/bin
for name in cosmic-files cosmic-files-applet; do
    bin="$(find "${src}/target/" -type f -newer /tmp/build-start -name "${name}" -perm -u+x | head -n1)"
    if [ -n "${bin}" ]; then
        install -m 0755 -s "${bin}" "/out/bin/${name}"
    fi
done
test -x /out/bin/cosmic-files
# Built with the patched iced: the message of the panic it removes is gone
for bin in /out/bin/*; do
    if grep -aq "Create pixel map" "${bin}"; then
        echo "${bin} was built without the iced patch (patch.py)" >&2
        exit 1
    fi
done
# The version the binary was built from, checked against the image's package
rpm -qp --qf '%{VERSION}-%{RELEASE}\n' /srpm/cosmic-files-*.src.rpm > /out/version
cat /out/version
