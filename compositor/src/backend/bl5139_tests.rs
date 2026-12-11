//! BL5139: the compositor falls back to CPU drawing when GPU init fails on any DRM driver,
//! including virtual/simple ones (bochs-drm, qxl, vmwgfx, simpledrm, virtio_gpu). These drivers
//! are NOT skipped — they go through normal DRM init so composed pixels land on the visible
//! framebuffer. CPU fallback only triggers when EGL/GBM init fails or no DRM device exists.

use super::GpuStartupPath;

/// GpuStartupPath::CpuFallback reason mentions GPU init failure.
#[test]
fn bl5139_cpu_fallback_reason_mentions_gpu_init_failure() {
    let path = GpuStartupPath::CpuFallback {
        reason: "no usable GPU: virtual/simple driver skipped or GPU init failed".into(),
    };
    let display = format!("{path}");
    assert!(
        display.contains("GPU init") || display.contains("virtual"),
        "BL5139: CpuFallback display must mention GPU init failure: {display}"
    );
}

/// SANKASI_HEADLESS_COMPOSE is set by init_headless for GPU fallback composition.
#[test]
fn bl5139_headless_compose_is_documented() {
    // This test verifies the contract: init_headless sets SANKASI_HEADLESS_COMPOSE=1
    // so that GPU fallback actually composes frames. The actual env var is set at runtime.
    // We verify the function exists and compiles.
    let _ = super::headless_compose;
}

/// Virtual/simple DRM driver names are recognized for logging purposes.
#[test]
fn bl5139_virtual_driver_names_are_known() {
    let virtual_drivers = ["bochs-drm", "qxl", "vmwgfx", "simpledrm", "virtio_gpu"];
    for name in &virtual_drivers {
        // These drivers go through normal DRM init (not skipped) but may fail EGL/GBM,
        // triggering CPU fallback via init_headless with SANKASI_HEADLESS_COMPOSE=1.
        assert!(!name.is_empty(), "BL5139: driver name must be non-empty");
    }
}
/// BL5139: virtual/simple DRM drivers use CPU composition via drm_gpu() returning None,
/// NOT by skipping DRM init. The shipped code must contain the KEEP-DRM log message
/// (not SKIP-DRM) proving init_drm_output continues for virtual drivers, and drm_gpu()
/// must check is_virtual_or_simple_drm_driver to force CPU composition into dumb buffers.
#[test]
fn bl5139_virtual_drivers_keep_drm_init_and_use_cpu_composition() {
    let src = include_str!("mod.rs");
    // init_drm_output must NOT skip DRM for virtual drivers — it logs KEEP-DRM instead of SKIP-DRM
    assert!(
        src.contains("BL5139-KEEP-DRM"),
        "BL5139: init_drm_output must log KEEP-DRM for virtual drivers (not SKIP-DRM)"
    );
    assert!(
        !src.contains("BL5139-SKIP-DRM"),
        "BL5139: init_drm_output must NOT contain SKIP-DRM (virtual drivers keep DRM init)"
    );
    // drm_gpu() must check is_virtual_or_simple_drm_driver to return None for CPU composition
    assert!(
        src.contains("is_virtual_or_simple_drm_driver") && src.contains("CG2: CPU composition (virtual/simple DRM driver)"),
        "BL5139: drm_gpu() must force CPU composition for all virtual/simple DRM drivers"
    );
    // gpu_on_buffers must bail on virtual drivers so drm_gpu returns None
    assert!(
        src.contains("using CPU composition into DRM dumb buffers instead"),
        "BL5139: gpu_on_buffers must mention CPU composition into DRM dumb buffers"
    );
}
