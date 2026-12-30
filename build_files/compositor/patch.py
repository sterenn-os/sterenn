#!/usr/bin/python3
"""Patches cosmic-comp, the COSMIC compositor, for Sterenn OS: a black
background until the wallpaper is drawn, and window captures and apps that work
without a graphics card or with a virtual one. Each change is described where
it is made.
Each replacement must match exactly once, so the build fails loudly when a
new upstream version changes this code.
Usage: patch.py <source dir>
"""

import sys

from cosmic_source import replace, src

# Until the wallpaper is drawn, cosmic-comp fills the screen with a fixed dark
# gray (CLEAR_COLOR, "TODO use a theme neutral color" upstream), a gray flash
# between the black boot screen and the wallpaper at startup and at each login.
# Black continues the boot screen instead. Goes when upstream's color is black
# or the theme's.
replace(
    "src/backend/render/mod.rs",
    "pub static CLEAR_COLOR: Color32F = Color32F::new(0.153, 0.161, 0.165, 1.0);",
    """// Sterenn OS: black, as the boot screen, until the wallpaper is drawn
pub static CLEAR_COLOR: Color32F = Color32F::new(0.0, 0.0, 0.0, 1.0);""",
)

# Window captures (the workspaces overview, screenshots) on a screen drawn by
# the processor, as in a virtual machine without 3D, use a renderer that never
# got the compositor's shaders: the first window with blur or rounded corners
# stops the compositor ("Custom Shaders not initialized"), and the session
# with it. That renderer gets them like the others. Goes with the first COSMIC
# whose software renderer gets them itself.
KMS = "src/backend/kms/mod.rs"
if "init_shaders(renderer.borrow_mut())" in (src / KMS).read_text():
    print(f"::warning::{KMS} gives the software renderer its shaders: remove that change", file=sys.stderr)
else:
    replace(
        KMS,
        """    let context = EGLContext::new(&display)?;
    unsafe { Ok(GlowRenderer::new(context)?) }
}""",
        """    let context = EGLContext::new(&display)?;
    let mut renderer = unsafe { GlowRenderer::new(context)? };
    // Sterenn OS: the shaders every other renderer gets (blur, shadows,
    // rounded corners), which window captures need
    super::render::init_shaders(std::borrow::BorrowMut::borrow_mut(&mut renderer))?;
    Ok(renderer)
}""",
    )

# Captures without a graphics card (the workspaces overview's thumbnails):
# cosmic-comp draws the workspaces on its main thread with a renderer that
# shares its objects with the screen's one, which draws on its own thread at
# the same time. The software renderer (llvmpipe) crashes now and then on
# that, which ends the session. Use the separate software renderer, as the
# windows' thumbnails already do. Goes when upstream does the same. The VM
# test of the overview (tests/vm-lib.sh) catches both crashes.
replace(
    "src/state.rs",
    "                if let Some(nodes) = kms_node_cb(kms) {",
    """                // Sterenn OS: without a graphics card, the software renderer,
                // never one that shares the screen's objects
                let nodes = if kms.software_renderer.is_some() { None } else { kms_node_cb(kms) };
                if let Some(nodes) = nodes {""",
)

# Captures in a virtual machine with 3D (virgl, as GNOME Boxes and
# virt-manager offer): the workspaces overview allocates its capture buffers
# on the virtual graphics card, which calls them linear, while the
# compositor only takes buffers there without a stated layout. It refuses
# them and cuts the overview off (zwp_linux_buffer_params_v1 error 7), which
# then never shows. On virgl, captures are offered in shared memory only, as
# without 3D. Goes when upstream takes these buffers.
replace(
    "src/wayland/handlers/image_copy_capture/mod.rs",
    """    if let Some(node) = EGLDevice::device_for_display(renderer.egl_context().display())
        .ok()
        .and_then(|device| device.try_get_render_node().ok().flatten())
    {""",
    """    // Sterenn OS: shared memory only on virgl (virtual machines with 3D),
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
    {""",
)

# Apps drawn by the graphics card in a virtual machine with 3D (virgl), such
# as VS Code and other Electron apps: the virtual card takes buffers only
# without a stated layout, the apps' buffers come back marked linear, and
# the compositor refused them and cut the app off (zwp_linux_buffer_params_v1
# error 7) before its first window. When a card states no layout at all for
# a format, a linear buffer of that format is taken as one without a stated
# layout, which is what it is there. Goes when upstream takes these buffers.
replace(
    KMS,
    """        if dmabuf.node().is_none() && !device.texture_formats.contains(&dmabuf.format()) {
            device = self
                .drm_devices
                .values_mut()
                .find(|device| device.texture_formats.contains(&dmabuf.format()))""",
    """        // Sterenn OS: a linear buffer also goes to a card that states no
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
                .find(|device| takes(&device.texture_formats))""",
)
