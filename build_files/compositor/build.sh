#!/usr/bin/bash
# Rebuilds Fedora's cosmic-comp package (the COSMIC compositor, also used by
# the login screen) with the five changes below, from the same source
# package and build flags as Fedora. Runs in a Fedora container of the same
# release as the image. The binary is written to /out and installed by
# build_files/23-compositor.sh.
#
# Black background: until the wallpaper is drawn, cosmic-comp fills the
# screen with a fixed dark gray (CLEAR_COLOR in src/backend/render/mod.rs,
# "TODO use a theme neutral color" upstream), a gray flash between the black
# boot screen and the wallpaper at startup and at each login. Black continues
# the boot screen instead. Goes when upstream's color is black or the theme's.
# The other four changes are told above their code.
set -euox pipefail

TOPDIR=/rpmbuild
SPEC="${TOPDIR}/SPECS/cosmic-comp.spec"

dnf5 -y install rpm-build dnf5-plugins python3
mkdir -p /srpm "${TOPDIR}"
dnf5 -y download --srpm --destdir /srpm \
    --enablerepo=fedora-source --enablerepo=updates-source \
    cosmic-comp
dnf5 -y builddep /srpm/cosmic-comp-*.src.rpm
rpm -i --define "_topdir ${TOPDIR}" /srpm/cosmic-comp-*.src.rpm

# Unpack the sources (vendored crates included) and apply Fedora's patches
rpmbuild --define "_topdir ${TOPDIR}" -bp "${SPEC}"

src=""
while IFS= read -r manifest; do
    if grep -q '^name = "cosmic-comp"' "${manifest}"; then
        src="$(dirname "${manifest}")"
        break
    fi
done < <(find "${TOPDIR}/BUILD" -name Cargo.toml -not -path '*/vendor/*')
test -n "${src}"

# Each change's lines must be found once: when a new cosmic-comp changes them,
# this build fails and the COSMIC update pull request waits for the "before"
# text
python3 - "${src}/src/backend/render/mod.rs" <<'PY'
import sys
path = sys.argv[1]
before = "pub static CLEAR_COLOR: Color32F = Color32F::new(0.153, 0.161, 0.165, 1.0);"
after = ("// Sterenn OS: black, as the boot screen, until the wallpaper is drawn\n"
         "pub static CLEAR_COLOR: Color32F = Color32F::new(0.0, 0.0, 0.0, 1.0);")
text = open(path, encoding="utf-8").read()
if text.count(before) != 1:
    sys.exit(f"{path}: the CLEAR_COLOR line to replace was found {text.count(before)} times, not once")
open(path, "w", encoding="utf-8").write(text.replace(before, after))
PY

# Window captures (the workspaces overview, screenshots) on a screen drawn by
# the processor, as in a virtual machine without 3D, use a renderer that never
# got the compositor's shaders: the first window with blur or rounded corners
# stops the compositor ("Custom Shaders not initialized"), and the session
# with it. That renderer gets them like the others. Goes when upstream's
# software renderer gets them itself.
python3 - "${src}/src/backend/kms/mod.rs" <<'PY'
import sys
path = sys.argv[1]
before = """    let context = EGLContext::new(&display)?;
    unsafe { Ok(GlowRenderer::new(context)?) }
}"""
after = """    let context = EGLContext::new(&display)?;
    let mut renderer = unsafe { GlowRenderer::new(context)? };
    // Sterenn OS: the shaders every other renderer gets (blur, shadows,
    // rounded corners), which window captures need
    super::render::init_shaders(std::borrow::BorrowMut::borrow_mut(&mut renderer))?;
    Ok(renderer)
}"""
text = open(path, encoding="utf-8").read()
if text.count(before) != 1:
    sys.exit(f"{path}: the software renderer's lines to replace were found {text.count(before)} times, not once")
open(path, "w", encoding="utf-8").write(text.replace(before, after))
PY

# Captures without a graphics card (the workspaces overview's thumbnails):
# cosmic-comp draws the workspaces on its main thread with a renderer that
# shares its objects with the screen's one, which draws on its own thread at
# the same time. The software renderer (llvmpipe) crashes now and then on
# that, which ends the session. Use the separate software renderer, as the
# windows' thumbnails already do. Goes when upstream does the same. The VM
# test of the overview (tests/vm-lib.sh) catches both crashes.
python3 - "${src}/src/state.rs" <<'PY'
import sys
path = sys.argv[1]
before = "                if let Some(nodes) = kms_node_cb(kms) {"
after = ("                // Sterenn OS: without a graphics card, the software renderer,\n"
         "                // never one that shares the screen's objects\n"
         "                let nodes = if kms.software_renderer.is_some() { None } else { kms_node_cb(kms) };\n"
         "                if let Some(nodes) = nodes {")
text = open(path, encoding="utf-8").read()
if text.count(before) != 1:
    sys.exit(f"{path}: the offscreen renderer's line to replace was found {text.count(before)} times, not once")
open(path, "w", encoding="utf-8").write(text.replace(before, after))
PY

# Captures in a virtual machine with 3D (virgl, as GNOME Boxes and
# virt-manager offer): the workspaces overview allocates its capture buffers
# on the virtual graphics card, which calls them linear, while the
# compositor only takes buffers there without a stated layout. It refuses
# them and cuts the overview off (zwp_linux_buffer_params_v1 error 7), which
# then never shows. On virgl, captures are offered in shared memory only, as
# without 3D. Goes when upstream takes these buffers.
python3 - "${src}/src/wayland/handlers/image_copy_capture/mod.rs" <<'PY'
import sys
path = sys.argv[1]
before = """    if let Some(node) = EGLDevice::device_for_display(renderer.egl_context().display())
        .ok()
        .and_then(|device| device.try_get_render_node().ok().flatten())
    {"""
after = """    // Sterenn OS: shared memory only on virgl (virtual machines with 3D),
    // whose capture buffers cannot be imported back
    let virgl = std::borrow::BorrowMut::<GlesRenderer>::borrow_mut(renderer)
        .with_context(|gl| unsafe {
            std::ffi::CStr::from_ptr(
                gl.GetString(smithay::backend::renderer::gles::ffi::RENDERER)
                    as *const std::ffi::c_char,
            )
            .to_bytes()
            .starts_with(b"virgl")
        })
        .unwrap_or(false);
    if let Some(node) = EGLDevice::device_for_display(renderer.egl_context().display())
        .ok()
        .and_then(|device| device.try_get_render_node().ok().flatten())
        .filter(|_| !virgl)
    {"""
text = open(path, encoding="utf-8").read()
if text.count(before) != 1:
    sys.exit(f"{path}: the capture constraints' lines to replace were found {text.count(before)} times, not once")
open(path, "w", encoding="utf-8").write(text.replace(before, after))
PY

# Apps drawn by the graphics card in a virtual machine with 3D (virgl), such
# as VS Code and other Electron apps: the virtual card takes buffers only
# without a stated layout, the apps' buffers come back marked linear, and
# the compositor refused them and cut the app off (zwp_linux_buffer_params_v1
# error 7) before its first window. When a card states no layout at all for
# a format, a linear buffer of that format is taken as one without a stated
# layout, which is what it is there. Goes when upstream takes these buffers.
python3 - "${src}/src/backend/kms/mod.rs" <<'PY'
import sys
path = sys.argv[1]
before = """        if dmabuf.node().is_none() && !device.texture_formats.contains(&dmabuf.format()) {
            device = self
                .drm_devices
                .values_mut()
                .find(|device| device.texture_formats.contains(&dmabuf.format()))"""
after = """        // Sterenn OS: a linear buffer also goes to a card that states no
        // layout for its format (virgl), which takes it as implicit
        let takes = |formats: &FormatSet| {
            use smithay::backend::allocator::Modifier;
            let format = dmabuf.format();
            formats.contains(&format)
                || (format.modifier == Modifier::Linear
                    && formats
                        .iter()
                        .filter(|known| known.code == format.code)
                        .all(|known| known.modifier == Modifier::Invalid)
                    && formats.iter().any(|known| known.code == format.code))
        };
        if dmabuf.node().is_none() && !takes(&device.texture_formats) {
            device = self
                .drm_devices
                .values_mut()
                .find(|device| takes(&device.texture_formats))"""
text = open(path, encoding="utf-8").read()
if text.count(before) != 1:
    sys.exit(f"{path}: the dmabuf import check to replace was found {text.count(before)} times, not once")
open(path, "w", encoding="utf-8").write(text.replace(before, after))
PY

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
# Build only (no new %prep, which would undo the change)
rpmbuild --define "_topdir ${TOPDIR}" -bc --short-circuit "${SPEC}"

bin="$(find "${src}/target/" -type f -newer /tmp/build-start -name cosmic-comp -perm -u+x | head -n1)"
test -n "${bin}"
mkdir -p /out
# Without debug data: Fedora's Rust build flags keep it (-Cdebuginfo=2), and
# only its %install step, which is not run here, strips it
install -m 0755 -s "${bin}" /out/cosmic-comp
# The version the binary was built from, checked against the image's package
rpm -qp --qf '%{VERSION}-%{RELEASE}\n' /srpm/cosmic-comp-*.src.rpm > /out/version
cat /out/version
