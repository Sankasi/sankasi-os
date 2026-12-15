//! BL9615 (astra58/sound-input-selection-truth): the Sound pane's input
//! selection must be TRUE — the 16 px check marker, the Input Volume control
//! and the recorded source always identify the same device: the one the audio
//! service has ACKNOWLEDGED as the default, never a device the person clicked
//! but the service has not confirmed. A pending selection shows an 11 px
//! "Selecting…" line under the row; a failed or unconfirmed one shows its
//! reason in the same line, and the marker stays where it was.
//!
//! These tests drive the shipped paths: hits::perform / perform_slider (the
//! pane's click entries), sound_feedback::poll (the shipped state refresh),
//! and Panel::Sound.draw (the shipped renderer), against a FakePipeWire that
//! can defer or refuse the default change like a real session manager.

use crate::panels::hits::{self, Act};
use crate::sound_feedback::{
    acknowledged_input, begin_frame, capture_target, input_pending_id, input_select_error, poll,
    snapshot,
};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

/// A fake PipeWire with the two stock microphones ("50" built-in, default,
/// and "51" USB webcam) plus a silent recorder so the runtime's capture
/// really starts and its target can be asserted.
struct Fixture {
    dir: tempfile::TempDir,
    fake: crate::sound::FakePipeWire,
}
impl Fixture {
    fn new() -> Self {
        crate::sound_feedback::reset();
        let dir = tempfile::tempdir().unwrap();
        let fake = crate::sound::FakePipeWire::new();
        crate::sound::install_fake(fake.clone());
        let script = dir.path().join("capture.py");
        std::fs::write(
            &script,
            "#!/usr/bin/python3\nimport sys,time\nwhile True:\n    sys.stdout.buffer.write(b'\\x00'*3200)\n    sys.stdout.buffer.flush()\n    time.sleep(0.02)\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        crate::tenv::set_var("SANKASI_TEST_SERVICE_PAREC", script.to_str().unwrap());
        Self { dir, fake }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        crate::sound_feedback::shutdown();
        crate::sound::remove_fake();
        crate::tenv::remove_var("SANKASI_TEST_SERVICE_PAREC");
    }
}

/// The marker state: which input row carries is_default (the 16 px check).
fn marked_input() -> Option<String> {
    snapshot().inputs.iter().find(|d| d.is_default).map(|d| d.id.clone())
}

/// The row's volume slider drag through the shipped perform_slider entry.
fn drag_input_volume(pct: i32) -> Result<String, String> {
    hits::perform_slider(&Act::InputVolume { track_x: 0, track_w: 100 }, pct)
}

/// BL9615 headline: select two microphones in succession; after each, the
/// marker, the volume control and the recorded source all identify the same
/// device.
#[test]
fn bl9615_two_microphones_in_succession_keep_marker_volume_and_capture_on_one_device() {
    let f = Fixture::new();
    let t0 = Instant::now();
    poll(true, t0);
    assert_eq!(acknowledged_input().as_deref(), Some("50"));
    assert_eq!(marked_input().as_deref(), Some("50"), "the built-in mic starts marked");
    assert_eq!(capture_target().as_deref(), Some("50"), "the capture records the marked device");

    // select the USB webcam microphone through the shipped row click
    hits::perform(&Act::SoundDevice("51".into())).expect("select mic 51");
    poll(true, t0 + Duration::from_millis(250));
    assert_eq!(snapshot().default_input.as_deref(), Some("51"), "the backend acknowledged 51");
    assert_eq!(marked_input().as_deref(), Some("51"), "the marker moved to 51");
    assert!(!snapshot().inputs.iter().find(|d| d.id == "50").unwrap().is_default, "50 is no longer marked");
    assert_eq!(capture_target().as_deref(), Some("51"), "the recorded source followed the selection");
    drag_input_volume(80).expect("input volume drag");
    assert_eq!(f.fake.input_volume_target().as_deref(), Some("51"), "the volume write landed on the marked device");
    assert_eq!(snapshot().input_level, 80);

    // and back to the built-in microphone: all three follow together
    hits::perform(&Act::SoundDevice("50".into())).expect("select mic 50");
    poll(true, t0 + Duration::from_millis(500));
    assert_eq!(marked_input().as_deref(), Some("50"));
    assert_eq!(capture_target().as_deref(), Some("50"));
    drag_input_volume(40).expect("input volume drag");
    assert_eq!(f.fake.input_volume_target().as_deref(), Some("50"), "the volume write landed on the marked device again");
    assert_eq!(snapshot().input_level, 40);
}

/// BL9615: while the audio service has not confirmed the clicked device, the
/// marker, the volume control and the capture stay on the acknowledged one;
/// the clicked row is pending, not selected. Once confirmed, all three move.
#[test]
fn bl9615_pending_selection_keeps_marker_volume_and_capture_on_the_acknowledged_device() {
    let f = Fixture::new();
    f.fake.defer_default(true);
    let t0 = Instant::now();
    poll(true, t0);
    assert_eq!(marked_input().as_deref(), Some("50"));

    hits::perform(&Act::SoundDevice("51".into())).expect("request mic 51");
    assert_eq!(input_pending_id().as_deref(), Some("51"), "the request is pending");
    // no optimistic mark: the snapshot still reports the acknowledged device
    assert_eq!(snapshot().default_input.as_deref(), Some("50"));
    assert_eq!(marked_input().as_deref(), Some("50"), "the marker must not claim an unconfirmed device");
    assert!(snapshot().inputs.iter().find(|d| d.id == "51").unwrap().is_default == false);

    poll(true, t0 + Duration::from_millis(100));
    assert_eq!(input_pending_id().as_deref(), Some("51"), "still pending before confirmation");
    assert_eq!(capture_target().as_deref(), Some("50"), "the capture still records the acknowledged device");
    assert_eq!(acknowledged_input().as_deref(), Some("50"));
    drag_input_volume(60).expect("input volume drag while pending");
    assert_eq!(f.fake.input_volume_target().as_deref(), Some("50"), "the volume write targets the acknowledged device, not the clicked one");

    // the session manager confirms: everything moves to 51 together
    f.fake.acknowledge_default();
    poll(true, t0 + Duration::from_millis(300));
    assert_eq!(input_pending_id(), None, "confirmed: no longer pending");
    assert_eq!(marked_input().as_deref(), Some("51"));
    assert_eq!(capture_target().as_deref(), Some("51"));
    drag_input_volume(70).expect("input volume drag after confirmation");
    assert_eq!(f.fake.input_volume_target().as_deref(), Some("51"));
}

/// BL9615: a request the service never confirms times out into an error line
/// on the clicked row; the marker stays on the acknowledged device. A later
/// successful selection clears the error.
#[test]
fn bl9615_unconfirmed_selection_times_out_to_an_error_line() {
    let f = Fixture::new();
    f.fake.defer_default(true);
    let t0 = Instant::now();
    begin_frame(t0);
    poll(true, t0);
    hits::perform(&Act::SoundDevice("51".into())).expect("request mic 51");
    assert_eq!(input_pending_id().as_deref(), Some("51"));

    begin_frame(t0 + Duration::from_millis(2100));
    poll(true, t0 + Duration::from_millis(2100));
    assert_eq!(input_pending_id(), None, "the pending request expired");
    assert_eq!(
        input_select_error(),
        Some(("51".into(), "the audio service did not confirm the selection".into())),
        "the unconfirmed request becomes an error on that row"
    );
    assert_eq!(marked_input().as_deref(), Some("50"), "the marker never left the acknowledged device");
    assert_eq!(capture_target().as_deref(), Some("50"));

    // a new, confirmed selection clears the error
    f.fake.acknowledge_default();
    hits::perform(&Act::SoundDevice("51".into())).expect("request mic 51 again");
    assert_eq!(input_select_error(), None, "a new request clears the old error");
    poll(true, t0 + Duration::from_millis(2400));
    assert_eq!(marked_input().as_deref(), Some("51"));
    assert_eq!(input_select_error(), None);
}

/// BL9615: a refused request (wpctl/polkit error) reports its reason on the
/// clicked row and leaves the marker, volume and capture untouched.
#[test]
fn bl9615_refused_request_keeps_the_marker_and_reports_the_reason() {
    let f = Fixture::new();
    let t0 = Instant::now();
    poll(true, t0);
    f.fake.fail_next_default("Not authorized");
    let err = hits::perform(&Act::SoundDevice("51".into())).expect_err("the refused request is an error");
    assert_eq!(err, "Not authorized");
    assert_eq!(input_select_error(), Some(("51".into(), "Not authorized".into())));
    assert_eq!(input_pending_id(), None);
    assert_eq!(marked_input().as_deref(), Some("50"), "the marker stays on the acknowledged device");
    assert_eq!(capture_target().as_deref(), Some("50"));
    drag_input_volume(55).expect("input volume drag");
    assert_eq!(f.fake.input_volume_target().as_deref(), Some("50"));
}

/// The shipped renderer, through Panel::Sound.draw, logging its layout items.
fn render() -> Vec<crate::panels::SoundItem> {
    crate::panels::SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    hits::clear();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 1500);
    buf.clear(theme.bg);
    crate::panels::Panel::Sound.draw(&mut buf, &theme, &mut font, 272, 60, 596);
    crate::panels::SOUND_LAYOUT.with(|l| l.borrow().clone())
}

fn select_note(items: &[crate::panels::SoundItem], id: &str) -> Option<String> {
    items.iter().find_map(|i| match i {
        crate::panels::SoundItem::Helper(name, _, text) if name == &format!("select:{id}") => Some(text.clone()),
        _ => None,
    })
}

fn device_note(items: &[crate::panels::SoundItem], id: &str) -> Option<String> {
    items.iter().find_map(|i| match i {
        crate::panels::SoundItem::Device(dev, value) if dev == id => Some(value.clone()),
        _ => None,
    })
}

/// BL9615: the drawn pane shows the check on the acknowledged row, an 11 px
/// "Selecting…" line on the pending row, and the reason line after a timeout —
/// and never a check on an unconfirmed device.
#[test]
fn bl9615_draw_shows_check_on_acknowledged_row_and_pending_error_lines() {
    let f = Fixture::new();
    f.fake.defer_default(true);
    let t0 = Instant::now();
    begin_frame(t0);
    poll(true, t0);
    hits::perform(&Act::SoundDevice("51".into())).expect("request mic 51");

    let items = render();
    assert_eq!(device_note(&items, "50").as_deref(), Some("Selected"), "the acknowledged row keeps the Selected marker (drawn as the 16 px check)");
    assert_eq!(device_note(&items, "51").as_deref(), Some("Available"), "the unconfirmed row is not marked");
    assert_eq!(select_note(&items, "51").as_deref(), Some("Selecting…"), "the pending row shows the selecting line");
    assert_eq!(select_note(&items, "50"), None, "no note on the acknowledged row");

    // timeout: the reason line replaces the selecting line
    begin_frame(t0 + Duration::from_millis(2100));
    poll(true, t0 + Duration::from_millis(2100));
    let items = render();
    assert_eq!(
        select_note(&items, "51").as_deref(),
        Some("the audio service did not confirm the selection"),
        "the error reason shows on the failed row"
    );
    assert_eq!(device_note(&items, "50").as_deref(), Some("Selected"), "the marker still on the acknowledged row");

    // confirmed: the note goes and the check moves
    f.fake.acknowledge_default();
    hits::perform(&Act::SoundDevice("51".into())).expect("request mic 51 again");
    poll(true, t0 + Duration::from_millis(2400));
    let items = render();
    assert_eq!(select_note(&items, "51"), None, "no note once confirmed");
    assert_eq!(device_note(&items, "51").as_deref(), Some("Selected"));
    assert_eq!(device_note(&items, "50").as_deref(), Some("Available"));
}

/// BL9615: the marker is a 16 px check and the pending/error line is 11 px —
/// the sizes the finding asks for, in the shipped draw path.
#[test]
fn bl9615_check_is_16px_and_the_pending_error_line_is_11px() {
    let src = include_str!("panels/mod.rs");
    let start = src.find("fn draw_sound_state(").expect("draw_sound_state");
    let body = &src[start..start + src[start..].find("\n}\n").expect("the end of draw_sound_state")];
    assert!(body.contains("let check_size: u32 = 16;"), "the selected-input marker is a 16 px check");
    assert!(body.contains("emblem-ok-symbolic"), "the check is the standard ok emblem");
    let note = body.find("BL9615: the 11 px pending/error line").expect("the pending/error line block");
    let note_block = &body[note..note + 400];
    assert!(note_block.contains("FontCache::with_weight(11.0, 400)"), "the pending/error line is 11 px");
}
