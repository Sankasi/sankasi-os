//! DP1: the compositor's reading of the theme service's file does not break when the file is not what it expects. A
//! newer service that adds fields still reads; an empty, cut-off, wrong-schema or bad-colour file is an error and never a
//! panic; and the watcher survives such a write: it sends nothing for it, then the next good theme still arrives live.
use sankasi_compositor::theme::{parse_theme_cache, subscribe_theme_events_at};
use sankasi_theme_service as svc;
use std::path::PathBuf;
use std::time::Duration;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sankasi-theme-dp1r-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn good_json() -> serde_json::Value {
    serde_json::to_value(svc::Theme::default()).unwrap()
}

#[test]
fn a_file_from_a_newer_service_with_more_fields_still_reads() {
    let d = dir("newer");
    let mut v = good_json();
    v["a_new_top_level_key"] = serde_json::json!({"x": 1});
    v["colours"]["a_new_role"] = serde_json::json!("#123456");
    v["motion"]["a_new_curve"] = serde_json::json!([0.1, 0.2]);
    let f = d.join("theme.json");
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap();
    let t = parse_theme_cache(&f).expect("unknown fields are ignored");
    assert_eq!(t.id, svc::Theme::default().id);
}

#[test]
fn a_file_that_is_not_a_theme_is_an_error_and_not_a_panic() {
    let d = dir("bad");
    let f = d.join("theme.json");
    let whole = serde_json::to_string(&good_json()).unwrap();
    let mut wrong_schema = good_json();
    wrong_schema["schema"] = serde_json::json!(99);
    let mut bad_colour = good_json();
    bad_colour["colours"]["accent"] = serde_json::json!("not-a-colour");
    let cases: Vec<(&str, String)> = vec![
        ("empty", String::new()),
        ("cut off", whole[..whole.len() / 2].to_string()),
        ("not json", "<html>".to_string()),
        ("an array", "[1, 2]".to_string()),
        ("wrong schema", wrong_schema.to_string()),
        ("a bad colour", bad_colour.to_string()),
    ];
    for (name, body) in cases {
        std::fs::write(&f, body).unwrap();
        assert!(parse_theme_cache(&f).is_err(), "{name} must be an error");
    }
    assert!(
        parse_theme_cache(&d.join("missing.json")).is_err(),
        "no file is an error"
    );
}

#[test]
fn the_watcher_survives_a_bad_write_and_the_next_good_theme_arrives() {
    let d = dir("watch");
    let f = d.join("theme.json");
    svc::write_cache(&svc::Theme::default(), &f).unwrap();
    let rx = subscribe_theme_events_at(f.clone(), Duration::from_millis(20));
    std::thread::sleep(Duration::from_millis(80));

    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(&f, "{ this is not a theme").unwrap();
    assert!(
        rx.recv_timeout(Duration::from_millis(600)).is_err(),
        "a bad file sends no theme"
    );

    std::thread::sleep(Duration::from_millis(30));
    let mut other = svc::Theme::default();
    other.colours.accent = "#3AA59D".into();
    svc::write_cache(&other, &f).unwrap();
    let t = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the next good theme still arrives");
    assert_eq!(t.colours.accent.to_uppercase(), "#3AA59D");
}
