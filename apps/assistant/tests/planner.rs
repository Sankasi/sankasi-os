//! BL1985: the rule planner (a table of phrases), the new plan kinds through the service, and unmapped text.
use sankasi_assistant::planner::RulePlanner;
use sankasi_assistant::*;
use std::path::PathBuf;

fn input(request: &str, selection: &[&str]) -> BackendInput {
    BackendInput { request: request.into(), location: PathBuf::from("/tmp/t"), selection: selection.iter().map(PathBuf::from).collect(), snippets: vec![] }
}

fn plan(request: &str, selection: &[&str]) -> Result<OperationPlan, BackendError> {
    RulePlanner::new(PathBuf::from("/home/ana")).plan(&input(request, selection))
}

const SEL: [&str; 2] = ["/tmp/t/a.pdf", "/tmp/t/b.png"];

#[test]
fn bl1985_a_table_of_phrases_maps_to_the_expected_kind_sources_and_target() {
    use Kind::*;
    use Overwrite::*;
    let sel: Vec<PathBuf> = SEL.iter().map(PathBuf::from).collect();
    let one = vec![PathBuf::from("/tmp/t/a.pdf")];
    #[allow(clippy::type_complexity)]
    let table: Vec<(&str, Kind, Vec<PathBuf>, Option<&str>, Overwrite)> = vec![
        ("move these to Archive", Move, sel.clone(), Some("/tmp/t/Archive"), Skip),
        ("Move the selected files to ~/Documents/Invoices", Move, sel.clone(), Some("/home/ana/Documents/Invoices"), Skip),
        ("please move these into /tmp/backup", Move, sel.clone(), Some("/tmp/backup"), Skip),
        ("copy these to Backup", Copy, sel.clone(), Some("/tmp/t/Backup"), Skip),
        ("Copy them to the USB folder", Copy, sel.clone(), Some("/tmp/t/USB"), Skip),
        ("copy these to Archive and replace existing", Copy, sel.clone(), Some("/tmp/t/Archive"), Replace),
        ("move these to Archive, keep both", Move, sel.clone(), Some("/tmp/t/Archive"), KeepBoth),
        ("delete these", Delete, sel.clone(), None, Skip),
        ("trash the selected files", Delete, sel.clone(), None, Skip),
        ("remove these files", Delete, sel.clone(), None, Skip),
        ("move a.pdf to Archive", Move, one.clone(), Some("/tmp/t/Archive"), Skip),
        ("Could you copy b.png to ~", Copy, vec![PathBuf::from("/tmp/t/b.png")], Some("/home/ana"), Skip),
    ];
    assert!(table.len() >= 12);
    for (phrase, kind, sources, target, overwrite) in table {
        let p = plan(phrase, &SEL).unwrap_or_else(|e| panic!("{phrase:?}: {e:?}"));
        assert_eq!(p.kind, kind, "{phrase}");
        assert_eq!(p.sources, sources, "{phrase}");
        assert_eq!(p.target.as_deref(), target.map(std::path::Path::new), "{phrase}");
        assert_eq!(p.overwrite, overwrite, "{phrase}");
        p.check_shape().unwrap_or_else(|e| panic!("{phrase}: {e}"));
    }
    // find
    let p = plan("find invoices from the last two months larger than 1 MB", &[]).unwrap();
    assert_eq!(p.kind, Kind::Find);
    assert_eq!(p.query, Some(SearchSpec { keyword: "invoice".into(), type_label: None, modified_days: Some(60), min_size: Some(1 << 20), max_size: None }));
    let p = plan("find photos from last week", &[]).unwrap();
    assert_eq!(p.query, Some(SearchSpec { keyword: String::new(), type_label: Some("Images".into()), modified_days: Some(7), min_size: None, max_size: None }));
    let p = plan("search pdf reports under 500 KB", &[]).unwrap();
    assert_eq!(p.query.as_ref().map(|q| (q.keyword.as_str(), q.type_label.as_deref(), q.max_size)), Some(("report", Some("PDF"), Some(500 * 1024))));
    // group by type
    let p = plan("group these by type", &SEL).unwrap();
    assert_eq!(p.kind, Kind::Group);
    assert_eq!(p.groups, vec![PlanGroup { target: "/tmp/t/Documents".into(), sources: vec!["/tmp/t/a.pdf".into()] }, PlanGroup { target: "/tmp/t/Images".into(), sources: vec!["/tmp/t/b.png".into()] }]);
}

#[test]
fn bl1985_group_by_date_uses_the_modified_month() {
    let t = tempfile::tempdir().unwrap();
    let (a, b) = (t.path().join("jan.txt"), t.path().join("mar.txt"));
    for (p, secs) in [(&a, 1_768_435_200u64), (&b, 1_772_409_600)] {
        let f = std::fs::File::create(p).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
    }
    let p = RulePlanner::new(PathBuf::from("/home/ana")).plan(&BackendInput { request: "organize these by date".into(), location: t.path().to_path_buf(), selection: vec![a.clone(), b.clone()], snippets: vec![] }).unwrap();
    assert_eq!(p.groups.iter().map(|g| g.target.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["2026-01", "2026-03"]);
}

#[test]
fn bl1985_text_it_cannot_map_is_the_named_no_plan_error_and_there_is_no_plan() {
    for phrase in ["write a poem", "what is the weather like", "move these", "copy these somewhere nice", "group these", "find", ""] {
        let e = plan(phrase, &SEL).unwrap_err();
        assert_eq!(e.name, "NoPlan", "{phrase:?}: {e:?}");
    }
    let e = plan("delete these", &[]).unwrap_err();
    assert_eq!((e.name.as_str(), e.message.contains("Select the files first")), ("NoPlan", true));
    // through the backend trait: an Err, not a reply
    assert!(RulePlanner::new("/".into()).propose(&input("write a poem", &SEL)).is_err());
}

struct On;
impl Settings for On {
    fn enabled(&self) -> bool { true }
    fn set_enabled(&self, _: bool) -> Result<(), String> { Ok(()) }
}

#[test]
fn bl1985_the_service_accepts_the_new_kinds_checks_their_scope_and_names_no_plan() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a.pdf");
    std::fs::write(&a, "x").unwrap();
    let svc = Service::new(std::sync::Arc::new(RulePlanner::new(t.path().to_path_buf())), std::sync::Arc::new(On), Scope::new(vec![t.path().to_path_buf()]));
    let ctx = |sel: Vec<PathBuf>| serde_json::to_string(&Context { location: t.path().to_path_buf(), selection: sel, snippets: vec![] }).unwrap();
    let p = svc.propose_plan("move these to Archive", &ctx(vec![a.clone()])).unwrap();
    assert_eq!((p.kind, p.id.as_str()), (Kind::Move, "plan-1"));
    let p = svc.propose_plan("find invoices larger than 1 MB", &ctx(vec![])).unwrap();
    assert_eq!(p.kind, Kind::Find);
    let p = svc.propose_plan("group these by type", &ctx(vec![a.clone()])).unwrap();
    assert_eq!(p.groups.len(), 1);
    assert!(matches!(svc.propose_plan("write a poem", &ctx(vec![a.clone()])), Err(AssistantError::NoPlan(_))));
    // a group aimed outside the scope is refused like any other plan
    let outside = svc.propose_plan("move these to /etc/evil", &ctx(vec![a]));
    assert!(matches!(outside, Err(AssistantError::ProtectedPath(_))), "{outside:?}");
}
