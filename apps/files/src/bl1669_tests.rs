//! BL1669: compare two files, read-only, through the real key.
use crate::batch2_harness::*;
use crate::compare::*;
use std::fs;

fn lines(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("line {i}")).collect()
}

fn write_lines(p: &std::path::Path, v: &[String]) {
    fs::write(p, v.join("\n") + "\n").unwrap();
}

#[test]
fn two_text_files_with_three_changed_lines_far_apart_give_three_hunks_with_numbers() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (d.path().join("a.txt"), d.path().join("b.txt"));
    let old = lines(100);
    let mut new = old.clone();
    new[4] = "line 5 CHANGED".into();
    new[49] = "line 50 CHANGED".into();
    new[94] = "line 95 CHANGED".into();
    write_lines(&a, &old);
    write_lines(&b, &new);
    let Outcome::Text { hunks, identical } = compare_files(&a, &b).unwrap() else { panic!("text expected") };
    assert!(!identical);
    assert_eq!(hunks.len(), 3);
    assert_eq!(hunks[0].header, "@@ -2,7 +2,7 @@");
    let first = &hunks[0].lines;
    assert_eq!(first.iter().filter(|l| l.kind == Kind::Removed).count(), 1);
    let removed = first.iter().find(|l| l.kind == Kind::Removed).unwrap();
    assert_eq!((removed.old_no, removed.new_no, removed.text.as_str()), (Some(5), None, "line 5"));
    let added = first.iter().find(|l| l.kind == Kind::Added).unwrap();
    assert_eq!((added.old_no, added.new_no, added.text.as_str()), (None, Some(5), "line 5 CHANGED"));
    // three lines of context either side
    assert_eq!(first.len(), 3 + 1 + 1 + 3);
    assert_eq!(compare_files(&a, &b).unwrap().verdict(), "The files differ: 3 change blocks.");
    // nearby changes share one hunk
    let mut near = old.clone();
    near[10] = "x".into();
    near[12] = "y".into();
    write_lines(&b, &near);
    let Outcome::Text { hunks, .. } = compare_files(&a, &b).unwrap() else { panic!() };
    assert_eq!(hunks.len(), 1);
    // inserted and deleted lines
    let mut ins = old.clone();
    ins.insert(20, "inserted".into());
    ins.remove(80);
    write_lines(&b, &ins);
    let Outcome::Text { hunks, .. } = compare_files(&a, &b).unwrap() else { panic!() };
    assert_eq!(hunks.len(), 2);
    // identical text
    write_lines(&b, &old);
    let o = compare_files(&a, &b).unwrap();
    assert!(matches!(&o, Outcome::Text { identical: true, hunks } if hunks.is_empty()));
    assert_eq!(o.verdict(), "The files are identical.");
}

#[test]
fn binary_files_get_a_size_and_sha256_verdict() {
    let d = tempfile::tempdir().unwrap();
    let blob: Vec<u8> = (0..5000u32).map(|i| (i * 7 % 256) as u8).chain([0u8, 0, 1]).collect();
    let (a, b, c) = (d.path().join("a.bin"), d.path().join("b.bin"), d.path().join("c.bin"));
    fs::write(&a, &blob).unwrap();
    fs::write(&b, &blob).unwrap();
    let mut other = blob.clone();
    other[100] ^= 0xFF;
    fs::write(&c, &other).unwrap();
    let Outcome::Binary { equal, size_a, size_b, sha_a, sha_b } = compare_files(&a, &b).unwrap() else { panic!("binary expected") };
    assert!(equal && size_a == size_b && sha_a == sha_b && sha_a.len() == 64);
    let out = compare_files(&a, &c).unwrap();
    let Outcome::Binary { equal, sha_a, sha_b, .. } = &out else { panic!() };
    assert!(!equal && sha_a != sha_b);
    assert!(out.verdict().contains("different") && out.verdict().contains("SHA-256 differs"));
    assert!(compare_files(&a, &b).unwrap().verdict().contains("identical"));
    // the sums are the real ones
    let sys = std::process::Command::new("sha256sum").arg(&a).output().unwrap();
    assert_eq!(sha_a_of(&compare_files(&a, &b).unwrap()), String::from_utf8(sys.stdout).unwrap().split_whitespace().next().unwrap());
}

fn sha_a_of(o: &Outcome) -> String {
    match o {
        Outcome::Binary { sha_a, .. } => sha_a.clone(),
        _ => panic!(),
    }
}

#[test]
fn text_files_over_five_megabytes_are_not_diffed_and_say_why() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (d.path().join("big-a.txt"), d.path().join("big-b.txt"));
    let line = "the same line over and over again\n";
    let body = line.repeat((CAP as usize / line.len()) + 10);
    fs::write(&a, &body).unwrap();
    fs::write(&b, &body).unwrap();
    let o = compare_files(&a, &b).unwrap();
    let Outcome::TooLarge { message, equal } = &o else { panic!("cap expected") };
    assert!(*equal);
    assert!(message.contains("larger than 5 MB") && message.contains("no line diff") && message.contains("identical"), "{message}");
    fs::write(&b, body.replacen("same", "SAME", 1)).unwrap();
    let o = compare_files(&a, &b).unwrap();
    assert!(matches!(&o, Outcome::TooLarge { equal: false, .. }));
    assert!(o.verdict().contains("different"));
    // just under the cap still diffs
    let small = line.repeat(1000);
    fs::write(&a, &small).unwrap();
    fs::write(&b, small.replacen("same", "SAME", 1)).unwrap();
    assert!(matches!(compare_files(&a, &b).unwrap(), Outcome::Text { .. }));
}

#[test]
fn ctrl_alt_c_compares_two_selected_files_and_changes_nothing_on_disk() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (d.path().join("a.txt"), d.path().join("b.txt"));
    let old = lines(30);
    let mut new = old.clone();
    new[9] = "line 10 CHANGED".into();
    write_lines(&a, &old);
    write_lines(&b, &new);
    let (ba, bb) = (fs::read(&a).unwrap(), fs::read(&b).unwrap());
    let mut w = Win::new(d.path());
    w.select("a.txt");
    w.key(CTRL_ALT_C, true, true, false);
    assert!(w.model.active_dialog.is_none());
    assert!(w.model.error_message.as_deref().unwrap_or("").contains("Select two files"));
    // select the second one too (Ctrl+click), then Compare
    let i = w.model.entries().iter().position(|e| e.name == "b.txt").unwrap();
    w.model.click_select(i, true, false);
    w.key(CTRL_ALT_C, true, true, false);
    let l = w.dialog_lines();
    assert_eq!(l[0], "The files differ: 1 change block.");
    assert!(l.iter().any(|x| x.starts_with("@@ -7,7 +7,7 @@")), "{l:?}");
    assert!(l.iter().any(|x| x.contains("-line 10") && x.contains("   10")), "line numbers and the removed line: {l:?}");
    assert!(l.iter().any(|x| x.contains("+line 10 CHANGED")));
    assert_eq!((fs::read(&a).unwrap(), fs::read(&b).unwrap()), (ba, bb), "compare is read-only");
    // folders are refused
    fs::create_dir(d.path().join("dir")).unwrap();
    w.model.close_dialog();
    w.model.refresh();
    w.select("dir");
    w.key(CTRL_ALT_C, true, true, false);
    assert!(w.model.error_message.as_deref().unwrap_or("").contains("Select two files"), "{:?}", w.model.error_message);
}
