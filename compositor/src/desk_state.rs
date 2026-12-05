//! What the window manager did, for checking keyboard shortcuts on the PC and in end-to-end tests: Alt+Tab, window
//! snapping, Super (tools/sankasi-keys sends the keys through a real uinput keyboard; `sankasi-keys --state` reads
//! this). Like the performance probe (perf.rs) it answers a request file in `$XDG_RUNTIME_DIR/sankasi/`
//! (`SANKASI_PERF_DIR` overrides it): when `desk-state.request` appears the compositor removes it and writes
//! `desk-state.json` atomically:
//!
//! ```json
//! {"seq": 3, "output": {"w": 1920, "h": 1080}, "work_area": {"x":0,"y":44,"w":1920,"h":928}, "titlebar": 36,
//!  "focused": "org.sankasi.notes",
//!  "windows": [{"id": 1000, "app_id": "org.sankasi.notes", "title": "Notes", "x": 0, "y": 44, "w": 960, "h": 1036,
//!               "focused": true, "minimized": false, "maximized": false, "chrome": true, "occluded": false,
//!               "snapped": "left"}],
//!  "material": {"enabled": true, "tier": "full", "frames": 812, "changes": 0, "last_reason": null},
//!  "mru": ["org.sankasi.notes", "org.sankasi.files"],
//!  "overview": null | {"closing": false, "query": "", "picked": 0, "strips": [{x,y,w,h}], "thumbs": [{app_id, title, x, y, w, h, window_w, window_h}]},
//!  "switcher": null | {"order": ["org.sankasi.files", "org.sankasi.notes"], "index": 1},
//!  "surfaces": {"package_toggled": null, "launcher": false,
//!               "desktop_plane": {"held": true, "desktop_surfaces": 1, "background_surfaces": 0}}}
//! ```
//!
//! Tests only (`SANKASI_TEST_OUTPUT` or `SANKASI_TEST_KEYS` set), `desk-keys.request` holds key events, `[[evdev
//! code, 1|0], ...]`, which go through the same input handler as a keyboard's (`sankasi-keys --compositor`). This
//! is never honoured on a real session, flag or not: there the keys come from a real (uinput) keyboard, which needs
//! root, so no app can type into another. Also tests only: `desk-pointer.request` holds `[x, y]`, a pointer move through
//! the same handler (a hover on a title bar control), or `[x, y, 1|0]`: the move, then the left button down or up there
//! (a title bar control held pressed); `desk-frame.request` holds a path, and the frame as it stands now
//! (not as it stood at the last client commit, mid-motion) is written there, the composer's own pixels, by the GPU when
//! the GPU composes (`tools/os_guide_check.py`).
//!
//! Window titles and places are the user's: they are written only while the owner allows it, by creating
//! `/etc/sankasi/test-input` (root only, so no app can turn it on; CG11), or in tests (`SANKASI_TEST_OUTPUT` or
//! `SANKASI_TEST_KEYS` set). Otherwise a request is left alone and nothing is written.
use crate::state::CompositorState;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const REQUEST: &str = "desk-state.request";
/// Tests only: key events to play through the input handler, `[[evdev code, down], ...]`.
const KEYS: &str = "desk-keys.request";
const RESULT: &str = "desk-state.json";
/// Tests only: a pointer move, `[x, y]` logical, and the left button after it, `[x, y, 1|0]`.
const POINTER: &str = "desk-pointer.request";
/// Tests only: write the frame to the path this file holds.
const FRAME: &str = "desk-frame.request";
/// The flag that allows the snapshot on a real session (root creates it).
pub const ALLOW_FLAG: &str = "/etc/sankasi/test-input";

pub struct DeskState {
    dir: Option<PathBuf>,
    allowed: bool,
    /// tests only: key requests are honoured
    keys: bool,
    last_look: Instant,
    seq: u64,
}

impl Default for DeskState {
    fn default() -> Self {
        let test = sankasi_env::var_os("SANKASI_TEST_OUTPUT").is_some()
            || sankasi_env::var_os("SANKASI_TEST_KEYS").is_some();
        DeskState {
            dir: crate::perf::dir(),
            allowed: test,
            keys: test,
            last_look: Instant::now(),
            seq: 0,
        }
    }
}

impl DeskState {
    /// Tests only: the key events of a `desk-keys.request` (removed once read), to play through the input handler.
    pub fn take_keys(&mut self) -> Vec<(u32, bool)> {
        let (true, Some(dir)) = (self.keys, self.dir.as_ref()) else {
            return vec![];
        };
        let req = dir.join(KEYS);
        let Ok(text) = std::fs::read_to_string(&req) else {
            return vec![];
        };
        let _ = std::fs::remove_file(&req);
        let keys: Vec<(u32, bool)> =
            crate::decode::json::<Vec<(u32, u8)>>("desk-state request", &text)
                .map(|v| v.into_iter().map(|(c, d)| (c, d != 0)).collect())
                .unwrap_or_default();
        tracing::info!(?keys, "test: keys from desk-keys.request");
        keys
    }

    /// Tests only: the pointer move of a `desk-pointer.request` (removed once read), and the left button after it
    /// when the request names one (true: down).
    pub fn take_pointer(&mut self) -> Option<(f64, f64, Option<bool>)> {
        let (true, Some(dir)) = (self.keys, self.dir.as_ref()) else {
            return None;
        };
        let req = dir.join(POINTER);
        let text = std::fs::read_to_string(&req).ok()?;
        let _ = std::fs::remove_file(&req);
        let v = crate::decode::json::<Vec<f64>>("desk-state request", &text).ok()?;
        match v.as_slice() {
            [x, y] => Some((*x, *y, None)),
            [x, y, b] => Some((*x, *y, Some(*b != 0.0))),
            _ => None,
        }
    }

    /// Tests only: where a `desk-frame.request` wants the frame (removed once read).
    pub fn take_frame_path(&mut self) -> Option<PathBuf> {
        let (true, Some(dir)) = (self.keys, self.dir.as_ref()) else {
            return None;
        };
        let req = dir.join(FRAME);
        let text = std::fs::read_to_string(&req).ok()?;
        let _ = std::fs::remove_file(&req);
        Some(PathBuf::from(text.trim()))
    }

    /// Called from the main loop; looks for a request at most every 100 ms.
    pub fn poll(
        &mut self,
        state: &CompositorState,
        snapped: &dyn Fn(crate::state::WindowId) -> Option<bool>,
    ) {
        if self.last_look.elapsed() < Duration::from_millis(100) {
            return;
        }
        self.last_look = Instant::now();
        let Some(dir) = self.dir.as_ref() else { return };
        let req = dir.join(REQUEST);
        if !req.exists() {
            return;
        }
        if !(self.allowed || Path::new(ALLOW_FLAG).exists()) {
            return;
        }
        let _ = std::fs::remove_file(&req);
        self.seq += 1;
        let doc = snapshot(state, self.seq, snapped);
        let tmp = dir.join(format!("{RESULT}.tmp"));
        if std::fs::write(&tmp, doc.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(RESULT));
        }
        tracing::info!(seq = self.seq, "desk state written");
    }
}

/// The snapshot. `snapped`: the half a window is snapped to (true = right), from the Wayland side.
pub fn snapshot(
    state: &CompositorState,
    seq: u64,
    snapped: &dyn Fn(crate::state::WindowId) -> Option<bool>,
) -> serde_json::Value {
    use serde_json::json;
    let app = |id: &crate::state::WindowId| {
        state
            .windows
            .get(id)
            .map(|w| w.app_id.clone())
            .unwrap_or_default()
    };
    let mut wins: Vec<_> = state.windows.values().collect();
    wins.sort_by_key(|w| w.id.0);
    // OR3: the windows opaque ones above cover whole: not drawn, their clients not given frame callbacks
    let occluded = crate::occlusion::compute_occluded(state);
    let (ow, oh) = state.output.logical_size();
    // the area windows maximise and snap into: under the top bar's exclusive zone, above the dock's (a window with
    // the compositor's titlebar has its content TITLEBAR_HEIGHT lower)
    let wa = crate::windows::maximized_rect(state, false);
    json!({
        "seq": seq,
        "output": {"w": ow, "h": oh},
        "work_area": {"x": wa.x, "y": wa.y, "w": wa.width, "h": wa.height},
        "titlebar": crate::ssd::TITLEBAR_HEIGHT,
        "focused": state.focused_window.map(|w| app(&w)),
        // the snap layouts (the picker's zones as cells) and Snap Assist (the zone offered and the cards in it), logical px
        "tile_picker": state.tile_picker.and_then(|id| crate::shell::tile_picker::layout(state, id)).map(|pk| json!({
            "hover": state.tile_picker_hover,
            "cells": pk.cells.iter().map(|c| json!({"zone": c.zone.label(), "x": c.cell.x, "y": c.cell.y, "w": c.cell.width, "h": c.cell.height})).collect::<Vec<_>>(),
        })),
        "snap_assist": state.snap_assist.as_ref().map(|a| json!({
            "zone": a.zones.first().map(|z| z.label()),
            "cards": crate::shell::snap_assist::cards(state).iter().map(|(id, r)| json!({"id": id.0, "app_id": state.windows.get(id).map(|w| w.app_id.clone()), "x": r.x, "y": r.y, "w": r.width, "h": r.height})).collect::<Vec<_>>(),
        })),
        // where the pointer is and the hot corner's state (the the test machine corner check reads it)
        "cursor": [state.cursor_position.0, state.cursor_position.1],
        "hot_corner": state.overview_corner.map(|(t, fired)| json!({"fired": fired, "ms": t.elapsed().as_millis() as u64})),
        "windows": wins.iter().map(|w| json!({
            "id": w.id.0, "app_id": w.app_id, "title": w.title,
            "x": w.geometry.x, "y": w.geometry.y, "w": w.geometry.width, "h": w.geometry.height,
            "focused": state.focused_window == Some(w.id), "active": state.focused_window == Some(w.id), "minimized": w.minimized, "maximized": w.maximized,
            "chrome": w.chrome, "occluded": occluded.contains(&w.id),
            // the title bar's buttons (minimise, maximise, close) and the zone the window is tiled in, for the tiling checks
            "buttons": crate::ssd::button_rects(w).iter().map(|r| json!({"x": r.x, "y": r.y, "w": r.width, "h": r.height})).collect::<Vec<_>>(),
            "tile": crate::windows::tiled_zone(state, w.id).map(|z| z.label()),
            "unified": w.unified_title.is_some(),
            "snapped": snapped(w.id).map(|r| if r { "right" } else { "left" }),
        })).collect::<Vec<_>>(),
        "material": {
            "enabled": state.material.enabled, "tier": state.material.tier, "frames": state.material.frames,
            "changes": state.material.changes, "last_reason": state.material.last_reason,
        },
        "mru": state.focus_mru().map(|w| app(&w)).collect::<Vec<_>>(),
        "switcher": state.switcher.as_ref().map(|s| json!({
            "order": s.order.iter().map(app).collect::<Vec<_>>(), "index": s.index,
        })),
        // the window overview (Super+Tab, hot corner, swipe up): what is typed, and where every thumbnail and strip is (logical px)
        "overview": state.overview.as_ref().map(|o| {
            let l = crate::shell::overview::layout_now(state);
            json!({
                "closing": o.closing.is_some(), "query": o.query, "picked": o.picked,
                // fully open: the zoom has run (what a shot should wait for), and how far it has got
                "settled": o.closing.is_none() && crate::shell::overview::pose(state, o).spatial >= 1.0 && crate::shell::overview::pose(state, o).alpha >= 1.0,
                "zoom": crate::shell::overview::pose(state, o).spatial,
                "strips": l.as_ref().map(|l| l.strips.iter().map(|r| json!({"x": r.x, "y": r.y, "w": r.width, "h": r.height})).collect::<Vec<_>>()),
                "thumbs": l.as_ref().map(|l| l.thumbs.iter().map(|t| json!({
                    "app_id": state.windows.get(&t.id).map(|w| w.app_id.clone()), "title": state.windows.get(&t.id).map(|w| w.title.clone()),
                    "x": t.rect.x, "y": t.rect.y, "w": t.rect.width, "h": t.rect.height,
                    "window_w": t.home.width, "window_h": t.home.height,
                })).collect::<Vec<_>>()),
            })
        }),
        "surfaces": {
            // DP9: the launcher package's full-screen layer surface (Overlay layer), when it is up
            "launcher": state.shell_surfaces.values().any(|s| s.kind == crate::state::ShellKind::Launcher && s.visible),
            // DP8/CG7: Ask Sankasi is a package; this is the package surface Super last asked for, by its compositor-panels name
            "package_toggled": state.last_package_toggle.map(|s| s.name()),
            // DG12: whether a client holds the desktop plane, and how many desktop and background surfaces are up: with the plane held
            // there is one desktop surface, from the holder (any other client's is closed before it is shown)
            "desktop_plane": {
                "held": crate::shell_clients::DESKTOP_HELD.load(std::sync::atomic::Ordering::SeqCst),
                "desktop_surfaces": state.shell_surfaces.values().filter(|s| s.kind == crate::state::ShellKind::DesktopSurface).count(),
                "background_surfaces": state.shell_surfaces.values().filter(|s| s.kind == crate::state::ShellKind::Wallpaper).count(),
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{OutputConfig, Rect, WindowId};

    fn desk() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        for (id, app) in [(1u64, "com.example.a"), (2, "com.example.b")] {
            crate::windows::add_window(
                &mut s,
                WindowId(id),
                app.into(),
                Rect {
                    x: 100,
                    y: 100,
                    width: 640,
                    height: 480,
                },
                app.into(),
            );
            crate::windows::set_focus(&mut s, Some(WindowId(id)));
        }
        s
    }

    #[test]
    fn the_snapshot_says_what_the_window_manager_did() {
        let mut s = desk();
        crate::windows::switcher_step(&mut s, false, false);
        let d = snapshot(&s, 7, &|w| (w == WindowId(2)).then_some(true));
        assert_eq!(d["seq"], 7);
        assert_eq!(d["focused"], "com.example.b");
        assert_eq!(d["mru"][0], "com.example.b");
        assert_eq!(d["windows"].as_array().unwrap().len(), 2);
        assert_eq!(d["windows"][1]["snapped"], "right");
        assert_eq!(d["windows"][0]["snapped"], serde_json::Value::Null);
        assert_eq!(d["windows"][0]["w"], 640);
        assert_eq!(d["switcher"]["index"], 1);
        assert_eq!(d["switcher"]["order"][1], "com.example.a");
        let wa = crate::windows::maximized_rect(&s, false);
        assert_eq!(d["work_area"]["y"], wa.y);
        assert_eq!(d["titlebar"], crate::ssd::TITLEBAR_HEIGHT);
    }

    /// DG12: the snapshot says whether the desktop plane is held and how many desktop surfaces are up.
    #[test]
    fn the_snapshot_counts_the_desktop_planes_surfaces() {
        let mut s = desk();
        let d = snapshot(&s, 1, &|_| None);
        assert!(d["surfaces"]["desktop_plane"]["held"].is_boolean());
        assert_eq!(d["surfaces"]["desktop_plane"]["desktop_surfaces"], 0);
        assert_eq!(d["surfaces"]["desktop_plane"]["background_surfaces"], 0);
        let full = crate::state::Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        crate::layer_shell::register_layer_surface(
            &mut s,
            crate::state::ShellSurfaceId(1),
            crate::state::ShellKind::DesktopSurface,
            full,
            1,
            0,
            None,
            String::new(),
        );
        crate::layer_shell::register_layer_surface(
            &mut s,
            crate::state::ShellSurfaceId(2),
            crate::state::ShellKind::Wallpaper,
            full,
            0,
            0,
            None,
            String::new(),
        );
        let d = snapshot(&s, 2, &|_| None);
        assert_eq!(d["surfaces"]["desktop_plane"]["desktop_surfaces"], 1);
        assert_eq!(d["surfaces"]["desktop_plane"]["background_surfaces"], 1);
    }

    /// OR3: a window an opaque one above covers whole is `occluded: true`, so a script on the desktop can see it.
    #[test]
    fn a_window_covered_whole_is_reported_occluded() {
        let mut s = desk();
        for id in [WindowId(1), WindowId(2)] {
            s.windows.get_mut(&id).unwrap().chrome = true;
        }
        // the second window covers the first exactly
        let g = s.windows[&WindowId(2)].geometry;
        s.windows.get_mut(&WindowId(1)).unwrap().geometry = g;
        let d = snapshot(&s, 1, &|_| None);
        let occ = |d: &serde_json::Value| -> Vec<bool> {
            d["windows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| w["occluded"].as_bool().unwrap())
                .collect()
        };
        assert_eq!(occ(&d), vec![true, false], "the one below is covered whole");
        crate::windows::minimize(&mut s, WindowId(2));
        assert_eq!(
            occ(&snapshot(&s, 2, &|_| None)),
            vec![false, false],
            "a minimised window covers nothing"
        );
    }

    /// OR5: the snapshot carries the material tier, how many frames fed the budget and each change recorded.
    #[test]
    fn the_snapshot_carries_the_material_tier_and_its_record() {
        let mut s = desk();
        let d = snapshot(&s, 1, &|_| None);
        assert_eq!(d["material"]["tier"], "full");
        assert_eq!(d["material"]["frames"], 0);
        assert_eq!(d["material"]["changes"], 0);
        assert!(d["material"]["last_reason"].is_null());
        s.material.enabled = true;
        s.material.frames = 90;
        s.material.tier = "reduced";
        s.material.changes = 1;
        s.material.last_reason = Some("missed_frame");
        let d = snapshot(&s, 2, &|_| None);
        assert_eq!(d["material"]["enabled"], true);
        assert_eq!(d["material"]["tier"], "reduced");
        assert_eq!(d["material"]["frames"], 90);
        assert_eq!(d["material"]["last_reason"], "missed_frame");
    }

    fn at(dir: &Path, allowed: bool, keys: bool) -> DeskState {
        DeskState {
            dir: Some(dir.to_path_buf()),
            allowed,
            keys,
            last_look: Instant::now() - Duration::from_secs(1),
            seq: 0,
        }
    }

    #[test]
    fn a_request_is_answered_only_when_allowed() {
        let dir = std::env::temp_dir().join(format!("sankasi-desk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = desk();
        std::fs::write(dir.join(REQUEST), "").unwrap();
        // a real session without /etc/sankasi/test-input: left alone, nothing written (this host has no such flag)
        if !Path::new(ALLOW_FLAG).exists() {
            at(&dir, false, false).poll(&s, &|_| None);
            assert!(dir.join(REQUEST).exists() && !dir.join(RESULT).exists());
        }
        at(&dir, true, false).poll(&s, &|_| None);
        assert!(!dir.join(REQUEST).exists());
        let d: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(RESULT)).unwrap()).unwrap();
        assert_eq!(d["seq"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_are_taken_in_tests_only() {
        let dir = std::env::temp_dir().join(format!("sankasi-desk-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(KEYS), "[[56,1],[15,1],[15,0]]").unwrap();
        // allowed for the snapshot (the owner's flag) but not a test session: no keys, the file stays
        assert!(at(&dir, true, false).take_keys().is_empty());
        assert!(dir.join(KEYS).exists());
        assert_eq!(
            at(&dir, true, true).take_keys(),
            vec![(56, true), (15, true), (15, false)]
        );
        assert!(!dir.join(KEYS).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BL612: the centre title (what the top bar reads: the focused window's app and title) and the surface presented are one
    /// state. Over 100 focus switches among three overlapping windows, after each one the report names exactly the window that
    /// took the focus (its own app id and title), that window is the topmost in the stacking order, and the composed frame shows
    /// that window's content at the spot all three share: never a title for one app over another app's surface.
    #[test]
    fn bl612_the_centre_title_and_the_presented_surface_agree_over_100_focus_switches() {
        use crate::state::ClientBufferPixels;
        let mut s = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let at = Rect { x: 400, y: 300, width: 640, height: 400 };
        let colours: [[u8; 3]; 3] = [[200, 20, 20], [20, 200, 20], [20, 20, 200]];
        let ids = [WindowId(6121), WindowId(6122), WindowId(6123)];
        for (i, id) in ids.iter().enumerate() {
            crate::windows::add_window(&mut s, *id, format!("Title {i}"), at, format!("com.test.app{i}"));
            let ws = s.windows.get_mut(id).unwrap();
            ws.geometry = at;
            ws.maximized = false;
            ws.client_pixels = Some(ClientBufferPixels {
                width: at.width,
                height: at.height,
                scale: 1,
                pixels: [colours[i][0], colours[i][1], colours[i][2], 255].repeat((at.width * at.height) as usize),
            });
            s.motion.active.remove(id);
        }
        let mut mismatches = Vec::new();
        for n in 0..100usize {
            // a different window each time, never the one that has the focus already
            let i = (n * 2 + n / 3 + 1) % 3;
            let want = ids[i];
            if s.focused_window == Some(want) {
                continue;
            }
            crate::windows::activate(&mut s, want);
            s.motion.active.clear();
            let report = snapshot(&s, n as u64, &|_| None);
            let windows = report["windows"].as_array().unwrap();
            let focused: Vec<_> = windows.iter().filter(|w| w["focused"] == true).collect();
            let top = crate::windows::stacking_order(&s).last().copied();
            let frame = crate::shell::capture_screenshot(&s).unwrap();
            let o = (((at.y + 200) as u32 * 1920 + (at.x + 320) as u32) * 4) as usize;
            let shown = [frame[o], frame[o + 1], frame[o + 2]];
            let ok = focused.len() == 1
                && focused[0]["id"] == want.0
                && focused[0]["title"] == format!("Title {i}")
                && focused[0]["app_id"] == format!("com.test.app{i}")
                && report["focused"] == format!("com.test.app{i}")
                && top == Some(want)
                && shown == colours[i];
            if !ok {
                mismatches.push(format!("switch {n} to {i}: focused {focused:?} top {top:?} shown {shown:?}"));
            }
        }
        assert!(mismatches.is_empty(), "title and surface disagree: {mismatches:#?}");
    }
}
