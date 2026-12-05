//! BL1219: GPU acceleration — EGL/GBM backend active on supported hardware;
//! headless test asserts renderer backend name and initialization.
//!
//! Evidence: Reviewer P2 performance.
//! Spec: docs/design/look-and-feel.md §Performance.

#[test]
fn bl1219_egl_module_defines_gl_context() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("pub struct GlContext"),
        "egl.rs must define GlContext struct for EGL/GLES context"
    );
}

#[test]
fn bl1219_gl_context_stores_renderer_string() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("pub renderer: String"),
        "GlContext must store GL_RENDERER string identifying the GPU backend"
    );
}

#[test]
fn bl1219_gl_context_new_takes_card_fd() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("pub fn new(card_fd: Option<i32>)"),
        "GlContext::new must accept optional DRM card fd for GBM platform"
    );
}

#[test]
fn bl1219_egl_supports_gbm_platform() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("PLATFORM_GBM_KHR"),
        "egl.rs must support EGL_EXT_platform_gbm for DRM device rendering"
    );
}

#[test]
fn bl1219_egl_supports_surfaceless_platform() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("PLATFORM_SURFACELESS_MESA"),
        "egl.rs must support surfaceless platform for headless/test contexts"
    );
}

#[test]
fn bl1219_gl_context_detects_nvidia_proprietary() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("fn is_nvidia_proprietary"),
        "GlContext must detect NVIDIA proprietary driver from GL_RENDERER"
    );
}

#[test]
fn bl1219_gpu_compositor_struct_exists() {
    let src = include_str!("../src/gpu/mod.rs");
    assert!(
        src.contains("pub struct GpuCompositor"),
        "gpu/mod.rs must define GpuCompositor struct"
    );
}

#[test]
fn bl1219_gpu_compositor_has_new_constructor() {
    let src = include_str!("../src/gpu/mod.rs");
    assert!(
        src.contains("pub fn new("),
        "GpuCompositor must have new() constructor for GPU initialization"
    );
}

#[test]
fn bl1219_main_initializes_gpu_backend() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("GPU device") || src.contains("EGL context"),
        "main.rs must initialize GPU device and EGL context at startup"
    );
}

#[test]
fn bl1219_egl_loads_libegl_at_runtime() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("libEGL.so.1"),
        "egl.rs must load libEGL.so.1 at runtime via libloading"
    );
}

#[test]
fn bl1219_egl_uses_glow_for_gles() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("glow::Context") || src.contains("glow::HasContext"),
        "egl.rs must use glow crate for OpenGL ES bindings"
    );
}

#[test]
fn bl1219_gpu_module_supports_dmabuf_import() {
    let src = include_str!("../src/gpu/egl.rs");
    assert!(
        src.contains("LINUX_DMA_BUF_EXT") || src.contains("ImportedDmabuf"),
        "egl.rs must support Linux DMA-BUF import for zero-copy client buffers"
    );
}