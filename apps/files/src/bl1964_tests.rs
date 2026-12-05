//! BL1964: the inspector follows the selection: several items give a summary (count, total size, common type), one gives
//! that item's own metadata, and a mixed selection never shows one arbitrary item.
use crate::batch2_harness::*;
use crate::preview::{Inspected, Summary};
use std::fs;
use std::path::PathBuf;

fn tree() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("docs");
    fs::create_dir_all(d.join("folder")).unwrap();
    fs::write(d.join("a.txt"), vec![b'a'; 100]).unwrap();
    fs::write(d.join("b.txt"), vec![b'b'; 250]).unwrap();
    fs::write(d.join("c.png"), vec![0u8; 650]).unwrap();
    (t, d)
}

fn select(w: &mut Win, names: &[&str]) {
    let idx: Vec<usize> = names.iter().map(|n| w.model.entries().iter().position(|e| e.name == *n).unwrap()).collect();
    w.model.select_indices(&idx, false);
}

#[test]
fn three_files_and_a_folder_give_count_four_the_summed_size_and_mixed_types() {
    let (_t, d) = tree();
    let mut w = Win::new(&d);
    select(&mut w, &["a.txt", "b.txt", "c.png", "folder"]);
    let Inspected::Many(s) = w.model.inspected() else { panic!("a summary was expected") };
    assert_eq!((s.count, s.files, s.folders), (4, 3, 1));
    assert_eq!(s.total_bytes, 1000, "100 + 250 + 650");
    assert_eq!(s.kind, "Mixed types");
    let rows = s.rows();
    assert_eq!(rows[0], ("Items".to_string(), "4 (3 files, 1 folder)".to_string()));
    assert!(rows[1].1.starts_with("1000 B") || rows[1].1.contains("(1000 bytes)"), "{:?}", rows[1]);
    assert!(rows[1].1.contains("not counting what is inside the folder"), "{:?}", rows[1]);
    assert_eq!(rows[2], ("Type".to_string(), "Mixed types".to_string()));
}

#[test]
fn files_of_one_type_name_that_type() {
    let (_t, d) = tree();
    let mut w = Win::new(&d);
    select(&mut w, &["a.txt", "b.txt"]);
    let Inspected::Many(s) = w.model.inspected() else { panic!() };
    assert_eq!((s.count, s.total_bytes, s.kind.as_str()), (2, 350, "Text File"));
}

#[test]
fn selecting_one_returns_to_the_single_file_view_with_its_permissions() {
    let (_t, d) = tree();
    let mut w = Win::new(&d);
    select(&mut w, &["a.txt", "b.txt", "folder"]);
    assert!(matches!(w.model.inspected(), Inspected::Many(_)));
    select(&mut w, &["b.txt"]);
    let Inspected::One(e) = w.model.inspected() else { panic!("one item selected: the single view") };
    assert_eq!(e.name, "b.txt");
    let rows = crate::preview::get(&e).rows.clone();
    let perm = rows.iter().find(|r| r.0 == "Permissions").expect("a permissions row").1.clone();
    assert!(perm.contains("read") || perm.contains("write"), "{perm}");
    assert!(rows.iter().any(|r| r.0 == "Mode" && r.1.len() == 3), "{rows:?}");
    assert!(rows.iter().any(|r| r.0 == "Size" && r.1.contains("250")), "{rows:?}");
    w.model.select_indices(&[], false);
    assert!(matches!(w.model.inspected(), Inspected::Nothing));
}

#[test]
fn the_open_pane_paints_the_summary_not_one_items_metadata() {
    let (_t, d) = tree();
    let mut w = Win::new(&d);
    w.model.preview_open = true;
    select(&mut w, &["a.txt"]);
    w.draw();
    let single = w.pixels().to_vec();
    select(&mut w, &["a.txt", "b.txt", "c.png"]);
    w.draw();
    let many = w.pixels().to_vec();
    assert_ne!(single, many, "the pane changed with the selection");
    // two different multi-selections with different totals paint differently, and one pixel pass per item set
    select(&mut w, &["a.txt", "b.txt"]);
    w.draw();
    assert_ne!(many, w.pixels().to_vec(), "the summary follows the selection");
    let _ = Summary::of(&[]);
}
