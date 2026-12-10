//! Compatibility entry points for the shared display preview transaction.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
#[cfg(test)]
use crate::desktop_config as dc;
#[cfg(test)]
use crate::panels::hits;
#[cfg(test)]
use crate::panels::hits::Act;
#[cfg(test)]
use sankasi_toolkit::{render::Renderer, text::FontCache, Theme};
use std::time::Instant;
#[cfg(test)]
use std::{cell::RefCell, time::Duration};
#[cfg(test)]
struct Pending { started: Instant }
#[cfg(test)]
thread_local! { static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) }; }
fn begin(edit: crate::display_layout::Edit) -> Result<(), String> {
    #[cfg(test)]
    let was_pending = pending();
    crate::display_layout::begin(edit)?;
    #[cfg(test)]
    PENDING.with(|p| { if !was_pending { *p.borrow_mut() = Some(Pending { started: Instant::now() }); } });
    Ok(())
}
pub fn position(name: &str, x: i32, y: i32) -> Result<(), String> { begin(crate::display_layout::Edit::Position(name.into(), x, y)) }
/// BL2627: every staged position at once: the compositor gets one layout, and one Keep or Revert covers it.
pub fn layout(all: Vec<(String, i32, i32)>) -> Result<(), String> { begin(crate::display_layout::Edit::Layout(all)) }
pub fn primary(name: &str) -> Result<(), String> { begin(crate::display_layout::Edit::Primary(name.into())) }
pub fn mirror(name: &str, on: bool) -> Result<(), String> { begin(crate::display_layout::Edit::Mirror(name.into(), on)) }
pub fn output(name: &str, edit: crate::display_layout::ModeEdit) -> Result<(), String> {
    begin(crate::display_layout::Edit::Output(name.into(), edit))
}
pub fn seconds_remaining() -> u64 { crate::display_layout::remaining() }
pub fn pending() -> bool { crate::display_layout::pending() }
pub fn keep() -> Result<(), String> { crate::display_layout::keep() }
pub fn revert() -> Result<(), String> { crate::display_layout::revert() }
pub fn tick() -> bool {
    #[cfg(test)]
    if PENDING.with(|p| p.borrow().as_ref().is_some_and(|p| p.started.elapsed() >= Duration::from_secs(15))) {
        PENDING.with(|p| p.borrow_mut().take()); let _ = revert(); return true;
    }
    crate::display_layout::tick(Instant::now())
}
#[cfg(test)]
fn read() -> Result<serde_json::Value, String> {
    serde_json::from_str(&std::fs::read_to_string(dc::config_path()).unwrap_or_else(|_| "{}".into())).map_err(|e| e.to_string())
}
#[cfg(test)]
fn write(value: &serde_json::Value) -> Result<(), String> {
    let path = dc::config_path(); std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(path, value.to_string()).map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::Panel;
    use crate::state::SettingsState;
    use sankasi_toolkit::{focus::FocusManager, icons::IconCache, render::u32_to_rgb};

    fn monitors() -> tempfile::TempDir {
        crate::display_layout::install_test_positions(vec![("DP-1".into(), 0, 0), ("HDMI-A-1".into(), 1920, 0)]);
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_RUNTIME_DIR", dir.path());
        std::fs::create_dir_all(dir.path().join("sankasi")).unwrap();
        std::fs::write(dir.path().join("sankasi/outputs.json"), serde_json::json!({"outputs": [
            {"name":"DP-1", "primary":true, "physical_w":1920, "physical_h":1080, "refresh_hz":60, "scale":1.0, "position_x":0, "position_y":0},
            {"name":"HDMI-A-1", "primary":false, "physical_w":1920, "physical_h":1080, "refresh_hz":60, "scale":1.0, "position_x":1920, "position_y":0}
        ]}).to_string()).unwrap();
        dir
    }
    fn frame(state: &SettingsState, fm: &mut FocusManager) -> Renderer {
        let mut frame = Renderer::new(1040, 1000);
        crate::draw_frame(
            &mut frame,
            &Theme::dark(),
            &mut FontCache::new(13.0),
            &mut IconCache::new(),
            state,
            fm,
        );
        if let Ok(path) = std::env::var("SANKASI_DISPLAY_PREVIEW") {
            let rgb: Vec<u8> = frame.pixels().iter().flat_map(|&p| u32_to_rgb(p)).collect();
            image::save_buffer(path, &rgb, 1040, 1000, image::ColorType::Rgb8).unwrap();
        }
        frame
    }

    #[test]
    fn bl501_preview_commit_preserves_preferences_saved_while_apply_is_in_flight() {
        let _monitors = monitors();
        write(&serde_json::json!({"theme_mode":"dark", "primary_output":"DP-1"})).unwrap();
        crate::display_layout::install_test_apply_hook(|| {
            // Another settings writer saves after the preview captured `before`
            // and before the output operation's acknowledgement is committed.
            let mut concurrent = read()?;
            concurrent["theme_mode"] = "light".into();
            concurrent["pointer_speed"] = serde_json::json!(0.7);
            concurrent["future_preference"] = serde_json::json!({"keep":true});
            write(&concurrent)?;
            Ok(())
        });
        primary("HDMI-A-1").unwrap();
        assert_eq!(read().unwrap()["primary_output"], "HDMI-A-1");
        assert_eq!(read().unwrap()["theme_mode"], "light", "applying a display preview must not overwrite another writer's theme");
        assert_eq!(read().unwrap()["pointer_speed"], 0.7);
        assert_eq!(read().unwrap()["future_preference"]["keep"], true);
        let mut state = SettingsState::new();
        state.jump_to_panel(0);
        let mut focus = FocusManager::new();
        let rendered = frame(&state, &mut focus);
        assert_eq!(focus.accessible_nodes().len(), 2);
        let keep = hits::all().into_iter().find(|hit| hit.act == Act::DisplayKeep).unwrap();
        assert_ne!(u32_to_rgb(rendered.pixels()[((keep.y + 18) as u32 * rendered.size().0 + (keep.x + 6) as u32) as usize]), Theme::dark().panel);
        revert().unwrap();
        assert_eq!(read().unwrap()["primary_output"], "DP-1");
        assert_eq!(read().unwrap()["theme_mode"], "light");
        assert_eq!(read().unwrap()["pointer_speed"], 0.7);
        assert_eq!(read().unwrap()["future_preference"]["keep"], true);
    }

    #[test]
    fn bl501_real_confirmation_renders_and_keyboard_revert_restores_file() {
        let _monitors = monitors();
        write(&serde_json::json!({"theme_mode":"dark"})).unwrap();
        let mut state = SettingsState::new();
        state.jump_to_panel(
            crate::state::PANELS
                .iter()
                .position(|p| matches!(p, Panel::Display))
                .unwrap(),
        );
        position("HDMI-A-1", 0, 1080).unwrap();
        assert_eq!(seconds_remaining(), 15);
        let mut fm = FocusManager::new();
        let image = frame(&state, &mut fm);
        assert_eq!(
            fm.accessible_nodes().len(),
            2,
            "confirmation traps keyboard focus"
        );
        assert_eq!(
            crate::a11y_tree::tree(&state, &fm).nodes.len(),
            2,
            "assistive technology sees only modal actions"
        );
        let keep_hit = hits::all()
            .into_iter()
            .find(|h| h.act == Act::DisplayKeep)
            .unwrap();
        let pixel = image.pixels()[((keep_hit.y + keep_hit.h - 5) as u32 * image.size().0
            + (keep_hit.x + keep_hit.w / 2) as u32) as usize];
        assert_eq!(
            u32_to_rgb(pixel),
            Theme::dark().accent,
            "the real Keep action is painted as primary"
        );
        // A modal blocks unrelated sidebar clicks and leaves only its own hits.
        state.pointer_down(20, 90);
        state.pointer_up();
        assert!(pending());
        fm.focus_key("DisplayRevert");
        crate::focusnav::activate(&mut state, &fm, fm.focused_id().unwrap());
        assert!(!pending());
        assert!(
            read().unwrap().get("output_positions").is_none(),
            "revert restores absent keys rather than persisting preview positions"
        );
    }

    #[test]
    fn bl501_timeout_preserves_unrelated_edits_and_keep_persists_primary_and_mirror() {
        let _monitors = monitors();
        write(&serde_json::json!({"theme_mode":"dark"})).unwrap();
        position("HDMI-A-1", 0, 1080).unwrap();
        let mut current = read().unwrap();
        current["theme_mode"] = "light".into();
        write(&current).unwrap();
        PENDING.with(|p| {
            p.borrow_mut().as_mut().unwrap().started = Instant::now() - Duration::from_secs(16)
        });
        assert!(tick());
        assert!(!pending());
        assert!(read().unwrap().get("output_positions").is_none());
        assert_eq!(read().unwrap()["theme_mode"], "light");
        mirror("HDMI-A-1", true).unwrap();
        assert!(pending());
        assert_eq!(dc::mirrored_outputs(), ["HDMI-A-1"]);
        assert!(
            dc::output_positions().is_empty(),
            "mirroring preserves the extended layout rather than overlapping output coordinates"
        );
        keep().unwrap();
        assert!(!pending());
        assert!(read().unwrap()["display_confirmed_at"].as_u64().unwrap() > 0);
        mirror("HDMI-A-1", false).unwrap();
        assert!(
            dc::output_positions().is_empty(),
            "unmirror leaves the original extended layout untouched"
        );
        assert_eq!(
            crate::panels::monitor_infos()
                .into_iter()
                .find(|m| m.mon.name == "HDMI-A-1")
                .unwrap()
                .mon
                .x,
            1920
        );
        keep().unwrap();
        primary("HDMI-A-1").unwrap();
        let mut state = SettingsState::new();
        state.jump_to_panel(
            crate::state::PANELS
                .iter()
                .position(|p| matches!(p, Panel::Display))
                .unwrap(),
        );
        let mut fm = FocusManager::new();
        let _image = frame(&state, &mut fm);
        let hit = hits::all()
            .into_iter()
            .find(|h| h.act == Act::DisplayKeep)
            .unwrap();
        state.pointer_down(hit.x + hit.w / 2, hit.y + hit.h / 2);
        state.pointer_up();
        assert!(!pending());
        assert_eq!(
            read().unwrap()["primary_output"],
            "HDMI-A-1",
            "real Keep button persists the primary choice"
        );
    }
}
