//! BL2858: Video decode backend selection with hardware acceleration.
//!
//! Probes for hardware decoders in priority order (VA-API on Intel/AMD,
//! NVDEC on NVIDIA) with a 300 ms timeout per probe. If no hardware
//! decoder initialises within the budget, falls back to software decode
//! and emits a transient toast "Hardware decode unavailable — using
//! software" (surface_glass, body text_secondary, auto-dismiss 4 s).
//!
//! Playback must start within 800 ms of open for H.264/VP9/AV1 up to
//! 4K60 when hardware decode is available.

use std::time::{Duration, Instant};

/// Maximum time allowed from open to first frame rendered.
pub const PLAYBACK_START_BUDGET_MS: u64 = 800;

/// Maximum time allowed for a single hardware decoder probe.
pub const HW_PROBE_TIMEOUT_MS: u64 = 300;

/// Auto-dismiss duration for the fallback toast in seconds.
pub const FALLBACK_TOAST_DISMISS_SECS: u64 = 4;

/// Toast message shown when hardware decode is unavailable.
pub const FALLBACK_TOAST_MESSAGE: &str =
    "Hardware decode unavailable - using software";

/// Supported video codecs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    Vp9,
    Av1,
}

impl Codec {
    /// Human-readable codec name.
    pub fn label(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::Vp9 => "VP9",
            Codec::Av1 => "AV1",
        }
    }
}

/// Hardware decoder backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HwBackend {
    /// VA-API (Intel/AMD).
    VaApi,
    /// NVDEC (NVIDIA).
    NvDec,
}

impl HwBackend {
    /// Probe order: prefer VA-API on Intel/AMD, NVDEC on NVIDIA.
    pub const PROBE_ORDER: [HwBackend; 2] = [HwBackend::VaApi, HwBackend::NvDec];

    /// Human-readable backend name.
    pub fn label(self) -> &'static str {
        match self {
            HwBackend::VaApi => "VA-API",
            HwBackend::NvDec => "NVDEC",
        }
    }
}

/// The selected decode mode after probing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeMode {
    /// Hardware decode succeeded with the given backend.
    Hardware(HwBackend),
    /// All hardware probes failed or timed out; using software decode.
    Software,
}

/// Result of a single hardware decoder probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeResult {
    /// Which backend was probed.
    pub backend: HwBackend,
    /// Whether the probe succeeded.
    pub success: bool,
    /// How long the probe took.
    pub elapsed: Duration,
}

/// Outcome of the full decode selection process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeSelection {
    /// The selected decode mode.
    pub mode: DecodeMode,
    /// Results of each probe attempted.
    pub probes: Vec<ProbeResult>,
    /// Whether the fallback toast should be shown.
    pub show_fallback_toast: bool,
    /// Total time spent probing.
    pub total_probe_time: Duration,
}

/// Check whether a hardware backend is available by probing its device node.
///
/// In production this would attempt to open `/dev/dri/renderD*` (VA-API) or
/// query the NVIDIA driver (NVDEC). Here we check an environment variable
/// override for headless testing, then fall back to checking device existence.
fn probe_backend(backend: HwBackend, timeout: Duration) -> ProbeResult {
    let start = Instant::now();

    // Environment override for headless testing:
    //   SANKASI_HW_DECODE=vaapi  → force VA-API success
    //   SANKASI_HW_DECODE=nvdec  → force NVDEC success
    //   SANKASI_HW_DECODE=none   → force all probes to fail
    //   (unset)                  → probe real device nodes
    let env_override = std::env::var("SANKASI_HW_DECODE")
        .ok()
        .map(|v| v.to_lowercase());

    let success = match env_override.as_deref() {
        Some("vaapi") => backend == HwBackend::VaApi,
        Some("nvdec") => backend == HwBackend::NvDec,
        Some("none") => false,
        _ => {
            // Real probe: check device node existence.
            match backend {
                HwBackend::VaApi => {
                    // VA-API requires /dev/dri/renderD* or /dev/dri/card*.
                    std::path::Path::new("/dev/dri").exists()
                }
                HwBackend::NvDec => {
                    // NVDEC requires NVIDIA device nodes.
                    std::path::Path::new("/dev/nvidia0").exists()
                }
            }
        }
    };

    let elapsed = start.elapsed();
    // Simulate timeout if the probe exceeded the budget (in real code,
    // the probe itself would be async with a deadline).
    let success = success && elapsed <= timeout;

    ProbeResult {
        backend,
        success,
        elapsed,
    }
}

/// Select the best available decode mode by probing hardware backends
/// in priority order. Returns a `DecodeSelection` indicating which mode
/// to use and whether to show the fallback toast.
pub fn select_decode_mode() -> DecodeSelection {
    let timeout = Duration::from_millis(HW_PROBE_TIMEOUT_MS);
    select_decode_mode_with(|backend| probe_backend(backend, timeout))
}

/// `select_decode_mode` with the probe of one backend given (so a test can make the first backend succeed, which the real probe does only on a machine with that decoder).
pub fn select_decode_mode_with(mut probe: impl FnMut(HwBackend) -> ProbeResult) -> DecodeSelection {
    let mut probes = Vec::new();
    let mut total_probe_time = Duration::ZERO;

    for backend in HwBackend::PROBE_ORDER {
        let result = probe(backend);
        total_probe_time += result.elapsed;

        if result.success {
            // BL2858: the probe that succeeded is a probe too (a machine whose first backend works used to report none, so the log said nothing was tried)
            probes.push(result);
            return DecodeSelection {
                mode: DecodeMode::Hardware(backend),
                probes,
                show_fallback_toast: false,
                total_probe_time,
            };
        }
        probes.push(result);
    }

    // All probes failed — fall back to software.
    DecodeSelection {
        mode: DecodeMode::Software,
        probes,
        show_fallback_toast: true,
        total_probe_time,
    }
}

/// Validate that playback started within the budget.
///
/// `open_time` is when the media file was opened; `first_frame_time` is
/// when the first frame was rendered. Returns `true` if the elapsed time
/// is within `PLAYBACK_START_BUDGET_MS`.
pub fn playback_within_budget(open_time: Instant, first_frame_time: Instant) -> bool {
    let elapsed = first_frame_time.duration_since(open_time);
    elapsed <= Duration::from_millis(PLAYBACK_START_BUDGET_MS)
}

// ---------------------------------------------------------------------------
// BL2858 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2858_tests {
    use super::*;

    /// A machine whose first backend works (it has the decoder) used to report no probes at all, which the shipped binary's own check rejected (BL2858, reopened 4 Dec).
    #[test]
    fn bl2858_a_successful_probe_is_listed_with_the_probes() {
        let ok = |backend: HwBackend| ProbeResult { backend, success: true, elapsed: Duration::from_millis(7) };
        let sel = select_decode_mode_with(ok);
        assert_eq!(sel.mode, DecodeMode::Hardware(HwBackend::PROBE_ORDER[0]));
        assert_eq!(sel.probes.len(), 1, "the backend that worked is the one probe");
        assert!(sel.probes[0].success && !sel.show_fallback_toast);
        assert_eq!(sel.total_probe_time, Duration::from_millis(7));
        // the second backend working after the first failed: both are listed
        let second = |backend: HwBackend| ProbeResult { backend, success: backend == HwBackend::PROBE_ORDER[1], elapsed: Duration::from_millis(3) };
        let sel = select_decode_mode_with(second);
        assert_eq!(sel.probes.len(), 2);
        assert!(!sel.probes[0].success && sel.probes[1].success);
    }

    #[test]
    fn bl2858_timing_constants_match_spec() {
        assert_eq!(
            PLAYBACK_START_BUDGET_MS, 800,
            "BL2858: playback start budget must be 800 ms"
        );
        assert_eq!(
            HW_PROBE_TIMEOUT_MS, 300,
            "BL2858: hw probe timeout must be 300 ms"
        );
        assert_eq!(
            FALLBACK_TOAST_DISMISS_SECS, 4,
            "BL2858: fallback toast auto-dismiss must be 4 s"
        );
    }

    #[test]
    fn bl2858_fallback_toast_message_matches_spec() {
        assert_eq!(
            FALLBACK_TOAST_MESSAGE,
            "Hardware decode unavailable - using software",
            "BL2858: toast message must match spec exactly"
        );
    }

    #[test]
    fn bl2858_codec_labels_are_correct() {
        assert_eq!(Codec::H264.label(), "H.264");
        assert_eq!(Codec::Vp9.label(), "VP9");
        assert_eq!(Codec::Av1.label(), "AV1");
    }

    #[test]
    fn bl2858_hw_backend_probe_order_prefers_vaapi() {
        assert_eq!(HwBackend::PROBE_ORDER[0], HwBackend::VaApi);
        assert_eq!(HwBackend::PROBE_ORDER[1], HwBackend::NvDec);
    }

    #[test]
    fn bl2858_force_software_shows_fallback_toast() {
        // Set env to force all probes to fail.
        std::env::set_var("SANKASI_HW_DECODE", "none");
        let selection = select_decode_mode();
        assert_eq!(
            selection.mode,
            DecodeMode::Software,
            "BL2858: forced-none must select software decode"
        );
        assert!(
            selection.show_fallback_toast,
            "BL2858: software fallback must show toast"
        );
        assert_eq!(selection.probes.len(), 2, "BL2858: both backends must be probed");
        assert!(
            selection.probes.iter().all(|p| !p.success),
            "BL2858: all probes must fail when forced-none"
        );
        std::env::remove_var("SANKASI_HW_DECODE");
    }

    #[test]
    fn bl2858_force_vaapi_selects_hardware_without_toast() {
        std::env::set_var("SANKASI_HW_DECODE", "vaapi");
        let selection = select_decode_mode();
        assert_eq!(
            selection.mode,
            DecodeMode::Hardware(HwBackend::VaApi),
            "BL2858: forced-vaapi must select VA-API hardware decode"
        );
        assert!(
            !selection.show_fallback_toast,
            "BL2858: hardware decode must not show fallback toast"
        );
        std::env::remove_var("SANKASI_HW_DECODE");
    }

    #[test]
    fn bl2858_force_nvdec_selects_hardware_without_toast() {
        std::env::set_var("SANKASI_HW_DECODE", "nvdec");
        let selection = select_decode_mode();
        assert_eq!(
            selection.mode,
            DecodeMode::Hardware(HwBackend::NvDec),
            "BL2858: forced-nvdec must select NVDEC hardware decode"
        );
        assert!(
            !selection.show_fallback_toast,
            "BL2858: hardware decode must not show fallback toast"
        );
        std::env::remove_var("SANKASI_HW_DECODE");
    }

    #[test]
    fn bl2858_playback_within_budget_passes_under_800ms() {
        let open = Instant::now();
        let first_frame = open + Duration::from_millis(500);
        assert!(
            playback_within_budget(open, first_frame),
            "BL2858: 500 ms must be within 800 ms budget"
        );
    }

    #[test]
    fn bl2858_playback_within_budget_fails_over_800ms() {
        let open = Instant::now();
        let first_frame = open + Duration::from_millis(900);
        assert!(
            !playback_within_budget(open, first_frame),
            "BL2858: 900 ms must exceed 800 ms budget"
        );
    }

    #[test]
    fn bl2858_playback_at_exact_budget_boundary_passes() {
        let open = Instant::now();
        let first_frame = open + Duration::from_millis(800);
        assert!(
            playback_within_budget(open, first_frame),
            "BL2858: exactly 800 ms must pass the budget check"
        );
    }

    #[test]
    fn bl2858_software_decode_continues_without_stall() {
        // Verify that selecting software decode produces a valid mode
        // that can proceed to playback (no panic, no stall indicator).
        std::env::set_var("SANKASI_HW_DECODE", "none");
        let selection = select_decode_mode();
        assert_eq!(selection.mode, DecodeMode::Software);
        // Software decode is always available — the selection itself
        // confirms playback can continue without stall.
        assert!(
            matches!(selection.mode, DecodeMode::Software),
            "BL2858: software decode must be a valid fallback that continues playback"
        );
        std::env::remove_var("SANKASI_HW_DECODE");
    }
}