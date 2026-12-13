//! Design rule (unified title bar): the `sankasi_titlebar_v1` protocol (protocols/sankasi-titlebar-v1.xml), server side. An app that
//! draws its header row into the window's title row says so with `set_unified(inset)`: its surface then includes the 28 px row, the
//! compositor draws no title bar above it and paints the three round buttons over the row's corner (ssd.rs `unified`, shell/ssd_paint.rs
//! `draw_unified_controls`). The compositor answers with `buttons` (the side the buttons stand on, the width to keep clear, the row's
//! height) when the object is made and whenever the side setting changes.
#![allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]

pub mod proto {
    use wayland_server;
    use wayland_server::protocol::*;
    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-titlebar-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-titlebar-v1.xml");
}

use crate::state::CompositorState;
use crate::wayland_socket::WaylandServerState as S;
use proto::sankasi_titlebar_manager_v1::{self as manager, SankasiTitlebarManagerV1};
use proto::sankasi_titlebar_v1::{self as tb, SankasiTitlebarV1};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

/// The titlebar objects bound (each with its surface), what was said since the main loop last looked, and the side last announced.
#[derive(Default)]
pub struct State {
    pub objects: Vec<(SankasiTitlebarV1, WlSurface)>,
    /// (surface, the inset of `set_unified`, or None for `set_conventional`)
    pub commits: Vec<(WlSurface, Option<u32>)>,
    pub announced_left: Option<bool>,
    /// BL3768: `set_row_height` requests since the main loop last looked.
    pub rows: Vec<(WlSurface, u32)>,
    /// BL1641: style, transparent, title-visibility and material requests since the main loop last looked.
    pub changes: Vec<(WlSurface, Change)>,
}

/// One request of the title bar's style (BL1641).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Style(crate::ssd::TitlebarStyle),
    Transparent(bool),
    TitleVisible(bool),
    Material(crate::ssd::TitlebarMaterial),
}

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<S, SankasiTitlebarManagerV1, _>(2, ());
}

/// What the `buttons` event says now.
fn buttons_event() -> (tb::Side, u32, u32) {
    let side = if crate::ssd::buttons_left() { tb::Side::Left } else { tb::Side::Right };
    (side, crate::ssd::UNIFIED_INSET, crate::ssd::TITLEBAR_HEIGHT)
}

impl GlobalDispatch<SankasiTitlebarManagerV1, ()> for S {
    fn bind(
        _state: &mut S,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<SankasiTitlebarManagerV1>,
        _: &(),
        data_init: &mut DataInit<'_, S>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<SankasiTitlebarManagerV1, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        _m: &SankasiTitlebarManagerV1,
        request: manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, S>,
    ) {
        if let manager::Request::GetTitlebar { id, surface } = request {
            let t = data_init.init(id, ());
            let (side, inset, row) = buttons_event();
            t.buttons(side, inset, row);
            state.titlebar_mgmt.objects.push((t, surface));
        }
    }
}

impl Dispatch<SankasiTitlebarV1, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        t: &SankasiTitlebarV1,
        request: tb::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        let Some((_, s)) = state.titlebar_mgmt.objects.iter().find(|(x, _)| x == t) else { return };
        let s = s.clone();
        match request {
            tb::Request::SetUnified { inset } => {
                // the compositor keeps the buttons clear whatever the client asked
                let inset = inset.clamp(crate::ssd::UNIFIED_INSET, 4096);
                state.titlebar_mgmt.commits.push((s, Some(inset)));
                state.wayland_dirty = true;
            }
            tb::Request::SetConventional => {
                state.titlebar_mgmt.commits.push((s, None));
                state.wayland_dirty = true;
            }
            tb::Request::SetRowHeight { height } => {
                state.titlebar_mgmt.rows.push((s, height));
                state.wayland_dirty = true;
            }
            tb::Request::SetStyle { style } => {
                use crate::ssd::TitlebarStyle as T;
                let style = match style.into_result() {
                    Ok(tb::Style::Unified) => T::Unified,
                    Ok(tb::Style::Compact) => T::Compact,
                    _ => T::Expanded,
                };
                state.titlebar_mgmt.changes.push((s, Change::Style(style)));
                state.wayland_dirty = true;
            }
            tb::Request::SetTransparent { transparent } => {
                state.titlebar_mgmt.changes.push((s, Change::Transparent(transparent != 0)));
                state.wayland_dirty = true;
            }
            tb::Request::SetTitleVisible { visible } => {
                state.titlebar_mgmt.changes.push((s, Change::TitleVisible(visible != 0)));
                state.wayland_dirty = true;
            }
            tb::Request::SetMaterial { material } => {
                let m = match material.into_result() {
                    Ok(tb::Material::WindowBackground) => crate::ssd::TitlebarMaterial::WindowBackground,
                    _ => crate::ssd::TitlebarMaterial::Chrome,
                };
                state.titlebar_mgmt.changes.push((s, Change::Material(m)));
                state.wayland_dirty = true;
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut S,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        t: &SankasiTitlebarV1,
        _data: &(),
    ) {
        // the window keeps its mode: a client that goes away takes the window with it
        state.titlebar_mgmt.objects.retain(|(x, _)| x != t);
    }
}

/// BL9055: the app ids that have asked for the unified title row (this session, and earlier ones: `$XDG_STATE_HOME/sankasi/unified-title-apps`,
/// one id a line). The compositor's first configure is sent before the app can ask, so it used to assume a compositor title bar: a maximized
/// unified app (the Store) was configured 28 px short (960x476), drew its first frames at that size, and was configured again to the full
/// work area (960x504) when it asked, a resize and a redraw it did not need. An app that asked before gets its unified size first.
static UNIFIED_APPS: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);

fn unified_apps_file() -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return None;
    }
    let base = sankasi_env::var("XDG_STATE_HOME").ok().filter(|v| !v.is_empty()).map(std::path::PathBuf::from)
        .or_else(|| sankasi_env::var("HOME").ok().map(|h| std::path::PathBuf::from(h).join(".local/state")))?;
    Some(base.join("sankasi/unified-title-apps"))
}

fn with_unified_apps<R>(f: impl FnOnce(&mut std::collections::HashSet<String>) -> R) -> R {
    let mut g = UNIFIED_APPS.lock().unwrap_or_else(|e| e.into_inner());
    let set = g.get_or_insert_with(|| {
        unified_apps_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
            .unwrap_or_default()
    });
    f(set)
}

/// BL9055: whether app `app_id` asked for the unified title row before (so its first configure leaves out the compositor's title bar).
pub fn prefers_unified(app_id: &str) -> bool {
    !app_id.is_empty() && with_unified_apps(|s| s.contains(app_id))
}

/// BL9055: remember that `app_id` asks for the unified title row (kept on disk for the next session).
pub fn remember_unified(app_id: &str) {
    if app_id.is_empty() {
        return;
    }
    let added = with_unified_apps(|s| s.insert(app_id.to_string()).then(|| {
        let mut v: Vec<&String> = s.iter().collect();
        v.sort();
        v.iter().map(|a| format!("{a}\n")).collect::<String>()
    }));
    if let (Some(text), Some(path)) = (added, unified_apps_file()) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, text);
    }
}

/// Put window `w` in the unified mode (`Some(inset)`) or back to the compositor's title bar (`None`). The compositor draws no title bar
/// above a unified window: the row is the client's, so the surface grows by the row (it was below the compositor's bar), the frame stays
/// where it was, and the client is configured to the new size; and back again.
pub fn set_mode(state: &mut CompositorState, w: crate::state::WindowId, inset: Option<u32>) {
    // BL3768: the surface grows by the 28 px bar it replaces, whatever row height the client asked for: the frame stays where it was and
    // a taller row takes its extra pixels out of the client's content
    let tb = crate::ssd::TITLEBAR_HEIGHT;
    let Some(ws) = state.windows.get_mut(&w) else { return };
    let was_unified = ws.unified_title.is_some();
    if ws.unified_title == inset {
        return;
    }
    ws.unified_title = inset;
    if inset.is_some() {
        let app = ws.app_id.clone();
        remember_unified(&app);
    }
    let ws = state.windows.get_mut(&w).unwrap();
    if inset.is_some() && !was_unified {
        if ws.chrome {
            ws.chrome = false;
            if ws.maximized {
                // a window that opens maximized fills the work area, the row included: growing the size it had before
                // (its remembered restore size) would configure a maximized client to that small size and keep it there
                let g = crate::windows::maximized_rect(state, false);
                let ws = state.windows.get_mut(&w).unwrap();
                // BL9055: a window configured to that size already (its app asked for the row before, `prefers_unified`) is not
                // configured again: the same size would only make the client redraw
                let already = (ws.geometry.width, ws.geometry.height) == (g.width, g.height);
                ws.geometry = g;
                if !already {
                    state.pending_configure.push((w, g.width, g.height, false));
                }
            } else {
                ws.geometry.y -= tb as i32;
                ws.geometry.height += tb;
                state.pending_configure.push((w, ws.geometry.width, ws.geometry.height, false));
            }
        }
    } else if inset.is_none() && was_unified {
        ws.chrome = true;
        ws.geometry.y += tb as i32;
        ws.geometry.height = ws.geometry.height.saturating_sub(tb).max(1);
        state.pending_configure.push((w, ws.geometry.width, ws.geometry.height, false));
        ws.unified_row = None;
    }
    state.wayland_dirty = true;
}

/// BL3768: give window `w` a unified title row of `height` px (28 to 64). A window already unified keeps its surface size (the surface
/// includes the row); only the row and the buttons in it change.
pub fn set_row_height(state: &mut CompositorState, w: crate::state::WindowId, height: u32) {
    if let Some(ws) = state.windows.get_mut(&w) {
        ws.unified_row = Some(height.clamp(crate::ssd::TITLEBAR_HEIGHT, crate::ssd::UNIFIED_ROW_MAX));
        state.wayland_dirty = true;
    }
}

/// BL1641: apply one style request to window `w`: the spec is updated and resolved (a transparent bar is always chrome; a
/// windowBackground request with it is coerced and logged), and a bar with content under it (unified, or transparent) puts the
/// title row inside the surface exactly as `set_unified` does.
pub fn apply_change(state: &mut CompositorState, w: crate::state::WindowId, change: Change) {
    let Some(ws) = state.windows.get(&w) else { return };
    let before = ws.titlebar;
    let mut spec = before;
    match change {
        Change::Style(s) => spec.style = s,
        Change::Transparent(t) => spec.transparent = t,
        Change::TitleVisible(v) => spec.title_visible = v,
        Change::Material(m) => spec.requested_material = m,
    }
    let (spec, coerced) = spec.resolved();
    if coerced {
        let msg = format!("window {}: a transparent title bar needs the chrome material; windowBackground was coerced to chrome", w.0);
        tracing::warn!("{msg}");
        state.titlebar_log.push(msg);
    }
    if let Some(ws) = state.windows.get_mut(&w) {
        ws.titlebar = spec;
    }
    match (before.content_under_bar(), spec.content_under_bar()) {
        (false, true) => set_mode(state, w, Some(crate::ssd::UNIFIED_INSET)),
        (true, false) => set_mode(state, w, None),
        _ => {}
    }
    state.wayland_dirty = true;
}

impl State {
    /// Applies what the apps said to their windows, and announces a changed button side. Called from the main loop with the window ids' surfaces.
    pub fn apply(
        &mut self,
        state: &mut CompositorState,
        surfaces: &std::collections::HashMap<crate::state::WindowId, WlSurface>,
    ) {
        self.objects.retain(|(t, _)| t.is_alive());
        let id_of = |s: &WlSurface| surfaces.iter().find(|(_, x)| *x == s).map(|(w, _)| *w);
        // BL3768: row heights first, so a `set_unified` in the same batch grows the surface by the right row
        for (s, h) in std::mem::take(&mut self.rows) {
            match id_of(&s) {
                Some(w) if state.windows.contains_key(&w) => {
                    set_row_height(state, w, h);
                    let (side, inset, _) = buttons_event();
                    let row = state.windows.get(&w).map_or(h, crate::ssd::unified_row_height);
                    for (t, ts) in &self.objects {
                        if *ts == s {
                            t.buttons(side, inset, row);
                        }
                    }
                }
                _ => self.rows.push((s, h)),
            }
        }
        self.rows.retain(|(s, _)| s.is_alive());
        let commits = std::mem::take(&mut self.commits);
        for (s, inset) in commits {
            match id_of(&s) {
                Some(w) if state.windows.contains_key(&w) => {
                    set_mode(state, w, inset);
                }
                _ => self.commits.push((s, inset)), // the window is not there yet
            }
        }
        self.commits.retain(|(s, _)| s.is_alive());
        // BL1641: style requests, in the order they came
        for (s, change) in std::mem::take(&mut self.changes) {
            match id_of(&s) {
                Some(w) if state.windows.contains_key(&w) => apply_change(state, w, change),
                _ => self.changes.push((s, change)),
            }
        }
        self.changes.retain(|(s, _)| s.is_alive());
        // the side changed (Settings > Desktop > Window buttons): every title row hears of it
        let left = crate::ssd::buttons_left();
        if self.announced_left.is_some_and(|l| l != left) {
            let (side, inset, row) = buttons_event();
            for (t, _) in &self.objects {
                t.buttons(side, inset, row);
            }
            state.wayland_dirty = true;
        }
        self.announced_left = Some(left);
    }
}

#[cfg(test)]
mod tests {
    /// The toolkit's copy of the protocol is the compositor's.
    #[test]
    #[serial_test::serial]
    fn the_toolkit_has_the_same_protocol_file() {
        let a = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-titlebar-v1.xml")).unwrap();
        let b = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/sankasi-toolkit/protocols/sankasi-titlebar-v1.xml")).unwrap();
        assert_eq!(a, b);
    }
}

/// BL1641: title bar styles, through the apply path the Wayland requests feed and the real composition.
#[cfg(test)]
mod bl1641_tests {
    use super::*;
    use crate::ssd::{TitlebarMaterial as Mat, TitlebarStyle as Style};
    use crate::state::{ClientBufferPixels, Rect, WindowId};

    const CONTENT: [u8; 4] = [10, 200, 30, 255];

    fn state() -> CompositorState {
        let mut st = CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (640, 480),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st.display_modes.reduced_motion = true;
        st
    }

    /// A window with a solid client buffer that fills its geometry (what a client sends after the configure).
    fn window(st: &mut CompositorState, id: u64) -> WindowId {
        let id = WindowId(id);
        crate::windows::add_window(st, id, "t".into(), Rect { x: 100, y: 100, width: 300, height: 200 }, "org.example.tb".into());
        let ws = st.windows.get_mut(&id).unwrap();
        ws.geometry = Rect { x: 100, y: 100, width: 300, height: 200 };
        ws.chrome = true;
        ws.ssd_radius = 0;
        ws.maximized = false;
        id
    }

    /// The client answers a configure: a buffer the size of the geometry.
    fn fill_client(st: &mut CompositorState, id: WindowId) {
        let g = st.windows[&id].geometry;
        st.windows.get_mut(&id).unwrap().client_pixels = Some(ClientBufferPixels {
            width: g.width,
            height: g.height,
            scale: 1,
            pixels: CONTENT.repeat((g.width * g.height) as usize),
        });
        st.motion.active.clear();
        crate::windows::set_focus(st, Some(id));
    }

    fn px(frame: &[u8], x: i32, y: i32) -> [u8; 4] {
        let i = ((y as u32 * 640 + x as u32) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    }

    /// (style, transparent) -> (the bar's box, the three buttons relative to the bar, the probe pixel inside the bar,
    /// the centre pixel of every button)
    #[allow(clippy::type_complexity)]
    fn run(style: Style, transparent: bool) -> (Rect, Vec<(i32, i32)>, [u8; 4], Vec<[u8; 4]>) {
        let mut st = state();
        let id = window(&mut st, 1);
        apply_change(&mut st, id, Change::Style(style));
        apply_change(&mut st, id, Change::Transparent(transparent));
        fill_client(&mut st, id);
        let frame = crate::shell::capture_without_remote_bar(&st).unwrap();
        let ws = &st.windows[&id];
        let bar = crate::ssd::titlebar_rect(ws);
        let btns = crate::ssd::button_rects(ws);
        let rel: Vec<(i32, i32)> = btns.iter().map(|b| (b.x - bar.x, b.y - bar.y)).collect();
        let centres = btns
            .iter()
            .map(|b| px(&frame, b.x + b.width as i32 / 2, b.y + b.height as i32 / 2))
            .collect();
        // a point in the bar's middle, clear of the buttons on either side
        let probe = px(&frame, bar.x + bar.width as i32 / 2, bar.y + bar.height as i32 / 2);
        (bar, rel, probe, centres)
    }

    #[test]
    #[serial_test::serial]
    fn bl1641_every_style_keeps_the_traffic_lights_and_lets_content_through_only_when_flagged() {
        let (e_bar, e_rel, e_probe, e_centres) = run(Style::Expanded, false);
        let (c_bar, c_rel, c_probe, c_centres) = run(Style::Compact, false);
        let (u_bar, u_rel, u_probe, u_centres) = run(Style::Unified, false);
        let (et_bar, et_rel, et_probe, et_centres) = run(Style::Expanded, true);
        let (ct_bar, ct_rel, ct_probe, ct_centres) = run(Style::Compact, true);

        // the traffic lights stand in the same place in every style, and are painted the same
        for (rel, centres) in [(&c_rel, &c_centres), (&u_rel, &u_centres), (&et_rel, &et_centres), (&ct_rel, &ct_centres)] {
            assert_eq!(rel, &e_rel, "traffic-light positions are identical");
            assert_eq!(centres, &e_centres, "traffic-light pixels are identical");
        }
        assert!(e_centres.iter().all(|c| *c != CONTENT), "the buttons are the compositor's, not the client's");

        // the bar is 28 px in the compact style (and, until the design spec, in the others)
        assert_eq!(c_bar.height, 28);
        assert_eq!(crate::ssd::bar_height(Style::Compact), 28);
        for b in [e_bar, u_bar, et_bar, ct_bar] {
            assert_eq!(b.height, crate::ssd::TITLEBAR_HEIGHT);
        }

        // content reads through the bar only when the flag is set (or the client draws the row, unified)
        assert_ne!(e_probe, CONTENT, "an expanded bar is opaque");
        assert_ne!(c_probe, CONTENT, "a compact bar is opaque");
        assert_eq!(u_probe, CONTENT, "a unified row is the client's");
        assert_eq!(et_probe, CONTENT, "a transparent expanded bar shows the content");
        assert_eq!(ct_probe, CONTENT, "a transparent compact bar shows the content");
    }

    #[test]
    #[serial_test::serial]
    fn bl1641_transparent_with_window_background_is_coerced_to_chrome_with_a_logged_warning() {
        let mut st = state();
        let id = window(&mut st, 1);
        apply_change(&mut st, id, Change::Material(Mat::WindowBackground));
        assert_eq!(st.windows[&id].titlebar.material, Mat::WindowBackground, "an opaque bar may be windowBackground");
        assert!(st.titlebar_log.is_empty());

        apply_change(&mut st, id, Change::Transparent(true));
        let spec = st.windows[&id].titlebar;
        assert_eq!(spec.material, Mat::Chrome, "transparent resolves to the chrome material");
        assert_eq!(spec.requested_material, Mat::WindowBackground, "what was asked is kept");
        assert_eq!(st.titlebar_log.len(), 1);
        assert!(st.titlebar_log[0].contains("windowBackground was coerced to chrome"), "{:?}", st.titlebar_log);

        // asking again while transparent is coerced and logged again; chrome asked is no warning
        apply_change(&mut st, id, Change::Material(Mat::Chrome));
        assert_eq!(st.titlebar_log.len(), 1);
        assert_eq!(st.windows[&id].titlebar.material, Mat::Chrome);
    }

    #[test]
    #[serial_test::serial]
    fn bl1641_title_visibility_flag_hides_the_tab_titles_and_changes_the_bar() {
        let mut st = state();
        let id = window(&mut st, 1);
        st.windows.get_mut(&id).unwrap().tabs = vec![(1, "First tab title".to_string(), true), (2, "Second tab title".to_string(), false)];
        st.windows.get_mut(&id).unwrap().geometry.width = 560;
        fill_client(&mut st, id);
        let strip = crate::ssd::tab_strip(&st.windows[&id]);
        assert!(!strip.is_empty(), "the bar has room for its tabs: {:?}", crate::ssd::titlebar_rect(&st.windows[&id]));
        let shown = crate::shell::capture_without_remote_bar(&st).unwrap();
        apply_change(&mut st, id, Change::TitleVisible(false));
        assert!(!st.windows[&id].titlebar.title_visible);
        let hidden = crate::shell::capture_without_remote_bar(&st).unwrap();
        assert_ne!(shown, hidden, "the bar is painted without the title");
        let bar = crate::ssd::titlebar_rect(&st.windows[&id]);
        let btn = crate::ssd::button_rects(&st.windows[&id])[0];
        assert_eq!(
            px(&shown, btn.x + 6, btn.y + 6),
            px(&hidden, btn.x + 6, btn.y + 6),
            "the traffic lights stay where they are"
        );
        assert!(bar.height == 28);
    }
}

/// BL3768: a unified window may ask for a taller title row; the round buttons centre in it, the default stays 28, the frame does not move.
#[cfg(test)]
mod bl3768_tests {
    use crate::ssd::{button_rects, unified_row, unified_row_height, TITLEBAR_HEIGHT};
    use crate::state::{CompositorState, OutputConfig, Rect};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn unified_window(st: &mut CompositorState, id: u64, row: Option<u32>) -> crate::state::WindowId {
        let w = crate::state::WindowId(id);
        crate::windows::add_window(st, w, "t".into(), Rect { x: 100, y: 100, width: 600, height: 400 }, "org.example.row".into());
        st.windows.get_mut(&w).unwrap().geometry = Rect { x: 100, y: 100, width: 600, height: 400 };
        crate::titlebar_mgmt::set_mode(st, w, Some(72));
        if let Some(h) = row {
            crate::titlebar_mgmt::set_row_height(st, w, h);
        }
        w
    }

    #[test]
    #[serial_test::serial]
    fn a_window_that_asks_for_a_36_px_row_has_its_buttons_centred_in_it_and_another_keeps_28() {
        crate::ssd::set_buttons_left(true);
        let mut st = state();
        let tall = unified_window(&mut st, 1, Some(36));
        let plain = unified_window(&mut st, 2, None);
        for (id, row) in [(tall, 36u32), (plain, 28)] {
            let ws = &st.windows[&id];
            assert_eq!(unified_row_height(ws), row);
            assert_eq!(unified_row(ws).height, row);
            let bs = button_rects(ws);
            let hit = bs[0].height;
            for b in bs {
                assert_eq!(b.y - ws.geometry.y, ((row - hit) / 2) as i32, "row {row}: the button is centred in the row");
            }
        }
        // the centre of the Terminal's row is y 18, the default window's 14
        let (a, b) = (&st.windows[&tall], &st.windows[&plain]);
        assert_eq!(button_rects(a)[0].y - a.geometry.y + button_rects(a)[0].height as i32 / 2, 18);
        assert_eq!(button_rects(b)[0].y - b.geometry.y + button_rects(b)[0].height as i32 / 2, 14);
    }

    #[test]
    #[serial_test::serial]
    fn the_row_height_is_clamped_and_the_frame_does_not_move() {
        let mut st = state();
        let w = crate::state::WindowId(1);
        crate::windows::add_window(&mut st, w, "t".into(), Rect { x: 100, y: 200, width: 600, height: 400 }, "org.example.row".into());
        let frame = crate::windows::motion::frame_of(&st.windows[&w]);
        crate::titlebar_mgmt::set_row_height(&mut st, w, 500);
        crate::titlebar_mgmt::set_mode(&mut st, w, Some(72));
        assert_eq!(unified_row_height(&st.windows[&w]), crate::ssd::UNIFIED_ROW_MAX);
        assert_eq!(crate::windows::motion::frame_of(&st.windows[&w]), frame, "the frame stays where it was");
        crate::titlebar_mgmt::set_row_height(&mut st, w, 3);
        assert_eq!(unified_row_height(&st.windows[&w]), TITLEBAR_HEIGHT, "never below 28");
        crate::titlebar_mgmt::set_mode(&mut st, w, None);
        assert!(st.windows[&w].unified_row.is_none(), "leaving unified forgets the row");
    }
}

#[cfg(test)]
mod bl9055_tests {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig { name: "HEADLESS-1".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() })
    }

    /// BL9055: an app that asked for the unified title row is remembered, so its next window's first configure already leaves out the
    /// compositor's title bar; a maximized window configured to the unified size is not configured again when it asks.
    #[test]
    #[serial_test::serial]
    fn bl9055_an_app_that_asked_for_the_unified_row_is_not_configured_twice() {
        let app = "org.example.bl9055";
        assert!(!super::prefers_unified(app), "not before it asked");
        assert!(!super::prefers_unified(""), "never for an empty id");
        let mut st = state();
        // first time: a maximized window at the size with a compositor title bar asks for the row and is configured to the work area
        let g_chrome = crate::windows::maximized_rect(&st, true);
        let g_unified = crate::windows::maximized_rect(&st, false);
        assert_ne!((g_chrome.width, g_chrome.height), (g_unified.width, g_unified.height));
        let w = WindowId(9055_1);
        crate::windows::add_window(&mut st, w, "t".into(), Rect { x: 0, y: 0, width: 10, height: 10 }, app.into());
        { let ws = st.windows.get_mut(&w).unwrap(); ws.maximized = true; ws.chrome = true; ws.geometry = g_chrome; }
        st.pending_configure.clear();
        super::set_mode(&mut st, w, Some(72));
        assert_eq!(st.pending_configure.iter().filter(|c| c.0 == w).count(), 1, "the first time it is configured to the unified size");
        assert!(super::prefers_unified(app), "and remembered");
        // next time: its first configure was the unified size already (new_toplevel / maximize_request read prefers_unified)
        let w2 = WindowId(9055_2);
        crate::windows::add_window(&mut st, w2, "t".into(), Rect { x: 0, y: 0, width: 10, height: 10 }, app.into());
        { let ws = st.windows.get_mut(&w2).unwrap(); ws.maximized = true; ws.chrome = true; ws.geometry = g_unified; }
        st.pending_configure.clear();
        super::set_mode(&mut st, w2, Some(72));
        assert_eq!(st.pending_configure.iter().filter(|c| c.0 == w2).count(), 0, "no second configure for the same size");
        assert!(!st.windows[&w2].chrome && st.windows[&w2].geometry == g_unified);
    }
}
