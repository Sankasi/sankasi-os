/// BL2612: Search results ranked by weighted score — exact app name match = 100, prefix match = 80,
/// settings keyword = 60, file basename = 50, calculator expression = 90; ties broken by recency.
/// Test: type "term" with known app, setting and file matches; assert result order matches weight table.
use super::*;

/// BL2612 part 1: weighted ranking produces correct result order — prefix app (80) beats
/// settings keyword (60), which beats file basename (50).
#[test]
fn bl2612_weighted_ranking_produces_correct_result_order() {
 let weights = SearchWeights::default();
 let mut rows = vec![
 Row {
 kind: RowKind::App,
 title: "Terminal".into(),
 sub: String::new(),
 icon: String::new(),
 app_id: "terminal.desktop".into(),
 item: Some(0),
 cmd: String::new(),
 id: "app:terminal.desktop".into(),
 matches: vec![(0, 4)],
 why: String::new(),
 },
 Row {
 kind: RowKind::Pane,
 title: "Terminal Settings".into(),
 sub: "Settings".into(),
 icon: String::new(),
 app_id: String::new(),
 item: Some(1),
 cmd: String::new(),
 id: "pane:terminal-settings".into(),
 matches: vec![(0, 4)],
 why: String::new(),
 },
 Row {
 kind: RowKind::File,
 title: "terminal.log".into(),
 sub: "/var/log".into(),
 icon: String::new(),
 app_id: String::new(),
 item: Some(2),
 cmd: String::new(),
 id: "file:/var/log/terminal.log".into(),
 matches: vec![(0, 4)],
 why: String::new(),
 },
 ];

 rank_rows(&mut rows, "term", &weights);

 let app_item = rows.iter().find(|r| r.kind == RowKind::App).unwrap().item.unwrap();
 let pane_item = rows.iter().find(|r| r.kind == RowKind::Pane).unwrap().item.unwrap();
 let file_item = rows.iter().find(|r| r.kind == RowKind::File).unwrap().item.unwrap();

 assert!(
 app_item < pane_item,
 "BL2612: app (prefix=80) must rank above pane (keyword=60), got app={} pane={}",
 app_item, pane_item
 );
 assert!(
 pane_item < file_item,
 "BL2612: pane (keyword=60) must rank above file (basename=50), got pane={} file={}",
 pane_item, file_item
 );
}

/// BL2612 part 2: exact app name match scores higher than prefix match.
#[test]
fn bl2612_exact_match_beats_prefix_match() {
 let weights = SearchWeights::default();
 let exact_row = Row {
 kind: RowKind::App,
 title: "term".into(),
 sub: String::new(),
 icon: String::new(),
 app_id: "term.desktop".into(),
 item: Some(0),
 cmd: String::new(),
 id: "app:term.desktop".into(),
 matches: vec![(0, 4)],
 why: String::new(),
 };
 let prefix_row = Row {
 kind: RowKind::App,
 title: "Terminal".into(),
 sub: String::new(),
 icon: String::new(),
 app_id: "terminal.desktop".into(),
 item: Some(1),
 cmd: String::new(),
 id: "app:terminal.desktop".into(),
 matches: vec![(0, 4)],
 why: String::new(),
 };

 let (exact_score, _) = score_row(&exact_row, "term", &weights);
 let (prefix_score, _) = score_row(&prefix_row, "term", &weights);

 assert_eq!(exact_score, 100, "BL2612: exact match must score 100");
 assert_eq!(prefix_score, 80, "BL2612: prefix match must score 80");
 assert!(exact_score > prefix_score, "BL2612: exact match must beat prefix match");
}

/// BL2612 part 3: calculator expression scores between exact and prefix app matches.
#[test]
fn bl2612_calculator_scores_between_exact_and_prefix() {
 let weights = SearchWeights::default();
 let answer_row = Row {
 kind: RowKind::Answer,
 title: "42".into(),
 sub: "6 × 7".into(),
 icon: String::new(),
 app_id: String::new(),
 item: Some(0),
 cmd: String::new(),
 id: "answer".into(),
 matches: vec![],
 why: String::new(),
 };
 let (calc_score, _) = score_row(&answer_row, "6*7", &weights);
 assert_eq!(calc_score, 90, "BL2612: calculator must score 90");
 assert!(
 calc_score > weights.prefix_app_name && calc_score < weights.exact_app_name,
 "BL2612: calculator (90) must be between prefix (80) and exact (100)"
 );
}

/// BL2612 part 4: default weights match the spec values.
#[test]
fn bl2612_default_weights_match_spec() {
 let w = SearchWeights::default();
 assert_eq!(w.exact_app_name, 100);
 assert_eq!(w.prefix_app_name, 80);
 assert_eq!(w.settings_keyword, 60);
 assert_eq!(w.file_basename, 50);
 assert_eq!(w.calculator, 90);
}

/// BL2612 part 5: custom weights are respected by score_row.
#[test]
fn bl2612_custom_weights_are_respected() {
 let weights = SearchWeights {
 exact_app_name: 200,
 prefix_app_name: 150,
 settings_keyword: 120,
 file_basename: 100,
 calculator: 180,
 };
 let row = Row {
 kind: RowKind::App,
 title: "Terminal".into(),
 sub: String::new(),
 icon: String::new(),
 app_id: "terminal.desktop".into(),
 item: Some(0),
 cmd: String::new(),
 id: "app:terminal.desktop".into(),
 matches: vec![(0, 4)],
 why: String::new(),
 };
 let (score, _) = score_row(&row, "term", &weights);
 assert_eq!(score, 150, "BL2612: custom prefix weight must be used");
}