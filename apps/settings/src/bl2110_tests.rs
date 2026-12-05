// BL2110: the "Use on login screen" switch in the Accessibility pane reads its state from the system file, enabling asks the
// helper once with the current values, a denial leaves it off with the reason beside it, and later changes re-sync only while on.
use crate::panels::hits::{self, perform, Act};
use sankasi_settings::a11y_system::*;
use std::cell::RefCell;
use std::rc::Rc;

fn render() -> Vec<Act> {
    let a11y = pane_index(|p| matches!(p, Panel::Accessibility));
    let _ = render_pane(1040, 1400, a11y);
    hits::all().into_iter().map(|h| h.act).collect()
}

#[test]
fn bl2110_the_switch_reflects_the_system_file_enabling_asks_once_a_denial_reverts_it_and_resync_follows_only_while_on() {
    let calls = Rc::new(RefCell::new(Vec::<Vec<String>>::new()));
    let allow = Rc::new(std::cell::Cell::new(true));
    let (c, a) = (calls.clone(), allow.clone());
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("accessibility.json");
    let f2 = file.clone();
    set_test_current(Some(file.clone()));
    set_test_runner(Some(Rc::new(move |args: &[String]| {
        c.borrow_mut().push(args.to_vec());
        if !a.get() {
            return Err("The administrator did not approve the change".into());
        }
        apply_file(&f2, parse_args(&args[2..])?)
    })));
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path());
    assert!(render().contains(&Act::UseOnLoginScreen), "the Accessibility pane has the switch");
    assert!(!enabled(), "it reflects the system file: no file, off");

    // a change while off asks nothing
    perform(&Act::LargeText).unwrap();
    assert!(calls.borrow().is_empty());

    // enabling asks once with the current values
    perform(&Act::UseOnLoginScreen).unwrap();
    assert_eq!(calls.borrow().len(), 1);
    let want = ["pkexec".to_string(), HELPER.into(), "on".into(), "reduce_motion=false".into(), "reduce_transparency=false".into(), "large_text=true".into(), "high_contrast=false".into(), "on_screen_keyboard=false".into()];
    assert_eq!(calls.borrow()[0], want);
    assert!(enabled() && system_values().unwrap().large_text, "read back from the file");

    // a later change re-syncs
    perform(&Act::HighContrast).unwrap();
    assert_eq!(calls.borrow().len(), 2);
    assert!(system_values().unwrap().high_contrast);

    // turning it off asks to remove the file
    perform(&Act::UseOnLoginScreen).unwrap();
    assert_eq!(calls.borrow().last().unwrap()[2], "off");
    assert!(!enabled());
    let n = calls.borrow().len();
    perform(&Act::ReduceMotion).unwrap();
    assert_eq!(calls.borrow().len(), n, "off again: changes are not synced");

    // a denial leaves it off and says why beside the switch
    allow.set(false);
    let msg = perform(&Act::UseOnLoginScreen).unwrap();
    assert!(!enabled(), "the switch reverts");
    assert!(msg.contains("did not approve"), "{msg}");
    assert!(reason().unwrap().contains("did not approve"));
    set_test_runner(None);
    set_test_current(None);
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}
