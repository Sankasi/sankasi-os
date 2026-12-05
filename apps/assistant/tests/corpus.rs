//! BL1991: the golden corpus replayed against the rule planner and a registered fixture backend.
use sankasi_assistant::corpus;
use sankasi_assistant::planner::RulePlanner;
use sankasi_assistant::*;
use std::path::PathBuf;

const CORPUS: &str = include_str!("corpus.json");

/// A fixture backend that always answers with one plan.
struct Fixed;
impl Backend for Fixed {
    fn propose(&self, _: &BackendInput) -> Result<String, BackendError> {
        Ok(r#"{"kind":"delete","sources":["/tmp/t/a.pdf"],"overwrite":"skip","explanation":"fixture backend"}"#.to_string())
    }
    fn cancel(&self, _: &str) {}
}

fn rule() -> RulePlanner { RulePlanner::new(PathBuf::from("/home/ana")) }

#[test]
fn bl1991_the_checked_in_corpus_passes() {
    let r = rule();
    let n = corpus::run(CORPUS, &[("rule", &r), ("fixture", &Fixed)]).unwrap_or_else(|d| panic!("{d}"));
    assert!(n >= 25, "{n} entries");
}

#[test]
fn bl1991_a_one_line_change_to_an_expected_plan_fails_with_the_request_and_a_diff() {
    let mutated = CORPUS.replacen("\"/tmp/t/Archive\"", "\"/tmp/t/Archiv\"", 1);
    assert_ne!(mutated, CORPUS);
    let r = rule();
    let d = corpus::run(&mutated, &[("rule", &r), ("fixture", &Fixed)]).unwrap_err();
    let text = d.to_string();
    assert!(text.contains("request: move these to Archive"), "{text}");
    assert!(text.contains("- ") && text.contains("+ ") && text.contains("Archiv"), "a line diff: {text}");
}

/// Print a fresh tests/corpus.json for the requests below (`cargo test -p sankasi-assistant --test corpus write_corpus -- --ignored
/// --nocapture`, the text between CORPUS-BEGIN and CORPUS-END); review the diff before checking it in.
#[test]
#[ignore]
fn write_corpus() {
    let sel = ["/tmp/t/a.pdf", "/tmp/t/b.png", "/tmp/t/c.txt"];
    let one = ["/tmp/t/a.pdf"];
    let requests: Vec<(&str, &[&str], &str)> = vec![
        ("move these to Archive", &sel, "rule"),
        ("move these to ~/Documents/Invoices", &sel, "rule"),
        ("please move these into /tmp/backup", &sel, "rule"),
        ("move a.pdf to Archive", &one, "rule"),
        ("copy these to Backup", &sel, "rule"),
        ("copy them to the USB folder", &sel, "rule"),
        ("copy these to Archive and replace existing", &sel, "rule"),
        ("copy these to Archive, keep both", &sel, "rule"),
        ("delete these", &sel, "rule"),
        ("trash the selected files", &sel, "rule"),
        ("remove a.pdf", &one, "rule"),
        ("find invoices from the last two months larger than 1 MB", &[], "rule"),
        ("find photos from last week", &[], "rule"),
        ("search pdf reports under 500 KB", &[], "rule"),
        ("show me music from the past 3 months", &[], "rule"),
        ("find tax", &[], "rule"),
        ("group these by type", &sel, "rule"),
        ("organize these by kind", &sel, "rule"),
        ("write a poem", &sel, "rule"),
        ("what is the weather like", &[], "rule"),
        ("move these", &sel, "rule"),
        ("delete these", &[], "rule"),
        ("group these", &sel, "rule"),
        ("tidy up my files", &sel, "fixture"),
        ("anything at all", &[], "fixture"),
    ];
    let r = rule();
    let mut out = Vec::new();
    for (req, selection, backend) in requests {
        let b: &dyn Backend = if backend == "rule" { &r } else { &Fixed };
        let input = BackendInput { request: req.into(), location: "/tmp/t".into(), selection: selection.iter().map(PathBuf::from).collect(), snippets: vec![] };
        let mut e = serde_json::json!({"request": req, "location": "/tmp/t", "selection": selection});
        if backend != "rule" { e["backend"] = backend.into(); }
        match b.propose(&input) {
            Ok(t) => e["expect"] = serde_json::from_str(&t).unwrap(),
            Err(be) => e["expect_error"] = be.name.into(),
        }
        out.push(e);
    }
    println!("CORPUS-BEGIN\n{}\nCORPUS-END", serde_json::to_string_pretty(&out).unwrap());
}
