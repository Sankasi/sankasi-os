//! OR20: a window's pixels back from its GPU texture, for the CPU readers (the CPU renderer, screenshots and captures,
//! the open/close animations' snapshots) of a window whose CPU copy was freed after its upload.
//!
//! The GPU path registers its layer textures here (by layer id) with a second handle on its GL context; both live on
//! the thread that owns the context, and a read is a framebuffer on the texture, `glReadPixels`, and the previous
//! framebuffer binding put back, so it is safe in the middle of a frame.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use glow::HasContext;

use crate::state::WindowId;

/// The layer textures of a scene: id to (texture, width, height).
pub type Mirror = Rc<RefCell<HashMap<u64, (glow::Texture, u32, u32)>>>;

struct Registered {
    gl: Rc<glow::Context>,
    textures: Mirror,
}

thread_local! {
    static READBACK: RefCell<Option<Registered>> = const { RefCell::new(None) };
}

/// The layer id a window's client buffer is uploaded under.
pub fn window_layer(id: WindowId) -> u64 {
    (1u64 << 56) | (id.0 << 2) | 2
}

/// Make `textures` readable through `gl` from this thread (the latest GPU path wins).
pub fn register(gl: Rc<glow::Context>, textures: Mirror) {
    READBACK.with(|r| *r.borrow_mut() = Some(Registered { gl, textures }));
}

/// Forget `textures` if they are the registered ones (the GPU path is going away).
pub fn unregister(textures: &Mirror) {
    READBACK.with(|r| {
        let mut r = r.borrow_mut();
        if r.as_ref()
            .is_some_and(|g| Rc::ptr_eq(&g.textures, textures))
        {
            *r = None;
        }
    });
}

/// Whether layer `id` is held as a `w` x `h` texture.
pub fn has_layer(id: u64, w: u32, h: u32) -> bool {
    READBACK.with(|r| {
        r.borrow()
            .as_ref()
            .and_then(|g| g.textures.borrow().get(&id).map(|t| (t.1, t.2) == (w, h)))
            .unwrap_or(false)
    })
}

/// A window's buffer as RGBA bytes (`w` x `h`), read from its texture; None when there is none of that size.
pub fn window_rgba(id: WindowId, w: u32, h: u32) -> Option<Vec<u8>> {
    layer_rgba(window_layer(id), w, h)
}

/// Layer `id` as RGBA bytes, when it is held as a `w` x `h` texture.
pub fn layer_rgba(id: u64, w: u32, h: u32) -> Option<Vec<u8>> {
    READBACK.with(|r| {
        let r = r.borrow();
        let g = r.as_ref()?;
        let tex = {
            let m = g.textures.borrow();
            let t = m.get(&id)?;
            if (t.1, t.2) != (w, h) {
                return None;
            }
            t.0
        };
        let gl: &glow::Context = &g.gl;
        let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
        unsafe {
            let prev = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING);
            let prev_align = gl.get_parameter_i32(glow::PACK_ALIGNMENT);
            let fb = gl.create_framebuffer().ok()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(tex),
                0,
            );
            let complete =
                gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            if complete {
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                gl.read_pixels(
                    0,
                    0,
                    w as i32,
                    h as i32,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut out)),
                );
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, prev_align);
            }
            let prev_fb = u32::try_from(prev)
                .ok()
                .and_then(std::num::NonZeroU32::new)
                .map(glow::NativeFramebuffer);
            gl.bind_framebuffer(glow::FRAMEBUFFER, prev_fb);
            gl.delete_framebuffer(fb);
            complete.then_some(out)
        }
    })
}
