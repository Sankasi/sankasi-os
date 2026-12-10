#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
// Private EDS D-Bus fixture shared by protocol and native renderer tests.
use sankasi_top_bar_native::calendar_data;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};
use zbus::{interface, Connection};
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[derive(Default)]
pub struct Seen {
    pub sources: Mutex<Vec<String>>,
    pub queries: Mutex<Vec<String>>,
    pub closes: Mutex<usize>,
}
struct Source {
    uid: &'static str,
    data: &'static str,
}
#[interface(name = "org.gnome.evolution.dataserver.Source")]
impl Source {
    #[zbus(property, name = "UID")]
    fn uid(&self) -> &str {
        self.uid
    }
    #[zbus(property)]
    fn data(&self) -> &str {
        self.data
    }
}
struct Factory(Arc<Seen>);
#[interface(name = "org.gnome.evolution.dataserver.CalendarFactory")]
impl Factory {
    fn open_calendar(&self, uid: &str) -> (String, String) {
        self.0.sources.lock().unwrap().push(uid.to_owned());
        (
            "/org/gnome/evolution/dataserver/Calendar/fixture".into(),
            "org.sankasi.CalendarFixture".into(),
        )
    }
}
struct Calendar {
    seen: Arc<Seen>,
    objects: Arc<Mutex<Vec<String>>>,
}
#[interface(name = "org.gnome.evolution.dataserver.Calendar")]
impl Calendar {
    fn open(&self) -> Vec<String> {
        Vec::new()
    }
    fn get_object_list(&self, query: &str) -> Vec<String> {
        self.seen.queries.lock().unwrap().push(query.to_owned());
        self.objects.lock().unwrap().clone()
    }
    fn close(&self) {
        *self.seen.closes.lock().unwrap() += 1;
    }
}

pub struct Eds {
    pub address: String,
    pub seen: Arc<Seen>,
    pub objects: Arc<Mutex<Vec<String>>>,
    _server: Connection,
    _daemon: Process,
}
impl Eds {
    pub async fn start(objects: Vec<String>) -> Self {
        let child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon is a required test dependency");
        let mut daemon = Process(child);
        let mut address = String::new();
        BufReader::new(daemon.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim();
        assert!(!address.is_empty(), "private session bus did not start");
        let seen = Arc::new(Seen::default());
        let objects = Arc::new(Mutex::new(objects));
        let server = zbus::connection::Builder::address(address)
        .unwrap()
        .name(calendar_data::SOURCES_BUS)
        .unwrap()
        .name(calendar_data::CALENDAR_BUS)
        .unwrap()
        .name("org.sankasi.CalendarFixture")
        .unwrap()
        .serve_at(calendar_data::SOURCE_ROOT, zbus::fdo::ObjectManager)
        .unwrap()
        .serve_at(
            format!("{}/work", calendar_data::SOURCE_ROOT),
            Source {
                uid: "work",
                data: "[Data Source]\nEnabled=true\n[Calendar]\nBackendName=local\nSelected=true\n",
            },
        )
        .unwrap()
        .serve_at(
            format!("{}/disabled", calendar_data::SOURCE_ROOT),
            Source {
                uid: "disabled",
                data: "[Data Source]\nEnabled=false\n[Calendar]\nBackendName=local\n",
            },
        )
        .unwrap()
        .serve_at(
            format!("{}/contacts", calendar_data::SOURCE_ROOT),
            Source {
                uid: "contacts",
                data: "[Data Source]\nEnabled=true\n[Address Book]\nBackendName=local\n",
            },
        )
        .unwrap()
        .serve_at(format!("{}/parent", calendar_data::SOURCE_ROOT), Source {
            uid: "parent", data: "[Data Source]\nEnabled=false\n" }).unwrap()
        .serve_at(format!("{}/child", calendar_data::SOURCE_ROOT), Source {
            uid: "child", data: "[Data Source]\nEnabled=true\nParent=parent\n[Calendar]\nBackendName=local\n" }).unwrap()
        .serve_at(format!("{}/deselected", calendar_data::SOURCE_ROOT), Source {
            uid: "deselected", data: "[Data Source]\nEnabled=true\n[Calendar]\nBackendName=local\nSelected=false\n" }).unwrap()
        .serve_at(calendar_data::FACTORY_PATH, Factory(seen.clone()))
        .unwrap()
        .serve_at(
            "/org/gnome/evolution/dataserver/Calendar/fixture",
            Calendar {
                seen: seen.clone(),
                objects: objects.clone(),
            },
        )
        .unwrap()
        .build()
        .await
        .unwrap();
        Self {
            address: address.to_owned(),
            seen,
            objects,
            _server: server,
            _daemon: daemon,
        }
    }
}
