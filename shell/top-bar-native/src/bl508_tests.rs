use super::*;
use wayland_client::{Connection, Proxy};
#[derive(Default)]
struct Identities;
wayland_client::delegate_noop!(Identities: ignore wayland_client::protocol::wl_registry::WlRegistry);
fn identities() -> (Connection, std::os::unix::net::UnixStream, Vec<ObjectId>) {
    let (client, server) = std::os::unix::net::UnixStream::pair().unwrap();
    let connection = Connection::from_socket(client).unwrap();
    let queue = connection.new_event_queue::<Identities>();
    let ids = (0..3).map(|_| connection.display().get_registry(&queue.handle(), ()).id()).collect();
    (connection, server, ids)
}
fn window(id: u64, app: &str, output: &ObjectId, active: bool) -> WindowInfo {
    WindowInfo { id, app_id: app.into(), title: format!("{app} window"), active,
        minimized: false, icon: String::new(), handle: None, output_count: 1,
        output_ids: vec![output.clone()], demands_attention: false }
}
#[test]
fn bl508_app_rows_and_icon_actions_are_scoped_to_their_monitor() {
    let (_connection, _server, ids) = identities(); let (left, right) = (&ids[0], &ids[1]);
    let windows = vec![window(1, "files", left, false), window(2, "files", right, true),
        window(3, "terminal", right, false), window(4, "editor", left, false)];
    let pins = vec![PinnedApp { id: "files".into(), label: "Files".into(), icon: String::new() },
        PinnedApp { id: "terminal".into(), label: "Terminal".into(), icon: String::new() }];
    let row = app_icons_for_output(&windows, &pins, "files", Some(left));
    let icons: Vec<_> = row.iter().filter_map(|element| match element {
        Element::AppIcon { app_id, running, active, .. } => Some((app_id.as_str(), *running, *active)), _ => None }).collect();
    assert_eq!(icons, vec![("files", true, false), ("terminal", false, false), ("editor", true, false)]);
    let row = app_icons_for_output(&windows, &pins, "files", Some(right));
    let icons: Vec<_> = row.iter().filter_map(|element| match element {
        Element::AppIcon { app_id, running, active, .. } => Some((app_id.as_str(), *running, *active)), _ => None }).collect();
    assert_eq!(icons, vec![("files", true, true), ("terminal", true, false)]);
    let unfocused = app_icons_for_output(&windows, &pins, "", Some(right));
    assert!(unfocused.iter().all(|e| !matches!(e, Element::AppIcon { active: true, .. })),
        "stale active events cannot override cleared compositor focus");
    assert_eq!(pick_icon_window_for_output(&windows, "files", Some(left)).unwrap().id, 1);
    assert_eq!(pick_icon_window_for_output(&windows, "files", Some(right)).unwrap().id, 2);
    assert!(pick_icon_window_for_output(&windows, "terminal", Some(left)).is_none());
}
#[test]
fn bl508_spanning_window_is_visible_on_both_bars_and_unknown_output_is_not_guessed() {
    let (_connection, _server, ids) = identities(); let (left, right) = (&ids[0], &ids[1]);
    let mut spanning = window(1, "editor", left, true);
    spanning.output_ids.push(right.clone()); spanning.output_count = 2;
    let unknown = WindowInfo { output_ids: Vec::new(), output_count: 0, ..window(2, "unknown", left, false) };
    let windows = [spanning, unknown];
    for output in [left, right] {
        let row = app_icons_for_output(&windows, &[], "editor", Some(output));
        assert_eq!(row.len(), 1);
        assert!(matches!(&row[0], Element::AppIcon { app_id, active: true, workspace_count: 2, .. } if app_id == "editor"));
    }
}
#[test]
fn bl508_duplicate_events_and_disconnect_keep_output_membership_consistent() {
    let (_connection, _server, ids) = identities(); let (left, right, unknown) = (&ids[0], &ids[1], &ids[2]);
    let mut window = window(1, "editor", left, true);
    window.output_enter(left.clone()); assert_eq!(window.output_count, 1);
    window.output_enter(right.clone()); assert_eq!(window.output_count, 2);
    window.output_leave(unknown); assert_eq!(window.output_count, 2);
    window.output_leave(left); assert_eq!(window.output_ids, vec![right.clone()]);
    assert_eq!(window.output_count, 1);
    window.output_leave(right); window.output_leave(right);
    assert_eq!(window.output_count, 0);
    assert!(!window_on_output(&window, Some(left)) && !window_on_output(&window, Some(right)));
}
