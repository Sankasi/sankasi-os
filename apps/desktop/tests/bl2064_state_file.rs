//! BL2064 (docs/design/desktop-sheaf.md section 9): the sheaf state file, on the live desktop. A truncated file and a file of a
//! newer version (99) are ignored with a log line that names the file and the reason, and the desktop starts with every folder
//! a plain tile; a valid file brings the sheaf back, gathered. A write after a bad file keeps the old one beside it, writes a
//! versioned file, and the roam export leaves the sheaf state out. (The crash between the temp file and the rename is the
//! `view_store` unit test: the old file stays whole.)
mod support;
use sankasi_desktop_actions::sheaf::view_store as vs;
use serde_json::Value;
use support::{serial, Live, Options};

/// the name the compositor gives its output, which is the desktop id the desktop keys its state by
const OUT: &str = "sankasi-output-0";

fn seed(content: &'static str) -> Options {
    Options {
        output: OUT.into(),
        setup: Some(Box::new(move |home| {
            let file = home.join(".config/sankasi/files/view-config.json");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, content).unwrap();
        })),
        ..Default::default()
    }
}

fn valid_text() -> String {
    format!(r#"{{"{ctx}":{{"icon_size":64,"sheaf":{{"version":1,"gathered":["Projects"],"presentation":{{"Projects":"Arc"}},"sort_key":"Name"}}}}}}"#, ctx = vs::context_id(OUT))
}

#[test]
fn bl2064_a_valid_file_restores_the_sheaf_gathered_with_no_warning() {
    let _s = serial();
    let text: &'static str = Box::leak(valid_text().into_boxed_str());
    let mut live = Live::with(seed(text));
    live.wait("the folder tile", |l| l.tile("Projects").is_some());
    let t = live.tile("Projects").unwrap();
    assert_eq!((t["sheaf"].clone(), t["state"].clone()), (Value::Bool(true), Value::String("Gathered".into())), "{t}");
    assert!(!live.log().contains("sheaf state"), "nothing to warn about: {}", live.log());
}

#[test]
fn bl2064_a_truncated_file_is_ignored_by_name_every_folder_is_plain_and_the_next_write_keeps_the_old_file() {
    let _s = serial();
    let full = valid_text();
    let truncated: &'static str = Box::leak(full[..full.len() / 2].to_string().into_boxed_str());
    let mut live = Live::with(seed(truncated));
    live.wait("the folder tile", |l| l.tile("Projects").is_some());
    assert_eq!(live.tile("Projects").unwrap()["sheaf"], false, "a plain tile");
    let log = live.log();
    assert!(log.contains("sheaf state") && log.contains("view-config.json") && log.contains("not valid JSON"), "a named log line: {log}");

    // the person makes it a sheaf anyway: the new file is versioned and valid, the old one is kept beside it
    live.make_sheaf("Projects");
    let file = live.view_config_file();
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).expect("a valid file now");
    assert_eq!(written[live.context()]["sheaf"]["version"], vs::VERSION);
    assert_eq!(std::fs::read_to_string(file.with_extension("json.corrupt")).unwrap(), truncated, "the old file is kept");

    // the roam export of that file carries no sheaf state
    let exported = vs::roam_export(&written);
    assert!(exported[live.context()].get("sheaf").is_none(), "{exported}");
    assert!(!exported.to_string().contains("Projects"));
}

#[test]
fn bl2064_a_version_99_file_is_ignored_by_name_and_set_aside_not_overwritten_unseen() {
    let _s = serial();
    let newer: &'static str = Box::leak(
        format!(r#"{{"{}":{{"sheaf":{{"version":99,"gathered":["Projects"],"presentation":{{"Projects":"Arc"}}}}}}}}"#, vs::context_id(OUT)).into_boxed_str(),
    );
    let mut live = Live::with(seed(newer));
    live.wait("the folder tile", |l| l.tile("Projects").is_some());
    assert_eq!(live.tile("Projects").unwrap()["sheaf"], false, "a newer file is not read: a plain tile");
    let log = live.log();
    assert!(log.contains("sheaf state") && log.contains("version 99") && log.contains("view-config.json"), "{log}");
    live.make_sheaf("Projects");
    let file = live.view_config_file();
    assert_eq!(std::fs::read_to_string(file.with_extension("json.v99.bak")).unwrap(), newer, "the newer file is kept");
    // a restart reads what this desktop wrote
    live.restart();
    live.wait("the folder tile again", |l| l.tile("Projects").is_some());
    assert_eq!(live.tile("Projects").unwrap()["sheaf"], true);
}
