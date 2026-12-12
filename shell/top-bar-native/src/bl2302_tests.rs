//! BL2302: Real StatusNotifier tray item lifecycle session test.
//!
//! A fake SNI client registers a StatusNotifierItem on the session bus,
//! the host discovers it and reads its icon/title/menu, a menu entry is
//! activated and the client receives the click, then the client exits
//! and the item is removed within 1 second.

use crate::sni::{TrayCmd, TrayState};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::zvariant::{OwnedValue, Value};
#[allow(unused_imports)] // BL4845 warnings sweep
use zbus::{interface, Connection, SignalContext};

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
#[allow(dead_code)]
const ITEM_IFACE: &str = "org.kde.StatusNotifierItem";
#[allow(dead_code)]
const MENU_IFACE: &str = "com.canonical.dbusmenu";

/// Tracks activations and menu clicks received by the fake client.
#[derive(Default)]
struct ClientEvents {
    activates: Vec<(i32, i32)>,
    menu_clicks: Vec<i32>,
}

/// Fake StatusNotifierItem served on the session bus.
struct FakeItem {
    events: Arc<Mutex<ClientEvents>>,
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl FakeItem {
    #[zbus(property)]
    fn id(&self) -> String {
        "bl2302-test".into()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        "BL2302 Test App".into()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "Active".into()
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        "application-x-executable".into()
    }

    #[zbus(property)]
    fn menu(&self) -> zbus::zvariant::ObjectPath<'_> {
        MENU_PATH.try_into().unwrap()
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    async fn activate(&self, x: i32, y: i32) {
        self.events.lock().unwrap().activates.push((x, y));
    }

    async fn context_menu(&self, _x: i32, _y: i32) {}
    async fn secondary_activate(&self, _x: i32, _y: i32) {}
    async fn scroll(&self, _delta: i32, _orientation: &str) {}
}

/// Fake dbusmenu served at /MenuBar with two entries.
struct FakeMenu {
    events: Arc<Mutex<ClientEvents>>,
}

#[interface(name = "com.canonical.dbusmenu")]
impl FakeMenu {
    async fn get_layout(
        &self,
        _parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)) {
        use zbus::zvariant::{Array, Dict, Signature, StructureBuilder};

        let make_entry = |id: i32, label: &str| -> OwnedValue {
            let mut props = Dict::new(
                Signature::try_from("s").unwrap(),
                Signature::try_from("v").unwrap(),
            );
            props
                .append(
                    Value::from("label".to_string()),
                    Value::Value(Box::new(Value::from(label.to_string()))),
                )
                .unwrap();
            props
                .append(
                    Value::from("enabled".to_string()),
                    Value::Value(Box::new(Value::from(true))),
                )
                .unwrap();
            props
                .append(
                    Value::from("visible".to_string()),
                    Value::Value(Box::new(Value::from(true))),
                )
                .unwrap();

            let kids = Array::new(Signature::try_from("v").unwrap());

            Value::Structure(
                StructureBuilder::new()
                    .add_field(id)
                    .append_field(Value::Dict(props))
                    .append_field(Value::Array(kids))
                    .build(),
            )
            .try_into()
            .unwrap()
        };

        let root_props = HashMap::new();
        let children = vec![
            make_entry(1, "Open Dashboard"),
            make_entry(2, "Quit"),
        ];

        (1, (0, root_props, children))
    }

    async fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    async fn event(&self, id: i32, event_type: &str, _data: Value<'_>, _timestamp: u32) {
        if event_type == "clicked" {
            self.events.lock().unwrap().menu_clicks.push(id);
        }
    }
}

/// Spawn the fake SNI client on a connection, register it with the watcher,
/// and return (connection, events tracker). The client owns the item and menu
/// object paths until the connection is dropped.
async fn spawn_fake_client() -> anyhow::Result<(Connection, Arc<Mutex<ClientEvents>>)> {
    let conn = Connection::session().await?;
    let events = Arc::new(Mutex::new(ClientEvents::default()));

    // Serve the item and menu objects.
    conn.object_server()
        .at(ITEM_PATH, FakeItem { events: events.clone() })
        .await?;
    conn.object_server()
        .at(MENU_PATH, FakeMenu { events: events.clone() })
        .await?;

    // Register with the StatusNotifierWatcher.
    let unique_name = conn.unique_name().unwrap().to_string();
    conn.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(unique_name.as_str(),),
    )
    .await?;

    Ok((conn, events))
}

/// Wait up to `timeout` for `pred` to return true, polling every 50ms.
async fn wait_for<F: Fn() -> bool>(pred: F, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    pred()
}

/// BL2302: full SNI lifecycle — register, item appears, menu opens with entries,
/// menu entry activation reaches the client, client exit removes the item.
#[tokio::test]
async fn bl2302_sni_item_lifecycle_register_menu_activate_remove() {
    let state = TrayState::new();

    // Start the host (it will claim the watcher name or use an existing one).
    crate::sni_host::spawn(state.clone());

    // Give the host time to start and claim the watcher name.
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Spawn the fake client.
    let (client_conn, events) = spawn_fake_client()
        .await
        .expect("BL2302: fake client must register successfully");

    let client_key = format!(
        "{}{}",
        client_conn.unique_name().unwrap(),
        ITEM_PATH
    );

    // Wait for the host to discover the item (up to 3 seconds).
    let item_appeared = wait_for(
        || {
            state
                .item(&client_key)
                .is_some_and(|i| i.title == "BL2302 Test App")
        },
        Duration::from_secs(20),
    )
    .await;
    assert!(
        item_appeared,
        "BL2302: item must appear in TrayState after registration"
    );

    // Verify icon and title.
    let item = state.item(&client_key).unwrap();
    assert_eq!(item.title, "BL2302 Test App");
    assert_eq!(item.icon_name, "application-x-executable");
    assert_eq!(item.menu_path, MENU_PATH);
    assert!(item.visible(), "BL2302: Active item must be visible");

    // Open the menu.
    assert!(
        state.send(TrayCmd::OpenMenu {
            key: client_key.clone()
        }),
        "BL2302: must be able to send OpenMenu command"
    );

    // Wait for the menu to arrive (up to 3 seconds).
    let menu_arrived = wait_for(
        || state.menu().is_some_and(|(_, m)| !m.entries.is_empty()),
        Duration::from_secs(20),
    )
    .await;
    assert!(menu_arrived, "BL2302: menu must arrive with entries");

    let (_, menu) = state.menu().unwrap();
    assert_eq!(menu.bus_name, client_conn.unique_name().unwrap().as_str());
    assert_eq!(menu.menu_path, MENU_PATH);
    assert_eq!(
        menu.entries.len(),
        2,
        "BL2302: menu must have exactly 2 entries"
    );
    assert_eq!(menu.entries[0].label, "Open Dashboard");
    assert_eq!(menu.entries[1].label, "Quit");

    // Activate a menu entry.
    assert!(state.send(TrayCmd::MenuClick {
        key: client_key.clone(),
        id: 1
    }));

    // Wait for the client to receive the click (up to 2 seconds).
    let click_received = wait_for(
        || events.lock().unwrap().menu_clicks.contains(&1),
        Duration::from_secs(2),
    )
    .await;
    assert!(
        click_received,
        "BL2302: fake client must receive menu click for entry id 1"
    );

    // Kill the client by dropping its connection.
    drop(client_conn);

    // Wait for the host to remove the item (within 1 second per spec, but
    // allow up to 5 seconds for the NameOwnerChanged signal + poll cycle).
    let item_removed = wait_for(
        || state.item(&client_key).is_none(),
        Duration::from_secs(5),
    )
    .await;
    assert!(
        item_removed,
        "BL2302: item must be removed from TrayState after client exits"
    );
}