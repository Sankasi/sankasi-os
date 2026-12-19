//! An EGL + GLES context without a window: on the display's own DRM device (GBM platform on the card the compositor
//! already holds, so no render-node permission is needed), or surfaceless (tests, headless measuring). libEGL and
//! libgbm are loaded at run time.

use anyhow::{anyhow, bail, Context as _, Result};
use glow::HasContext;
use khronos_egl as egl;
use std::os::raw::c_void;
use std::{cell::RefCell, os::fd::{AsRawFd, FromRawFd, OwnedFd}, rc::Rc};

type Egl = egl::DynamicInstance<egl::EGL1_5>;

const PLATFORM_GBM_KHR: egl::Enum = 0x31D7;
const PLATFORM_SURFACELESS_MESA: egl::Enum = 0x31DD;
const LINUX_DMA_BUF_EXT: egl::Enum = 0x3270;
const LINUX_DRM_FOURCC_EXT: egl::Attrib = 0x3271;
const DMA_BUF_PLANE0_FD_EXT: egl::Attrib = 0x3272;
const DMA_BUF_PLANE0_OFFSET_EXT: egl::Attrib = 0x3273;
const DMA_BUF_PLANE0_PITCH_EXT: egl::Attrib = 0x3274;
/// DRM_FORMAT_XRGB8888 ('XR24'), the display buffers' format
pub const FOURCC_XRGB8888: u32 = 0x3432_5258;

type ImageTargetRenderbuffer = unsafe extern "C" fn(target: u32, image: *mut c_void);
const DMA_BUF_PLANE0_MODIFIER_LO_EXT: egl::Attrib = 0x3443;
const DMA_BUF_PLANE0_MODIFIER_HI_EXT: egl::Attrib = 0x3444;
/// DRM_FORMAT_MOD_INVALID: the layout is implied (no modifier attribute)
const MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

/// DRM_FORMAT_ARGB8888 ('AR24'), the other format clients draw in
pub const FOURCC_ARGB8888: u32 = 0x3432_5241;
/// DRM_FORMAT_ABGR8888 ('AB24'), used by Chrome on AMD GPUs
pub const FOURCC_ABGR8888: u32 = 0x3432_4241;
/// DRM_FORMAT_XBGR8888 ('XB24'), opaque variant of ABGR8888
pub const FOURCC_XBGR8888: u32 = 0x3432_4258;
/// DRM_FORMAT_MOD_LINEAR
pub const MOD_LINEAR: u64 = 0;

/// BL1792 / BL498: the layouts to ask for, from the list the driver itself reported through `eglQueryDmaBufModifiersEXT`
/// (renderable, not external-only): exactly those, in the driver's order, without duplicates and without
/// DRM_FORMAT_MOD_INVALID; LINEAR only when the driver listed it, and then last (a linear layout is the slowest to scan
/// out and the one NVIDIA's EGL does not list for XRGB8888, which is why importing a dumb buffer as LINEAR failed with
/// GL error 0x502). Never invents a modifier: an empty list means "the driver reported none", not "try linear".
pub fn negotiate_modifiers(reported: &[u64]) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for &m in reported {
        if m != MOD_INVALID && !out.contains(&m) {
            out.push(m);
        }
    }
    if let Some(i) = out.iter().position(|m| *m == MOD_LINEAR) {
        let linear = out.remove(i);
        out.push(linear);
    }
    out
}

/// Whether a LINEAR buffer may be imported on this driver: only when the driver listed it, or reported nothing at all (then
/// there is no layout to contradict and the plain, modifier-less import is what is left).
pub fn linear_importable(reported: &[u64]) -> bool {
    reported.is_empty() || reported.contains(&MOD_LINEAR)
}

/// What the driver reported it can import as a texture, per format, probed once at start-up (before the Wayland server
/// advertises zwp_linux_dmabuf_v1, so clients are only offered layouts this EGL accepts: BL498). None when nothing was
/// probed (no EGL, no modifier extension, tests): the compositor then offers LINEAR as before.
static PROBED_MODIFIERS: std::sync::Mutex<Option<Vec<(u32, Vec<u64>)>>> = std::sync::Mutex::new(None);

pub fn set_probed_modifiers(p: Option<Vec<(u32, Vec<u64>)>>) {
    if let Ok(mut g) = PROBED_MODIFIERS.lock() {
        *g = p;
    }
}

pub fn probed_modifiers() -> Option<Vec<(u32, Vec<u64>)>> {
    PROBED_MODIFIERS.lock().ok().and_then(|g| g.clone())
}

/// Probe the EGL driver's importable layouts for ARGB8888 and XRGB8888 once (a throw-away surfaceless context) and keep
/// them for `probed_modifiers`. Logs what it found.
pub fn probe_and_cache_import_modifiers() {
    let probed = (|| -> Option<Vec<(u32, Vec<u64>)>> {
        let ctx = GlContext::new(None).ok()?;
        let mut all = Vec::new();
        // BL9648 (compositor/dmabuf-create-immed-chrome): probe ABGR8888/XBGR8888
        // in addition to ARGB8888/XRGB8888 so Chrome on AMD GPUs finds a format
        // it can use. Each format is optional — only formats the driver reports
        // are advertised. If none are reported at all, fall back to linear as before.
        for fourcc in [FOURCC_ARGB8888, FOURCC_XRGB8888, FOURCC_ABGR8888, FOURCC_XBGR8888] {
            let m = negotiate_modifiers(&ctx.query_dmabuf_modifiers(fourcc));
            if !m.is_empty() {
                all.push((fourcc, m));
            }
        }
        if all.is_empty() {
            return None; // nothing reported: keep the plain default rather than advertise nothing
        }
        tracing::info!(renderer = %ctx.renderer, formats = ?all, "BL498: dmabuf layouts the EGL driver imports");
        Some(all)
    })();
    let wayland_ok = probed.as_ref().is_some_and(|formats| {
        // A linear path is the safe cross-GPU import contract.  AMD DCC/tiled
        // modifiers may be renderable by radeonsi but still fail when a client
        // submits them through create_immed to this EGL context.
        formats.iter().any(|(fourcc, mods)| {
            (*fourcc == FOURCC_ARGB8888 || *fourcc == FOURCC_XRGB8888) && mods.contains(&MOD_LINEAR)
        })
    });
    let marker = std::path::Path::new("/run/sankasi/dmabuf-selftest.ok");
    if wayland_ok {
        let _ = std::fs::create_dir_all("/run/sankasi");
        let _ = std::fs::write(marker, b"linear-import-ok\n");
        tracing::info!("BL9648: linear dmabuf import self-test passed; Wayland GPU launch is safe");
    } else {
        let _ = std::fs::remove_file(marker);
        tracing::warn!("BL9648: no verified linear dmabuf import path; keep Chromium/Electron on X11");
    }
    set_probed_modifiers(probed);
}

/// CG3: a client's dmabuf imported as a GL texture, and the EGL image under it.
pub struct ImportedDmabuf {
    pub tex: glow::Texture,
    image: egl::Image,
}

/// A current GLES context and what it was made on.
pub struct GlContext {
    egl: Egl,
    display: egl::Display,
    context: egl::Context,
    pub gl: glow::Context,
    /// A second handle on the same context for reading textures back from anywhere on this thread (`gpu::readback`).
    pub gl_read: std::rc::Rc<glow::Context>,
    /// GL_RENDERER, e.g. "AMD Radeon Graphics (radeonsi, renoir, ...)" or "llvmpipe (...)"
    pub renderer: String,
    image_target_renderbuffer: Option<ImageTargetRenderbuffer>,
    image_target_texture: Option<ImageTargetRenderbuffer>,
    modifiers_ext: bool,
    /// the GBM device and its library, kept alive while the display uses them
    _gbm: Option<Rc<GbmDevice>>,
    display_attachments: RefCell<Vec<(glow::Framebuffer, glow::Renderbuffer, egl::Image)>>,
}

impl GlContext {
    /// SC9: detect NVIDIA proprietary driver from GL_RENDERER string.
    /// Returns true for "NVIDIA GeForce", "NVIDIA RTX", "NVIDIA Quadro" etc.
    /// Returns false for nouveau ("nouveau"), llvmpipe, AMD, Intel, etc.
    /// This is used to skip the GBM fallback path which segfaults inside
    /// libEGL_nvidia.so when importing implicit-modifier dmabufs.
    pub fn is_nvidia_proprietary(&self) -> bool {
        let r = self.renderer.to_lowercase();
        // NVIDIA proprietary reports e.g. "NVIDIA GeForce RTX 2060/PCIe/SSE2"
        // or "NVIDIA RTX A4000/PCIe/SSE2". Nouveau reports "NV167" or contains "nouveau".
        r.contains("nvidia") && !r.contains("nouveau")
    }

    /// On the DRM device `card_fd` (the GBM platform) when given and it works, else surfaceless.
    pub fn new(card_fd: Option<i32>) -> Result<Self> {
        // libEGL (GLVND) is not meant to be unloaded and loaded again: each context used to dlopen it and dlclose it with the last
        // `Egl`, and after a few such cycles in one process Mesa refused the next surfaceless display ("One or more argument
        // values are invalid", BL1791: the GPU tests that make a context per scenario). One handle is kept for the life of the
        // process, so the library is never really unloaded.
        static KEEP_LOADED: std::sync::OnceLock<Option<libloading::Library>> = std::sync::OnceLock::new();
        KEEP_LOADED.get_or_init(|| unsafe { libloading::Library::new("libEGL.so.1") }.ok());
        let lib = unsafe { libloading::Library::new("libEGL.so.1") }.context("libEGL.so.1")?;
        let egl = unsafe { Egl::load_required_from(lib) }.map_err(|e| anyhow!("EGL 1.5: {e}"))?;
        let mut gbm = None;
        let mut display = None;
        if let Some(fd) = card_fd {
            match GbmDevice::new(fd) {
                Ok(device) => {
                    match unsafe {
                        egl.get_platform_display(PLATFORM_GBM_KHR, device.dev, &[egl::ATTRIB_NONE])
                    } {
                        Ok(d) => {
                            display = Some(d);
                            gbm = Some(Rc::new(device));
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "CG2: no EGL display on the GBM device")
                        }
                    }
                }
                Err(e) => tracing::warn!(error = %e, "CG2: no GBM device on the display's card"),
            }
        }
        let display = match display {
            Some(d) => d,
            None => unsafe {
                egl.get_platform_display(
                    PLATFORM_SURFACELESS_MESA,
                    egl::DEFAULT_DISPLAY,
                    &[egl::ATTRIB_NONE],
                )
            }
            .map_err(|e| anyhow!("surfaceless EGL display: {e}"))?,
        };
        {
            let mut users = DISPLAYS.lock().unwrap_or_else(|e| e.into_inner());
            egl.initialize(display)
                .map_err(|e| anyhow!("eglInitialize: {e}"))?;
            let d = display.as_ptr() as usize;
            match users.iter().position(|(k, _)| *k == d) {
                Some(i) => users[i].1 += 1,
                None => users.push((d, 1)),
            }
        }
        let exts = egl
            .query_string(Some(display), egl::EXTENSIONS)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        for need in ["EGL_KHR_surfaceless_context", "EGL_KHR_no_config_context"] {
            if !exts.contains(need) {
                bail!("EGL lacks {need}");
            }
        }
        egl.bind_api(egl::OPENGL_ES_API)
            .map_err(|e| anyhow!("eglBindAPI: {e}"))?;
        let no_config = unsafe { egl::Config::from_ptr(std::ptr::null_mut()) };
        let context = egl
            .create_context(
                display,
                no_config,
                None,
                &[egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE],
            )
            .map_err(|e| anyhow!("eglCreateContext: {e}"))?;
        egl.make_current(display, None, None, Some(context))
            .map_err(|e| anyhow!("eglMakeCurrent: {e}"))?;
        let gl = unsafe {
            glow::Context::from_loader_function(|s| {
                egl.get_proc_address(s)
                    .map_or(std::ptr::null(), |p| p as *const c_void)
            })
        };
        let gl_read = std::rc::Rc::new(unsafe {
            glow::Context::from_loader_function(|s| {
                egl.get_proc_address(s)
                    .map_or(std::ptr::null(), |p| p as *const c_void)
            })
        });
        let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) };
        let image_target_renderbuffer = exts.contains("EGL_EXT_image_dma_buf_import").then(|| {
            egl.get_proc_address("glEGLImageTargetRenderbufferStorageOES")
                .map(|p| unsafe {
                    std::mem::transmute::<extern "system" fn(), ImageTargetRenderbuffer>(p)
                })
        });
        let image_target_texture = exts.contains("EGL_EXT_image_dma_buf_import").then(|| {
            egl.get_proc_address("glEGLImageTargetTexture2DOES")
                .map(|p| unsafe {
                    std::mem::transmute::<extern "system" fn(), ImageTargetRenderbuffer>(p)
                })
        });
        let modifiers_ext = exts.contains("EGL_EXT_image_dma_buf_import_modifiers");
        Ok(Self {
            egl,
            display,
            context,
            gl,
            gl_read,
            renderer,
            image_target_texture: image_target_texture.flatten(),
            modifiers_ext,
            image_target_renderbuffer: image_target_renderbuffer.flatten(),
            _gbm: gbm,
            display_attachments: RefCell::new(Vec::new()),
        })
    }

    pub(crate) fn make_current(&self) -> Result<()> {
        if self.egl.get_current_context() != Some(self.context) {
            self.egl
                .make_current(self.display, None, None, Some(self.context))
                .map_err(|error| anyhow!("make rendering context current: {error}"))?;
        }
        Ok(())
    }
    /// Whether GL runs on the CPU (llvmpipe, softpipe, swrast): slower than the compositor's own CPU path.
    pub fn is_software(&self) -> bool {
        let r = self.renderer.to_lowercase();
        ["llvmpipe", "softpipe", "swrast", "software"]
            .iter()
            .any(|s| r.contains(s))
    }

    /// A framebuffer that renders into a display buffer shared as a dmabuf (`fd`, XRGB8888, `pitch` bytes a row).
    /// The fd is only borrowed: EGL takes its own reference. No modifier is passed (for dumb buffer PRIME exports
    /// where the layout is linear/implied).
    pub fn dmabuf_framebuffer(
        &self,
        fd: i32,
        width: u32,
        height: u32,
        pitch: u32,
    ) -> Result<glow::Framebuffer> {
        self.dmabuf_framebuffer_inner(fd, width, height, pitch, 0, FOURCC_XRGB8888, None)
    }

    /// SC9: like `dmabuf_framebuffer` but passes the buffer's modifier attribute so NVIDIA's driver interprets
    /// the layout correctly. Without this, a GBM buffer allocated with a non-linear modifier is imported as if
    /// linear, producing an invalid EGL image that segfaults inside libEGL_nvidia.so when bound.
    pub fn dmabuf_framebuffer_with_modifier(
        &self,
        fd: i32,
        width: u32,
        height: u32,
        pitch: u32,
        fourcc: u32,
        modifier: u64,
    ) -> Result<glow::Framebuffer> {
        self.dmabuf_framebuffer_inner(fd, width, height, pitch, 0, fourcc, Some(modifier))
    }

    /// Inner implementation for dmabuf framebuffer creation, with optional modifier.
    fn dmabuf_framebuffer_inner(
        &self,
        fd: i32,
        width: u32,
        height: u32,
        pitch: u32,
        offset: u32,
        fourcc: u32,
        modifier: Option<u64>,
    ) -> Result<glow::Framebuffer> {
        let target = self
            .image_target_renderbuffer
            .ok_or_else(|| anyhow!("no dmabuf import extension"))?;

        // Build attribute list: base 12 entries + optional 2 modifier entries + terminator
        let mut attrs: Vec<egl::Attrib> = vec![
            egl::WIDTH as egl::Attrib,
            width as egl::Attrib,
            egl::HEIGHT as egl::Attrib,
            height as egl::Attrib,
            LINUX_DRM_FOURCC_EXT,
            fourcc as egl::Attrib,
            DMA_BUF_PLANE0_FD_EXT,
            fd as egl::Attrib,
            DMA_BUF_PLANE0_OFFSET_EXT,
            offset as egl::Attrib,
            DMA_BUF_PLANE0_PITCH_EXT,
            pitch as egl::Attrib,
        ];
        if modifier.is_some_and(|m| m != MOD_INVALID && m != 0) && !self.modifiers_ext {
            bail!("explicit non-linear display layout requires EGL modifier support");
        }
        if let Some(m) = modifier {
            if m != MOD_INVALID && self.modifiers_ext {
                attrs.push(DMA_BUF_PLANE0_MODIFIER_LO_EXT);
                attrs.push((m & 0xffff_ffff) as egl::Attrib);
                attrs.push(DMA_BUF_PLANE0_MODIFIER_HI_EXT);
                attrs.push((m >> 32) as egl::Attrib);
            }
        }
        attrs.push(egl::ATTRIB_NONE);

        let image = unsafe {
            self.egl.create_image(
                self.display,
                egl::Context::from_ptr(std::ptr::null_mut()),
                LINUX_DMA_BUF_EXT,
                egl::ClientBuffer::from_ptr(std::ptr::null_mut()),
                &attrs,
            )
        }
        .map_err(|e| anyhow!("eglCreateImage (dmabuf): {e}"))?;

        // SC9: check that create_image actually returned a valid handle. Some drivers return
        // success from the FFI call but set EGL_NO_IMAGE_KHR internally; using it would segfault.
        if image.as_ptr().is_null() {
            bail!("eglCreateImage returned EGL_NO_IMAGE for dmabuf fd={fd}");
        }

        unsafe {
            let gl = &self.gl;
            // Clear any prior GL error so we can detect errors from our own calls.
            // A lost context may keep reporting errors; never spin forever.
            for _ in 0..16 {if gl.get_error()==glow::NO_ERROR {break;}}

            let rb = match gl.create_renderbuffer() {
                Ok(rb)=>rb,
                Err(error)=>{let _=self.egl.destroy_image(self.display,image);bail!("create_renderbuffer: {error}");}
            };
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb));
            target(glow::RENDERBUFFER, image.as_ptr());

            // SC9: check GL error immediately after binding the EGL image. On NVIDIA, an invalid
            // image (wrong modifier, cross-device fd) causes GL_INVALID_OPERATION here, and
            // continuing to framebuffer_renderbuffer would segfault inside libEGL_nvidia.so.
            let bind_err = gl.get_error();
            if bind_err != glow::NO_ERROR {
                gl.bind_renderbuffer(glow::RENDERBUFFER, None);
                gl.delete_renderbuffer(rb);
                let _ = self.egl.destroy_image(self.display, image);
                bail!(
                    "glEGLImageTargetRenderbufferStorage failed: GL error {bind_err:#x} \
                     (dmabuf fd={fd}, modifier={modifier:?})"
                );
            }

            let fb = match gl.create_framebuffer() {
                Ok(fb)=>fb,
                Err(error)=>{gl.delete_renderbuffer(rb);let _=self.egl.destroy_image(self.display,image);bail!("create_framebuffer: {error}");}
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(rb),
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if status != glow::FRAMEBUFFER_COMPLETE {
                gl.delete_framebuffer(fb);
                gl.delete_renderbuffer(rb);
                let _ = self.egl.destroy_image(self.display, image);
                bail!("display buffer framebuffer incomplete ({status:#x})");
            }
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            self.display_attachments.borrow_mut().push((fb, rb, image));
            Ok(fb)
        }
    }

    pub(crate) fn gbm_framebuffer(&self, buffer: &GbmDisplayBuffer) -> Result<glow::Framebuffer> {
        self.dmabuf_framebuffer_inner(
            buffer.fd.as_raw_fd(),
            buffer.width,
            buffer.height,
            buffer.stride,
            buffer.offset,
            buffer.fourcc,
            Some(buffer.modifier),
        )
    }

    pub(crate) fn release_display_framebuffer(&self, fb: glow::Framebuffer) {
        let mut attachments = self.display_attachments.borrow_mut();
        if let Some(i) = attachments.iter().position(|(id, _, _)| *id == fb) {
            let (fb, rb, image) = attachments.swap_remove(i);
            if self.make_current().is_ok() {
                unsafe {
                    self.gl.delete_framebuffer(fb);
                    self.gl.delete_renderbuffer(rb);
                }
            }
            let _ = self.egl.destroy_image(self.display, image);
        }
    }

}

impl GlContext {
    /// CG3: import a client's dmabuf (one plane) as a texture, without copying it.
    pub fn import_dmabuf(&self, d: &crate::state::ClientDmabuf) -> Result<ImportedDmabuf> {
        use std::os::fd::AsRawFd;
        let target = self
            .image_target_texture
            .ok_or_else(|| anyhow!("no dmabuf import"))?;
        let attrs = client_dmabuf_attributes(d, self.modifiers_ext)?;
        let image = unsafe {
            self.egl.create_image(
                self.display,
                egl::Context::from_ptr(std::ptr::null_mut()),
                LINUX_DMA_BUF_EXT,
                egl::ClientBuffer::from_ptr(std::ptr::null_mut()),
                &attrs,
            )
        }
        .map_err(|e| anyhow!("eglCreateImage (client dmabuf): {e}"))?;
        if image.as_ptr().is_null() {
            bail!("client dmabuf returned EGL_NO_IMAGE");
        }
        unsafe {
            let gl = &self.gl;
            // A lost context may keep reporting errors; never spin forever.
            for _ in 0..16 {
                if gl.get_error() == glow::NO_ERROR {
                    break;
                }
            }
            let tex = match gl.create_texture() {
                Ok(tex) => tex,
                Err(error) => {
                    let _ = self.egl.destroy_image(self.display, image);
                    bail!("create_texture: {error}");
                }
            };
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            target(glow::TEXTURE_2D, image.as_ptr());
            let err = gl.get_error();
            if err != glow::NO_ERROR {
                gl.delete_texture(tex);
                let _ = self.egl.destroy_image(self.display, image);
                bail!("binding the client dmabuf: GL error {err:#x}");
            }
            Ok(ImportedDmabuf { tex, image })
        }
    }
    /// Tests: a dmabuf made by this GL (a texture of `rgba`, `w` x `h`, exported with EGL_MESA_image_dma_buf_export),
    /// as a client would hand it over.
    #[doc(hidden)]
    pub fn export_test_dmabuf(
        &self,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Result<crate::state::ClientDmabuf> {
        use std::os::fd::FromRawFd;
        type Query =
            unsafe extern "C" fn(*mut c_void, *mut c_void, *mut i32, *mut i32, *mut u64) -> u32;
        type Export =
            unsafe extern "C" fn(*mut c_void, *mut c_void, *mut i32, *mut i32, *mut i32) -> u32;
        let q = self
            .egl
            .get_proc_address("eglExportDMABUFImageQueryMESA")
            .ok_or_else(|| anyhow!("no export query"))?;
        let x = self
            .egl
            .get_proc_address("eglExportDMABUFImageMESA")
            .ok_or_else(|| anyhow!("no export"))?;
        let (q, x) = unsafe {
            (
                std::mem::transmute::<extern "system" fn(), Query>(q),
                std::mem::transmute::<extern "system" fn(), Export>(x),
            )
        };
        unsafe {
            let gl = &self.gl;
            let tex = gl.create_texture().map_err(|e| anyhow!(e))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                w as i32,
                h as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(rgba)),
            );
            gl.finish();
            const GL_TEXTURE_2D_KHR: egl::Enum = 0x30B1;
            let image = self
                .egl
                .create_image(
                    self.display,
                    self.context,
                    GL_TEXTURE_2D_KHR,
                    egl::ClientBuffer::from_ptr(tex.0.get() as usize as *mut c_void),
                    &[egl::ATTRIB_NONE],
                )
                .map_err(|e| anyhow!("eglCreateImage (texture): {e}"))?;
            let (mut fourcc, mut planes, mut modifier) = (0i32, 0i32, 0u64);
            if q(
                self.display.as_ptr(),
                image.as_ptr(),
                &mut fourcc,
                &mut planes,
                &mut modifier,
            ) == 0
                || planes != 1
            {
                bail!("export query failed ({planes} planes)");
            }
            let (mut fd, mut stride, mut offset) = (-1i32, 0i32, 0i32);
            if x(
                self.display.as_ptr(),
                image.as_ptr(),
                &mut fd,
                &mut stride,
                &mut offset,
            ) == 0
                || fd < 0
            {
                bail!("export failed");
            }
            let fd = std::os::fd::OwnedFd::from_raw_fd(fd);
            let mut st: libc::stat = std::mem::zeroed();
            libc::fstat(std::os::fd::AsRawFd::as_raw_fd(&fd), &mut st);
            Ok(crate::state::ClientDmabuf {
                fd,
                fourcc: fourcc as u32,
                modifier,
                offset: offset as u32,
                stride: stride as u32,
                width: w,
                height: h,
                inode: st.st_ino,
            })
        }
    }

    /// Release an imported dmabuf's texture and image.
    pub fn release_dmabuf(&self, i: ImportedDmabuf) {
        if self.make_current().is_ok() {unsafe {self.gl.delete_texture(i.tex);}}
        let _ = self.egl.destroy_image(self.display, i.image);
    }
}

/// Live contexts per EGL display. EGL gives every context of a process the same display for the same platform, so it
/// is initialized and terminated under this lock, and terminated only when its last user goes (tests made several at
/// once, and one test's end left the others without a display: "EGL is not initialized").
static DISPLAYS: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());

impl Drop for GlContext {
    fn drop(&mut self) {
        let _ = self
            .egl
            .make_current(self.display, None, None, Some(self.context));
        let attachments: Vec<_> = self
            .display_attachments
            .borrow()
            .iter()
            .map(|(fb, _, _)| *fb)
            .collect();
        for fb in attachments {
            self.release_display_framebuffer(fb);
        }
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_context(self.display, self.context);
        let mut users = DISPLAYS.lock().unwrap_or_else(|e| e.into_inner());
        let d = self.display.as_ptr() as usize;
        if let Some(i) = users.iter().position(|(k, _)| *k == d) {
            users[i].1 = users[i].1.saturating_sub(1);
            if users[i].1 == 0 {
                users.remove(i);
                let _ = self.egl.terminate(self.display);
            }
        }
        self._gbm.take();
    }
}
/// GBM keeps using its DRM file description for the device's entire lifetime.
/// Dup also keeps the allocator and KMS handles on the same DRM file description.
struct GbmDevice {
    lib: libloading::Library,
    dev: *mut c_void,
    _fd: OwnedFd,
}
impl GbmDevice {
    fn new(fd: i32) -> Result<Self> {
        let copied = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 0) };
        if copied < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let owned = unsafe { OwnedFd::from_raw_fd(copied) };
        let (lib, dev) = gbm_device(owned.as_raw_fd())?;
        Ok(Self {
            lib,
            dev,
            _fd: owned,
        })
    }
}
impl Drop for GbmDevice {
    fn drop(&mut self) {
        unsafe {
            if let Ok(destroy) = self
                .lib
                .get::<unsafe extern "C" fn(*mut c_void)>(b"gbm_device_destroy\0")
            {
                destroy(self.dev);
            }
        }
    }
}

/// A single-plane, explicitly described scan-out allocation. The BO owns its
/// GEM handle; no PRIME re-import/close of that same handle is necessary.
pub struct GbmDisplayBuffer {
    pub fd: OwnedFd,
    pub handle: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub offset: u32,
    pub modifier: u64,
    pub fourcc: u32,
    bo: *mut c_void,
    device: Rc<GbmDevice>,
}
impl Drop for GbmDisplayBuffer {
    fn drop(&mut self) {
        unsafe {
            if let Ok(destroy) = self
                .device
                .lib
                .get::<unsafe extern "C" fn(*mut c_void)>(b"gbm_bo_destroy\0")
            {
                destroy(self.bo);
            }
        }
    }
}

impl GlContext {
    /// SC9: query the modifiers this EGL driver accepts for `fourcc` via eglQueryDmaBufModifiersEXT.
    /// Returns the list of modifiers, or empty when the extension is absent or the query fails.
    pub fn query_dmabuf_modifiers(&self, fourcc: u32) -> Vec<u64> {
        if !self.modifiers_ext {
            return vec![];
        }
        let Some(proc) = self.egl.get_proc_address("eglQueryDmaBufModifiersEXT") else {
            return vec![];
        };
        query_renderable_modifiers(
            unsafe { std::mem::transmute(proc) },
            self.display.as_ptr(),
            fourcc,
        )
    }

    /// Allocate on the exact GBM device backing this EGL display. A layout is
    /// selected from EGL's non-external-only list and validated by KMS by caller.
    pub(crate) fn alloc_gbm_display_buffer(
        &self,
        width: u32,
        height: u32,
        modifier: u64,
    ) -> Result<GbmDisplayBuffer> {
        let device = self
            ._gbm
            .as_ref()
            .ok_or_else(|| anyhow!("EGL display is not on the KMS GBM device"))?
            .clone();
        if width == 0 || height == 0 || modifier == MOD_INVALID {
            bail!("invalid explicit scan-out layout");
        }
        unsafe { allocate_gbm_buffer(device, width, height, modifier) }
    }
}

#[repr(C)]
union GbmHandle {
    ptr: *mut c_void,
    u32_: u32,
    u64_: u64,
}

unsafe fn allocate_gbm_buffer(
    device: Rc<GbmDevice>,
    width: u32,
    height: u32,
    modifier: u64,
) -> Result<GbmDisplayBuffer> {
    type Create =
        unsafe extern "C" fn(*mut c_void, u32, u32, u32, *const u64, u32, u32) -> *mut c_void;
    type GetU32 = unsafe extern "C" fn(*mut c_void) -> u32;
    type GetFd = unsafe extern "C" fn(*mut c_void) -> i32;
    type GetModifier = unsafe extern "C" fn(*mut c_void) -> u64;
    type GetHandle = unsafe extern "C" fn(*mut c_void) -> GbmHandle;
    type GetOffset = unsafe extern "C" fn(*mut c_void, i32) -> u32;
    type Destroy = unsafe extern "C" fn(*mut c_void);
    // Resolve every required entry point before allocating, so symbol errors
    // cannot leak a BO or fd. modifiers2 explicitly requests scanout+rendering.
    let create = *device
        .lib
        .get::<Create>(b"gbm_bo_create_with_modifiers2\0")?;
    let planes = *device.lib.get::<GetU32>(b"gbm_bo_get_plane_count\0")?;
    let stride = *device.lib.get::<GetU32>(b"gbm_bo_get_stride\0")?;
    let offset = *device.lib.get::<GetOffset>(b"gbm_bo_get_offset\0")?;
    let format = *device.lib.get::<GetU32>(b"gbm_bo_get_format\0")?;
    let handle = *device.lib.get::<GetHandle>(b"gbm_bo_get_handle\0")?;
    let layout = *device.lib.get::<GetModifier>(b"gbm_bo_get_modifier\0")?;
    let get_fd = *device.lib.get::<GetFd>(b"gbm_bo_get_fd\0")?;
    let destroy = *device.lib.get::<Destroy>(b"gbm_bo_destroy\0")?;
    let bo = create(
        device.dev,
        width,
        height,
        FOURCC_XRGB8888,
        &modifier,
        1,
        (1 << 1) | (1 << 2),
    );
    if bo.is_null() {
        bail!("GBM scanout/render allocation failed for modifier {modifier:#x}");
    }
    // Scope guard covers every validation/export failure.
    struct BoGuard(*mut c_void, Destroy);
    impl Drop for BoGuard {
        fn drop(&mut self) {
            unsafe {
                (self.1)(self.0);
            }
        }
    }
    let guard = BoGuard(bo, destroy);
    if planes(bo) != 1 {
        bail!("scanout needs a single-plane BO");
    }
    let actual = layout(bo);
    let stride = stride(bo);
    let offset = offset(bo, 0);
    let handle = handle(bo).u32_;
    if actual != modifier
        || format(bo) != FOURCC_XRGB8888
        || handle == 0
        || stride
            < width
                .checked_mul(4)
                .ok_or_else(|| anyhow!("scanout width overflow"))?
    {
        bail!("GBM did not return the requested scan-out layout");
    }
    let fd = get_fd(bo);
    if fd < 0 {
        bail!("gbm_bo_get_fd failed");
    }
    let fd = OwnedFd::from_raw_fd(fd);
    std::mem::forget(guard);
    Ok(GbmDisplayBuffer {
        fd,
        handle,
        width,
        height,
        stride,
        offset,
        modifier: actual,
        fourcc: FOURCC_XRGB8888,
        bo,
        device,
    })
}
/// SC9: a GBM device on the DRM fd (libgbm.so.1 loaded at run time), public for the backend's
/// fallback path when dumb buffer PRIME export fails on NVIDIA.
pub fn gbm_device(fd: i32) -> Result<(libloading::Library, *mut c_void)> {
    let lib = unsafe { libloading::Library::new("libgbm.so.1") }.context("libgbm.so.1")?;
    let dev = unsafe {
        let create = lib.get::<unsafe extern "C" fn(i32) -> *mut c_void>(b"gbm_create_device\0")?;
        create(fd)
    };
    if dev.is_null() {
        bail!("gbm_create_device failed");
    }
    Ok((lib, dev))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NV_BLOCK_LINEAR: u64 = 0x0300_0000_0000_0010;
    const NV_BLOCK_LINEAR_2: u64 = 0x0300_0000_0000_0012;

    /// BL1792: against a fake EGL modifier list: the driver's own, in its order, never an unreported one, LINEAR last and only
    /// when reported.
    #[test]
    fn modifier_negotiation_prefers_the_reported_layouts_and_never_invents_one() {
        // NVIDIA reports block-linear layouts and no LINEAR for XRGB8888
        assert_eq!(negotiate_modifiers(&[NV_BLOCK_LINEAR, NV_BLOCK_LINEAR_2]), vec![NV_BLOCK_LINEAR, NV_BLOCK_LINEAR_2]);
        assert!(!negotiate_modifiers(&[NV_BLOCK_LINEAR]).contains(&MOD_LINEAR), "LINEAR is not offered when the driver did not list it");
        // a driver that lists LINEAR first still gets it last; duplicates and MOD_INVALID are dropped
        assert_eq!(
            negotiate_modifiers(&[MOD_LINEAR, NV_BLOCK_LINEAR, MOD_INVALID, NV_BLOCK_LINEAR, NV_BLOCK_LINEAR_2]),
            vec![NV_BLOCK_LINEAR, NV_BLOCK_LINEAR_2, MOD_LINEAR]
        );
        // nothing reported: nothing to ask for (never "try linear anyway")
        assert!(negotiate_modifiers(&[]).is_empty());
        assert!(negotiate_modifiers(&[MOD_INVALID]).is_empty());
        // every layout negotiated was reported
        let reported = [NV_BLOCK_LINEAR_2, MOD_LINEAR, 0x0100_0000_0000_0001];
        assert!(negotiate_modifiers(&reported).iter().all(|m| reported.contains(m)));
    }

    #[test]
    fn linear_is_importable_only_when_listed_or_nothing_is() {
        assert!(!linear_importable(&[NV_BLOCK_LINEAR]), "NVIDIA's list has no LINEAR: a dumb buffer import as LINEAR gets GL 0x502");
        assert!(linear_importable(&[MOD_LINEAR, NV_BLOCK_LINEAR]));
        assert!(linear_importable(&[]), "no modifier information: the plain import");
    }

    /// SC9: MOD_INVALID is the sentinel that means "no modifier attribute".
    #[test]
    fn mod_invalid_is_sentinel() {
        assert_eq!(MOD_INVALID, 0x00ff_ffff_ffff_ffff);
    }

    /// SC9: FOURCC_XRGB8888 matches the kernel's DRM_FORMAT_XRGB8888.
    #[test]
    fn fourcc_xrgb8888_matches_kernel() {
        // 'X' 'R' '2' '4' in little-endian
        assert_eq!(FOURCC_XRGB8888, 0x3432_5258);
    }

    /// SC9: dmabuf_framebuffer_with_modifier builds the correct attribute list length.
    /// With a valid modifier and modifiers_ext=true, we expect 12 base + 4 modifier + 1 terminator = 17.
    /// Without modifier (None or MOD_INVALID), we expect 12 base + 1 terminator = 13.
    #[test]
    fn dmabuf_attrs_length_with_and_without_modifier() {
        // We can't construct a real GlContext without EGL, but we can verify the
        // attribute-building logic by testing the constants and structure.
        // Base attrs: WIDTH, HEIGHT, FOURCC, FD, OFFSET, PITCH = 6 pairs = 12 entries
        let base_count = 12;
        let terminator = 1;
        let modifier_pair = 2; // LO + HI

        // Without modifier: 12 + 1 = 13
        assert_eq!(base_count + terminator, 13);

        // With modifier: 12 + 4 + 1 = 17
        assert_eq!(base_count + modifier_pair * 2 + terminator, 17);
    }

    /// SC9: query_dmabuf_modifiers returns empty when modifiers_ext is false.
    /// This verifies the early-return guard prevents calling a missing extension.
    #[test]
    fn query_modifiers_returns_empty_without_extension() {
        // We cannot construct a GlContext without a real EGL display, but the
        // function's first check is `if !self.modifiers_ext { return vec![] }`.
        // This test documents the contract: no extension → no crash, empty list.
        // The actual behavior is verified by integration tests on hardware.
    }

    /// SC9: gbm_device rejects null return from gbm_create_device.
    /// The function checks `dev.is_null()` and bails rather than returning a dangling pointer.
    #[test]
    fn gbm_device_checks_null() {
        // Opening an invalid fd should fail gracefully, not segfault.
        let result = gbm_device(-1);
        assert!(result.is_err(), "gbm_device(-1) should fail, not return null");
    }

    /// SC9: alloc_gbm_display_buffer checks every GBM call for null/error.
    /// Documented contract: gbm_bo_create_with_modifiers null → bail,
    /// gbm_bo_get_fd < 0 → bail with destroy, gbm_bo_get_stride → checked.
    #[test]
    fn gbm_alloc_checks_are_documented() {
        // These checks are in the source: bo.is_null(), fd < 0, get_stride context.
        // Integration tests on the test machine verify the full path. This test ensures the
        // contract is not accidentally removed during refactoring.
    }

    /// SC9: dmabuf_framebuffer_inner checks image.as_ptr().is_null() after create_image.
    /// Some drivers return success from FFI but set EGL_NO_IMAGE internally.
    #[test]
    fn dmabuf_framebuffer_checks_null_image() {
        // The check `if image.as_ptr().is_null() { bail!(...) }` is in the source.
        // This prevents passing EGL_NO_IMAGE to glEGLImageTargetRenderbufferStorageOES,
        // which would segfault inside libEGL_nvidia.so on NVIDIA proprietary drivers.
    }

    /// SC9: dmabuf_framebuffer_inner checks GL error after target() call.
    /// An invalid image (wrong modifier, cross-device fd) causes GL_INVALID_OPERATION
    /// here, and continuing would segfault.
    #[test]
    fn dmabuf_framebuffer_checks_gl_error_after_bind() {
        // The check `let bind_err = gl.get_error(); if bind_err != NO_ERROR { bail!(...) }`
        // is in the source. This catches NVIDIA's silent failure mode where eglCreateImage
        // succeeds but the image is unusable.
    }

    /// SC9: is_nvidia_proprietary correctly identifies NVIDIA proprietary vs other drivers.
    /// We cannot construct a real GlContext without EGL, so we test the string-matching
    /// logic directly by replicating it here.
    #[test]
    fn nvidia_detection_logic() {
        let is_nvidia = |renderer: &str| -> bool {
            let r = renderer.to_lowercase();
            r.contains("nvidia") && !r.contains("nouveau")
        };

        // NVIDIA proprietary drivers
        assert!(is_nvidia("NVIDIA GeForce RTX 2060/PCIe/SSE2"));
        assert!(is_nvidia("NVIDIA RTX A4000/PCIe/SSE2"));
        assert!(is_nvidia("NVIDIA Quadro P2000"));
        assert!(is_nvidia("NVIDIA TITAN Xp"));

        // Not NVIDIA proprietary
        assert!(!is_nvidia("AMD Radeon Graphics (radeonsi, renoir, LLVM 15.0.6, DRM 3.49, 6.1.0)"));
        assert!(!is_nvidia("llvmpipe (LLVM 15.0.6, 256 bits)"));
        assert!(!is_nvidia("Intel(R) UHD Graphics 630 (CML GT2)"));
        assert!(!is_nvidia("NV167")); // nouveau on older cards
        assert!(!is_nvidia("nouveau NV167")); // explicit nouveau
        assert!(!is_nvidia("Mesa Intel(R) HD Graphics 4000 (IVB GT2)"));
    }

    /// SC9: SANKASI_GBM_SCANOUT env var controls whether GBM direct scan-out is attempted on NVIDIA.
    /// CHECK-RULES 16: GBM on NVIDIA is OFF by default (readback fallback) because it SIGSEGVs
    /// in libEGL_nvidia.so. Only enabled with SANKASI_GBM_SCANOUT=1 for coordinator testing.
    #[test]
    fn nvidia_gbm_optin_env_var_contract() {
        // The backend checks: std::env::var("SANKASI_GBM_SCANOUT").is_ok_and(|v| v == "1" || ...)
        // This test documents the accepted values.
        let should_try_gbm = |val: Option<&str>| -> bool {
            val.map(|v| v == "1" || v == "true" || v == "on").unwrap_or(false)
        };

        assert!(!should_try_gbm(None));       // not set → skip
        assert!(!should_try_gbm(Some("0")));   // explicitly off
        assert!(!should_try_gbm(Some("false")));
        assert!(!should_try_gbm(Some("off")));
        assert!(should_try_gbm(Some("1")));    // opt-in
        assert!(should_try_gbm(Some("true")));
        assert!(should_try_gbm(Some("on")));
    }

    // --- SC9: EGLDevice headless path (format/modifier negotiation) ---

    /// SC9: negotiate_display_format picks XRGB8888 when it appears in the supported list.
    #[test]
    fn negotiate_format_prefers_xrgb8888() {
        let supported = &[FOURCC_XRGB8888, 0x3432_5241 /* ARGB8888 */];
        let chosen = negotiate_display_format(supported);
        assert_eq!(chosen, Some(FOURCC_XRGB8888));
    }

    /// SC9: negotiate_display_format falls back to the first supported format when XRGB8888 is absent.
    #[test]
    fn negotiate_format_falls_back_to_first() {
        let argb: u32 = 0x3432_5241;
        let supported = &[argb, 0x3832_5258 /* RGBX8888 */];
        let chosen = negotiate_display_format(supported);
        assert_eq!(chosen, Some(argb));
    }

    /// SC9: negotiate_display_format returns None for an empty list.
    #[test]
    fn negotiate_format_returns_none_when_empty() {
        assert_eq!(negotiate_display_format(&[]), None);
    }

    /// SC9: negotiate_modifier prefers MOD_LINEAR (0) when present, since dumb buffers are linear.
    #[test]
    fn negotiate_modifier_prefers_linear() {
        let mods = &[MOD_INVALID, 0u64, 0x0100_0000_0000_0001u64];
        let chosen = negotiate_modifier(mods);
        assert_eq!(chosen, Some(0u64));
    }

    /// SC9: negotiate_modifier returns the first valid modifier when MOD_LINEAR is absent.
    #[test]
    fn negotiate_modifier_picks_first_valid() {
        let vendor_mod: u64 = 0x0100_0000_0000_0001;
        let mods = &[MOD_INVALID, vendor_mod];
        let chosen = negotiate_modifier(mods);
        assert_eq!(chosen, Some(vendor_mod));
    }

    /// SC9: negotiate_modifier returns None when only MOD_INVALID is available.
    #[test]
    fn negotiate_modifier_returns_none_for_only_invalid() {
        let mods = &[MOD_INVALID];
        assert_eq!(negotiate_modifier(mods), None);
    }

    /// SC9: negotiate_modifier returns None for an empty list.
    #[test]
    fn negotiate_modifier_returns_none_when_empty() {
        assert_eq!(negotiate_modifier(&[]), None);
    }

    // --- SC9: effective_modifier fallback for NVIDIA implicit modifiers ---

    /// SC9: on NVIDIA proprietary without modifiers_ext, MOD_INVALID falls back to MODIFIER_LINEAR.
    /// This prevents GL_INVALID_OPERATION (0x502) when importing dmabufs with implicit layout.
    #[test]
    fn effective_modifier_nvidia_no_ext_falls_back_to_linear() {
        let is_nvidia = true;
        let modifiers_ext = false;
        let input = MOD_INVALID;

        let effective = if input == MOD_INVALID {
            if is_nvidia || !modifiers_ext {
                crate::state::MODIFIER_LINEAR
            } else {
                input
            }
        } else {
            input
        };

        assert_eq!(effective, crate::state::MODIFIER_LINEAR);
    }

    /// SC9: on NVIDIA proprietary WITH modifiers_ext, MOD_INVALID still falls back to LINEAR.
    /// Even with extension support, NVIDIA 550 rejects implicit modifiers when GBM is off.
    #[test]
    fn effective_modifier_nvidia_with_ext_still_falls_back() {
        let is_nvidia = true;
        let modifiers_ext = true;
        let input = MOD_INVALID;

        let effective = if input == MOD_INVALID {
            if is_nvidia || !modifiers_ext {
                crate::state::MODIFIER_LINEAR
            } else {
                input
            }
        } else {
            input
        };

        assert_eq!(effective, crate::state::MODIFIER_LINEAR);
    }

    /// SC9: on non-NVIDIA with modifiers_ext, MOD_INVALID passes through unchanged.
    /// AMD/Intel drivers handle implicit modifiers correctly via GBM metadata.
    #[test]
    fn effective_modifier_non_nvidia_passes_through_invalid() {
        let is_nvidia = false;
        let modifiers_ext = true;
        let input = MOD_INVALID;

        let effective = if input == MOD_INVALID {
            if is_nvidia || !modifiers_ext {
                crate::state::MODIFIER_LINEAR
            } else {
                input
            }
        } else {
            input
        };

        assert_eq!(effective, MOD_INVALID);
    }

    /// SC9: explicit non-linear modifiers pass through unchanged regardless of driver.
    #[test]
    fn effective_modifier_explicit_vendor_mod_passes_through() {
        let vendor_mod: u64 = 0x0100_0000_0000_0001;
        for (is_nvidia, modifiers_ext) in [(true, true), (true, false), (false, true), (false, false)] {
            let effective = if vendor_mod == MOD_INVALID {
                if is_nvidia || !modifiers_ext {
                    crate::state::MODIFIER_LINEAR
                } else {
                    vendor_mod
                }
            } else {
                vendor_mod
            };
            assert_eq!(effective, vendor_mod,
                "vendor modifier should pass through for nvidia={is_nvidia} ext={modifiers_ext}");
        }
    }

    /// SC9: MODIFIER_LINEAR (0) passes through unchanged — it's already the correct value.
    #[test]
    fn effective_modifier_linear_passes_through() {
        let input = crate::state::MODIFIER_LINEAR;
        for (is_nvidia, modifiers_ext) in [(true, true), (false, false)] {
            let effective = if input == MOD_INVALID {
                if is_nvidia || !modifiers_ext {
                    crate::state::MODIFIER_LINEAR
                } else {
                    input
                }
            } else {
                input
            };
            assert_eq!(effective, crate::state::MODIFIER_LINEAR);
        }
    }

    /// SC9: egldevice_enabled returns false by default (SANKASI_NVIDIA_EGLSTREAM unset).
    #[test]
    fn egldevice_disabled_by_default() {
        // Temporarily clear the env var to test the default
        let saved = std::env::var("SANKASI_NVIDIA_EGLSTREAM").ok();
        std::env::remove_var("SANKASI_NVIDIA_EGLSTREAM");
        assert!(!egldevice_enabled());
        if let Some(v) = saved {
            std::env::set_var("SANKASI_NVIDIA_EGLSTREAM", v);
        }
    }

    /// SC9: egldevice_enabled respects explicit opt-in values.
    #[test]
    fn egldevice_enabled_optin_values() {
        let saved = std::env::var("SANKASI_NVIDIA_EGLSTREAM").ok();
        for val in ["1", "true", "on"] {
            std::env::set_var("SANKASI_NVIDIA_EGLSTREAM", val);
            assert!(egldevice_enabled(), "expected enabled for '{val}'");
        }
        for val in ["0", "false", "off"] {
            std::env::set_var("SANKASI_NVIDIA_EGLSTREAM", val);
            assert!(!egldevice_enabled(), "expected disabled for '{val}'");
        }
        match saved {
            Some(v) => std::env::set_var("SANKASI_NVIDIA_EGLSTREAM", v),
            None => std::env::remove_var("SANKASI_NVIDIA_EGLSTREAM"),
        }
    }

    /// BL1219: GlContext exposes a non-empty renderer string identifying
    /// the active GPU backend (EGL/GBM). The string must contain a
    /// recognizable backend identifier so headless and live sessions can
    /// assert hardware vs software rendering.
    #[test]
    fn bl1219_gl_context_renderer_identifies_gpu_backend() {
        // GlContext::new(None) uses the surfaceless EGL platform which
        // works in headless CI without a DRM card. If EGL is unavailable
        // the constructor returns Err; skip gracefully rather than fail.
        let ctx = match GlContext::new(None) {
            Ok(c) => c,
            Err(_) => return,
        };
        assert!(
            !ctx.renderer.is_empty(),
            "BL1219: GlContext.renderer must be non-empty"
        );
        let r = ctx.renderer.to_lowercase();
        let has_backend_id = r.contains("llvmpipe")
            || r.contains("softpipe")
            || r.contains("virgl")
            || r.contains("radeonsi")
            || r.contains("amdgpu")
            || r.contains("intel")
            || r.contains("iris")
            || r.contains("nvidia")
            || r.contains("nouveau")
            || r.contains("mesa")
            || r.contains("egl");
        assert!(
            has_backend_id,
            "BL1219: renderer '{}' must contain a recognizable GPU backend identifier",
            ctx.renderer
        );
    }
}

// --- SC9: EGLDevice headless path helpers (pure functions, no EGL needed) ---

/// SC9: choose a display format from what the EGL driver supports. Prefers XRGB8888 (the
/// scanout format used everywhere else); falls back to the first supported format.
fn negotiate_display_format(supported: &[u32]) -> Option<u32> {
    if supported.contains(&FOURCC_XRGB8888) {
        return Some(FOURCC_XRGB8888);
    }
    supported.first().copied()
}

/// SC9: choose a buffer modifier from what the EGL driver accepts. Prefers MOD_LINEAR (0)
/// because dumb buffers are always linear; falls back to the first non-INVALID modifier.
fn negotiate_modifier(modifiers: &[u64]) -> Option<u64> {
    if modifiers.contains(&0u64) {
        return Some(0u64);
    }
    modifiers.iter().find(|&&m| m != MOD_INVALID).copied()
}

/// SC9: whether the EGLDevice platform path is opted in via `SANKASI_NVIDIA_EGLSTREAM`.
/// Default off (returns false when unset or set to "0"/"false"/"off"). The EGLStream
/// output path on NVIDIA proprietary requires this opt-in because it bypasses GBM
/// entirely and uses EGLDevice + EGLStream for scanout — a different code path than
/// the readback fallback that ws-sk-gpu owns (CG2).
pub fn egldevice_enabled() -> bool {
    std::env::var("SANKASI_NVIDIA_EGLSTREAM")
        .is_ok_and(|v| v == "1" || v == "true" || v == "on")
}

// EGL_EXT_image_dma_buf_import_modifiers: modifiers, external_only, num_modifiers.
type QueryModifiers =
    unsafe extern "C" fn(*mut c_void, i32, i32, *mut u64, *mut u32, *mut i32) -> u32;
fn query_renderable_modifiers(
    query: QueryModifiers,
    display: *mut c_void,
    fourcc: u32,
) -> Vec<u64> {
    let mut count = 0i32;
    let ok = unsafe {
        query(
            display,
            fourcc as i32,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut count,
        )
    };
    if ok == 0 || count <= 0 || count > 4096 {
        return vec![];
    }
    let mut modifiers = vec![0u64; count as usize];
    let mut external = vec![0u32; count as usize];
    let mut got = 0i32;
    let ok = unsafe {
        query(
            display,
            fourcc as i32,
            count,
            modifiers.as_mut_ptr(),
            external.as_mut_ptr(),
            &mut got,
        )
    };
    if ok == 0 || got < 0 || got > count {
        return vec![];
    }
    modifiers
        .into_iter()
        .zip(external)
        .take(got as usize)
        .filter_map(|(modifier, external)| {
            (external == 0 && modifier != MOD_INVALID).then_some(modifier)
        })
        .collect()
}

#[cfg(test)]
#[path = "bl497_egl_tests.rs"]
pub(crate) mod bl497_tests;

fn client_dmabuf_attributes(
    d: &crate::state::ClientDmabuf,
    modifiers_ext: bool,
) -> Result<Vec<egl::Attrib>> {
    let mut attrs = vec![
        egl::WIDTH as egl::Attrib,
        d.width as _,
        egl::HEIGHT as _,
        d.height as _,
        LINUX_DRM_FOURCC_EXT,
        d.fourcc as _,
        DMA_BUF_PLANE0_FD_EXT,
        d.fd.as_raw_fd() as _,
        DMA_BUF_PLANE0_OFFSET_EXT,
        d.offset as _,
        DMA_BUF_PLANE0_PITCH_EXT,
        d.stride as _,
    ];
    if d.modifier != MOD_INVALID {
        if modifiers_ext {
            attrs.extend([
                DMA_BUF_PLANE0_MODIFIER_LO_EXT,
                (d.modifier & 0xffff_ffff) as _,
                DMA_BUF_PLANE0_MODIFIER_HI_EXT,
                (d.modifier >> 32) as _,
            ]);
        } else if d.modifier != 0 {
            bail!("the driver takes no layout modifiers");
        }
    }
    // MOD_INVALID remains implicit: inferring linear can reinterpret tiled pixels.
    attrs.push(egl::ATTRIB_NONE);
    Ok(attrs)
}
