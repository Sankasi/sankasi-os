//! BL3540: the Logs Viewer retention row in Privacy & Security, through a real click.
use crate::logs_retention as lr;
use crate::pane_clicks::{click, open};
use crate::panels::hits::Act;

#[test]
fn the_row_defaults_to_7_days_and_cycles_30_90_1_7_through_real_clicks() {
    let mut s = open("Privacy & Security");
    assert_eq!(lr::load(), 7, "the default is 7 days");
    for (want, label) in [(30, "30 days"), (90, "90 days"), (1, "1 day"), (7, "7 days")] {
        assert!(click(&mut s, &Act::LogsRetentionCycle), "the pane registers the row");
        assert_eq!(lr::load(), want);
        assert_eq!(lr::label(want), label);
    }
    let file = std::path::Path::new(&crate::tenv::var("HOME").unwrap()).join(".config/sankasi/logs-viewer.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(v["retention_days"], 7, "the file the Logs Viewer reads");
}

#[test]
fn only_the_four_choices_are_kept() {
    assert_eq!(lr::STEPS, [1, 7, 30, 90]);
    assert!(lr::set(45).is_err());
    assert_eq!(lr::next(90), 1);
    assert_eq!(lr::next(45), 90);
}

#[test]
fn the_pane_draws_the_section_and_its_row() {
    let state = open("Privacy & Security");
    let theme = sankasi_ui::theme::Theme::dark();
    let mut buf = sankasi_toolkit::render::Renderer::new(1040, 2400);
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    state.draw_active_panel(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 700);
    let texts: Vec<String> = crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(texts.iter().any(|t| t == "LOG RETENTION") && texts.iter().any(|t| t == "Keep each app's logs for"), "{texts:?}");
}
