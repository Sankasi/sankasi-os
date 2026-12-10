use super::*;
use crate::{
    panels::hits::{self, Act},
    state::SettingsState,
};
use sankasi_toolkit::{
    focus::FocusManager,
    icons::IconCache,
    render::{rgb_to_u32, Renderer},
    text::FontCache,
};
use sankasi_ui::theme::Theme;
use std::{os::unix::fs::PermissionsExt, path::PathBuf};
struct Fixture {
    dir: tempfile::TempDir,
    fake: crate::sound::FakePipeWire,
}
impl Fixture {
    fn new(capture: bool) -> Self {
        reset();
        let dir = tempfile::tempdir().unwrap();
        let fake = crate::sound::FakePipeWire::new();
        fake.set_input_volume(50).unwrap();
        crate::sound::install_fake(fake.clone());
        if capture {
            let script = dir.path().join("capture.py");
            let level = dir.path().join("level");
            std::fs::write(&level, "20:0").unwrap();
            let pid = dir.path().join("capture.pid");
            std::fs::write(
                &script,
                format!(
                    r#"#!/usr/bin/python3
import os,sys,time,struct
open({pid:?},'w').write(str(os.getpid()))
last=None
while True:
    text=open({level:?}).read()
    if text!=last:
        value=float(text.split(':')[0])/100
        sys.stdout.buffer.write(struct.pack('<f',value)*800)
        sys.stdout.buffer.flush()
        last=text
    time.sleep(.01)
"#,
                    pid = pid.to_str().unwrap(),
                    level = level.to_str().unwrap()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            crate::tenv::set_var("SANKASI_TEST_SERVICE_PAREC", &script);
        }
        Self { dir, fake }
    }
    fn sample(&self, value: &str) {
        let staged = self.dir.path().join("next-level");
        std::fs::write(&staged, value).unwrap();
        std::fs::rename(staged, self.dir.path().join("level")).unwrap();
    }
    fn player(&self, fail: bool) {
        let path = self
            .dir
            .path()
            .join(if fail { "failed.py" } else { "player.py" });
        let gate = self.dir.path().join("finish");
        let pid = self.dir.path().join("player.pid");
        std::fs::write(
            &path,
            if fail {
                "#!/usr/bin/python3\nraise SystemExit(1)\n".into()
            } else {
                format!(
                    r#"#!/usr/bin/python3
import os,time
open({pid:?},'w').write(str(os.getpid()))
while not os.path.exists({gate:?}): time.sleep(.01)
"#,
                    pid = pid.to_str().unwrap(),
                    gate = gate.to_str().unwrap()
                )
            },
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        crate::tenv::set_var("SANKASI_TEST_SERVICE_PAPLAY", &path);
        crate::tenv::set_var("SANKASI_TEST_SERVICE_SPEAKER_TEST", &path);
    }
    fn wait(&self, mut condition: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            poll(true, Instant::now());
            begin_frame(Instant::now());
            if condition() {
                break;
            }
            assert!(Instant::now() < end, "feedback timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn pid(&self, name: &str) -> PathBuf {
        let id = std::fs::read_to_string(self.dir.path().join(name)).unwrap();
        PathBuf::from(format!("/proc/{}", id.trim()))
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        reset();
        crate::sound::remove_fake();
        for key in ["PAREC", "PAPLAY", "SPEAKER_TEST", "WPCTL"] {
            crate::tenv::remove_var(&format!("SANKASI_TEST_SERVICE_{key}"));
        }
    }
}
fn sound_state() -> SettingsState {
    let mut s = SettingsState::new();
    s.jump_to_panel(SettingsState::panel_from_env(Some("Sound")).unwrap());
    s
}
fn frame(state: &SettingsState, theme: &Theme, now: Instant) -> Renderer {
    let mut buf = Renderer::new(1040, 1300);
    crate::draw_frame_hover(
        &mut buf,
        theme,
        &mut FontCache::new(13.0),
        &mut IconCache::new(),
        state,
        &mut FocusManager::new(),
        None,
        now,
    );
    buf
}
fn save(buf: &Renderer, label: &str) {
    let dir = std::env::temp_dir().join("sankasi-bl1268");
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = buf.size_px();
    let file = std::fs::File::create(dir.join(format!("{label}.png"))).unwrap();
    let bytes: Vec<_> = buf
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = sankasi_toolkit::render::u32_to_rgb(*p);
            [c[0], c[1], c[2], 255]
        })
        .collect();
    let mut png = png::Encoder::new(file, w, h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .unwrap()
        .write_image_data(&bytes)
        .unwrap();
}
#[test]
fn bl1268_pcm_windows_preserve_partial_samples_and_reject_nonfinite_values() {
    let mut bytes = Vec::new();
    for value in [0.2_f32, -0.8, 0.0, f32::NAN, 2.0] {
        for _ in 0..800 {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    let mut decoder = PcmPeak::default();
    let mut levels = Vec::new();
    for chunk in bytes.chunks(7) {
        decoder.feed(chunk, |n| levels.push(n));
    }
    assert_eq!(levels, vec![20, 80, 0, 0, 100]);
}
#[test]
fn bl1268_rendered_levels_follow_standard_timing_and_reduce_motion_settles() {
    for dark in [true, false] {
        let f = Fixture::new(false);
        let state = sound_state();
        let mut theme = if dark { Theme::dark() } else { Theme::light() };
        f.fake.set_volume(0).unwrap();
        poll(true, Instant::now());
        let t0 = Instant::now();
        frame(&state, &theme, t0);
        let track = hits::all()
            .into_iter()
            .find(|h| matches!(h.act, Act::Volume { .. }))
            .unwrap();
        let (x, w) = match track.act {
            Act::Volume { track_x, track_w } => (track_x, track_w),
            _ => unreachable!(),
        };
        f.fake.set_volume(100).unwrap();
        poll(true, t0);
        let accent = rgb_to_u32(theme.accent);
        for (us, pct) in [(0, 0), (25_000, 68), (62_500, 95), (125_000, 100)] {
            let buf = frame(&state, &theme, t0 + Duration::from_micros(us));
            // Count the real filled track pixels on its centre line, allowing
            // only the 18px thumb occlusion and the rounded track end.
            let y = (track.y + 8 + 4) as usize;
            let painted = (x..x + w)
                .filter(|px| buf.pixels()[y * 1040 + *px as usize] == accent)
                .count() as i32;
            let expected = w * pct / 100;
            assert!(
                (painted - expected).abs() <= 24,
                "actual fill at {us}us: {painted}, expected {expected}"
            );
            if us == 125_000 {
                let app = hits::all()
                    .into_iter()
                    .find(|h| matches!(h.act, Act::AppVolume { .. }))
                    .unwrap();
                let ink = (app.y - 28..app.y)
                    .flat_map(|y| (app.x..app.x + 150).map(move |x| (x, y)))
                    .filter(|(x, y)| {
                        let pixel = sankasi_toolkit::render::u32_to_rgb(
                            buf.pixels()[*y as usize * 1040 + *x as usize],
                        );
                        (0..3).all(|i| pixel[i].abs_diff(theme.fg[i]) <= 40)
                    })
                    .count();
                assert!(ink > 20, "application name stays visibly above its slider");
            }
            save(
                &buf,
                &format!("{}-{us:06}", if dark { "dark" } else { "light" }),
            );
        }
        // Retarget from the displayed value rather than jumping to a new start.
        f.fake.set_volume(0).unwrap();
        let t1 = t0 + Duration::from_millis(130);
        poll(true, t1);
        begin_frame(t1);
        assert_eq!(level("master", 0, false), 100);
        begin_frame(t1 + Duration::from_millis(25));
        let mid = level("master", 0, false);
        assert!(mid > 0 && mid < 100);
        assert_eq!(
            level("master", 100, false),
            mid,
            "interruption starts at the visible value"
        );
        theme.reduce_motion = true;
        f.fake.set_volume(20).unwrap();
        poll(true, t1 + Duration::from_millis(26));
        let buf = frame(&state, &theme, t1 + Duration::from_millis(26));
        assert_eq!(level("master", 20, true), 20);
        let painted = (x..x + w)
            .filter(|px| buf.pixels()[(track.y + 12) as usize * 1040 + *px as usize] == accent)
            .count() as i32;
        assert!(
            (painted - w / 5).abs() <= 24,
            "reduced motion paints the final level immediately"
        );
        theme.reduce_motion = false;
        assert_eq!(
            level("master", 20, false),
            20,
            "no rewind after reduced motion"
        );
        save(
            &buf,
            &format!("{}-reduced", if dark { "dark" } else { "light" }),
        );
    }
}
#[test]
fn bl1268_capture_is_amplitude_not_gain_and_stops_with_the_pane() {
    let f = Fixture::new(true);
    f.wait(|| meter().0 == 20);
    let pid = f.pid("capture.pid");
    assert!(pid.exists());
    f.fake.set_input_volume(99).unwrap();
    poll(true, Instant::now());
    begin_frame(Instant::now());
    assert_eq!(snapshot().input_level, 99);
    assert_eq!(meter().0, 20, "gain must not masquerade as amplitude");
    f.sample("80:1");
    f.wait(|| meter().0 == 80);
    let t0 = Instant::now();
    let state = sound_state();
    let theme = Theme::dark();
    let buf = frame(&state, &theme, t0);
    let _input = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::InputVolume { .. }))
        .unwrap();
    // the live meter bar as the pane drew it (BL1690 moved it below the slider's helper line): its middle row
    let (mx, y, mw) = crate::panels::SOUND_LAYOUT.with(|l| l.borrow().iter().rev().find_map(|i| match i {
        crate::panels::SoundItem::MeterBar(x, y, w) => Some((*x, *y + 3, *w)),
        _ => None,
    })).expect("the meter bar was drawn");
    assert!(
        !matches!(hits::at(mx + 4, y), Some(Act::InputVolume { .. })),
        "meter has no editable slider hit target"
    );
    let accent = rgb_to_u32(theme.accent);
    // BL3092: the meter is its own 24 px bar beside the Test Mic button, not the width of the volume slider above it
    let count = (mx..mx + mw)
        .filter(|x| buf.pixels()[y as usize * 1040 + *x as usize] == accent)
        .count();
    assert!(
        (count as i32 - mw * 80 / 100).abs() < 3,
        "actual input peak fill: {count}"
    );
    save(&buf, "input-80");
    let received = RUNTIME.with(|r| {
        r.borrow()
            .capture
            .as_ref()
            .unwrap()
            .peak
            .lock()
            .unwrap()
            .unwrap()
            .1
    });
    assert_eq!(
        RUNTIME.with(|r| r
            .borrow()
            .capture
            .as_ref()
            .unwrap()
            .level(received + Duration::from_millis(149))),
        80
    );
    assert_eq!(
        RUNTIME.with(|r| r
            .borrow()
            .capture
            .as_ref()
            .unwrap()
            .level(received + Duration::from_millis(150))),
        0,
        "stale audio windows decay to silence"
    );
    f.sample("0:2");
    f.wait(|| meter().0 == 0);
    hits::perform(&Act::SoundDevice("51".into())).unwrap();
    assert!(
        !pid.exists(),
        "selecting a microphone stops the previous capture immediately"
    );
    poll(true, Instant::now());
    assert!(
        !pid.exists(),
        "changing the microphone reaps the old capture process"
    );
    f.wait(|| f.dir.path().join("capture.pid").exists() && f.pid("capture.pid") != pid);
    let replacement = f.pid("capture.pid");
    assert!(replacement.exists());
    poll(false, Instant::now());
    assert!(
        !replacement.exists(),
        "leaving Sound must reap its capture process"
    );
    assert_eq!(meter().0, 0);
}
#[test]
fn bl1268_real_player_lifetime_controls_playing_completion_stop_and_failure() {
    let f = Fixture::new(false);
    f.player(false);
    let state = sound_state();
    let mut theme = Theme::dark();
    poll(true, Instant::now());
    hits::perform(&Act::TestSound).unwrap();
    assert!(f.fake.test_sound_played());
    f.wait(|| f.dir.path().join("player.pid").exists());
    let pid = f.pid("player.pid");
    assert_eq!(playback(), Playback::Playing);
    theme.reduce_motion = true;
    let now = Instant::now() + Duration::from_secs(30);
    poll(true, now);
    let buf = frame(&state, &theme, now);
    assert_eq!(
        playback(),
        Playback::Playing,
        "reduced motion and time do not fake completion"
    );
    let (role, name) = crate::a11y_tree::describe(&Act::TestSound);
    assert_eq!(role, sankasi_toolkit::focus::Role::Button);
    assert!(name.contains("Playing"));
    save(&buf, "playing-reduced");
    std::fs::write(f.dir.path().join("finish"), "done").unwrap();
    f.wait(|| playback() == Playback::Finished);
    assert!(!pid.exists(), "completed player is reaped");
    let deadline = RUNTIME.with(|r| r.borrow().clear_status.unwrap());
    poll(true, deadline - Duration::from_millis(1));
    assert_eq!(playback(), Playback::Finished);
    let buf = frame(&state, &theme, deadline - Duration::from_millis(1));
    save(&buf, "finished");
    poll(true, deadline);
    assert_eq!(playback(), Playback::Idle);
    std::fs::remove_file(f.dir.path().join("finish")).unwrap();
    hits::perform(&Act::TestSound).unwrap();
    assert_eq!(playback(), Playback::Playing);
    // BL1969 supersedes the stop-on-second-click: the button is disabled while the tone plays, so a second click is ignored
    hits::perform(&Act::TestSound).unwrap();
    assert_eq!(playback(), Playback::Playing, "a second click while playing is ignored");
    drop(RUNTIME.with(|r| r.borrow_mut().player.take()));
    RUNTIME.with(|r| r.borrow_mut().finish(Playback::Stopped, Instant::now()));
    assert_eq!(playback(), Playback::Stopped);
    f.player(true);
    hits::perform(&Act::TestSound).unwrap();
    f.wait(|| playback() == Playback::Failed);
    assert!(playback_text().starts_with("Could not play test sound"), "{}", playback_text());
    hits::perform(&Act::TestSound).unwrap();
    poll(false, Instant::now());
    assert_eq!(
        playback(),
        Playback::Idle,
        "leaving Sound stops playback too"
    );
}
#[test]
fn bl1268_real_pointer_drag_remains_captured_and_release_stops_writes() {
    let f = Fixture::new(false);
    let mut state = sound_state();
    poll(true, Instant::now());
    frame(&state, &Theme::dark(), Instant::now());
    let h = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::Volume { .. }))
        .unwrap();
    state.pointer_down(h.x + h.w / 4, h.y + 12);
    assert_eq!(f.fake.get_state().volume_percent, 25);
    assert!(state.pointer_move(h.x + h.w / 2, h.y + 120));
    assert_eq!(f.fake.get_state().volume_percent, 50);
    state.pointer_move(h.x + h.w + 400, h.y + 120);
    assert_eq!(f.fake.get_state().volume_percent, 100);
    state.pointer_up();
    state.pointer_move(h.x, h.y + 12);
    assert_eq!(f.fake.get_state().volume_percent, 100);
    state.pointer_down(500, 40);
    state.pointer_move(h.x, h.y + 12);
    assert_eq!(
        f.fake.get_state().volume_percent,
        100,
        "press outside the track does not acquire a drag"
    );
    state.pointer_up();
    state.pointer_down(h.x + h.w / 2, h.y + 12);
    state.jump_to_panel(0);
    state.pointer_move(h.x, h.y + 12);
    assert_eq!(
        f.fake.get_state().volume_percent,
        50,
        "pane changes cancel capture"
    );
    state.jump_to_panel(SettingsState::panel_from_env(Some("Sound")).unwrap());
    state.pointer_down(h.x + h.w / 2, h.y + 12);
    assert!(state.cancel_sound_drag());
    state.pointer_move(h.x, h.y + 12);
    assert_eq!(
        f.fake.get_state().volume_percent,
        50,
        "pointer leave cancels future writes"
    );
    let before = snapshot().app_volumes;
    assert!(hits::perform_slider(
        &Act::AppVolume {
            id: "missing".into(),
            track_x: 0,
            track_w: 100
        },
        100
    )
    .is_err());
    assert_eq!(
        snapshot().app_volumes,
        before,
        "failed writes cannot claim a new level"
    );
}

#[test]
fn bl1268_stale_background_reads_cannot_overwrite_successful_level_changes() {
    let _f = Fixture::new(false);
    poll(true, Instant::now());
    let old = snapshot();
    let (tx, rx) = mpsc::channel();
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        r.reading = Some((r.revision, rx));
    });
    hits::perform_slider(
        &Act::Volume {
            track_x: 0,
            track_w: 100,
        },
        30,
    )
    .unwrap();
    tx.send(old).unwrap();
    poll(true, Instant::now());
    assert_eq!(snapshot().volume_percent, 30);
    let (tx, rx) = mpsc::channel();
    drop(tx);
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        r.reading = Some((r.revision, rx));
    });
    poll(true, Instant::now());
    assert!(RUNTIME.with(|r| r.borrow().reading.is_none()));
}

#[test]
fn bl1268_application_feedback_reads_real_node_volume_instead_of_parser_placeholder() {
    let f = Fixture::new(false);
    crate::sound::remove_fake();
    let value = f.dir.path().join("stream-volume");
    std::fs::write(&value, "Volume: 0.37").unwrap();
    let tool = f.dir.path().join("wpctl.py");
    std::fs::write(
        &tool,
        format!(
            r#"#!/usr/bin/python3
import sys
if sys.argv[1]=='status':
    print('Audio\nSinks:\n*42. Speakers\nSources:\n*50. Microphone\nStreams:\n100. Browser\n101. Sankasi Settings input meter')
elif sys.argv[1]=='get-volume':
    if sys.argv[2]=='100':
        value=open({value:?}).read()
        if value=='gone': raise SystemExit(3)
        print(value)
    else: print('Volume: 0.50')
else: raise SystemExit(1)
"#,
            value = value.to_str().unwrap()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_WPCTL", &tool);
    let state = crate::sound::get_state();
    assert_eq!(state.app_volumes.len(), 1);
    assert_eq!(state.app_volumes[0].volume_percent, 37);
    std::fs::write(&value, "Volume: 0.88 [MUTED]").unwrap();
    let state = crate::sound::get_state();
    assert_eq!(state.app_volumes[0].volume_percent, 88);
    assert!(state.app_volumes[0].muted);
    std::fs::write(&value, "gone").unwrap();
    assert!(
        crate::sound::get_state().app_volumes.is_empty(),
        "vanished nodes do not show a made-up level"
    );
}
