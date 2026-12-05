//! B11, F12 on the real file portal: a file nobody marked but which holds an ID or a card number reads as classified for
//! a sandboxed app going through a folder, wherever in the file it is; the person can still choose that one file. A folder
//! cannot be carried off. Each test fails if the scan is removed.
#![cfg(feature = "service")]
use sankasi_caller_identity::Holder;
use sankasi_permissions::consent::*;
use sankasi_permissions::portal::{Consent, Gesture, Portal};
use sankasi_permissions::transfer::{label_of_text, Label};
use sankasi_permissions::{Access, Grant};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Yes(Mutex<Vec<String>>);
impl Consent for Yes {
    fn refused(&self, _who: &Who, what: &str, reason: &str) {
        self.0.lock().unwrap().push(format!("{what}: {reason}"));
    }
    fn check(&self, _q: &Query) -> Answer {
        Answer {
            state: State::Allowed,
            reason: String::new(),
            record: Some(1),
        }
    }
    fn allow_gesture(&self, _w: &Who, _g: &Grant, _h: HowLong, _b: &str) -> Result<u64, String> {
        Ok(1)
    }
}

fn app() -> Who {
    Who {
        signer: "devkey".into(),
        app_id: "low.trust".into(),
    }
}

const SSN: &str = "Employee: A. Person, SSN 123-45-6789\n";

fn rig() -> (tempfile::TempDir, Portal, Arc<Yes>) {
    let d = tempfile::tempdir().unwrap();
    let docs = d.path().join("docs");
    std::fs::create_dir(&docs).unwrap();
    std::fs::write(docs.join("plain.txt"), "just some words").unwrap();
    std::fs::write(docs.join("people.csv"), SSN).unwrap();
    let mut late = vec![b'x'; (1 << 20) + 500];
    late.extend_from_slice(SSN.as_bytes());
    std::fs::write(docs.join("late.txt"), &late).unwrap();
    let c = Arc::new(Yes::default());
    let p = Portal::new(d.path().to_path_buf(), 1000, "s".into(), c.clone());
    (d, p, c)
}

fn handle(p: &Portal, path: &std::path::Path) -> String {
    let v = p
        .grant(
            &app(),
            path,
            Access::Read,
            Gesture::Picker,
            Holder::this_process(),
        )
        .unwrap();
    v["handle"].as_str().unwrap().to_string()
}

#[test]
fn going_through_a_folder_a_sandboxed_app_does_not_get_what_holds_an_id() {
    let (d, p, c) = rig();
    let h = handle(&p, &d.path().join("docs"));
    assert_eq!(
        p.read(&me(), &app(), &h, "plain.txt", 0, 100).unwrap(),
        b"just some words"
    );
    let e = p.read(&me(), &app(), &h, "people.csv", 0, 100).unwrap_err();
    assert!(e.contains("personal data"), "{e}");
    // and it is reported, as B10 asks
    let said = c.0.lock().unwrap().clone();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("files.read"));
}

#[test]
fn an_id_past_the_first_read_is_found_when_that_part_is_asked_for() {
    let (d, p, _) = rig();
    let h = handle(&p, &d.path().join("docs"));
    let e = p
        .read(&me(), &app(), &h, "late.txt", 1 << 20, 4096)
        .unwrap_err();
    assert!(e.contains("personal data"), "{e}");
}

#[test]
fn the_person_can_still_choose_that_one_file() {
    let (d, p, _) = rig();
    let h = handle(&p, &d.path().join("docs/people.csv"));
    assert_eq!(
        p.read(&me(), &app(), &h, "", 0, 100).unwrap(),
        SSN.as_bytes()
    );
}

#[test]
fn a_platform_app_going_through_a_folder_is_not_held_to_it() {
    let (d, p, _) = rig();
    let who = Who {
        signer: PLATFORM_SIGNER.into(),
        app_id: "files".into(),
    };
    let v = p
        .grant(
            &who,
            &d.path().join("docs"),
            Access::Read,
            Gesture::Picker,
            Holder::this_process(),
        )
        .unwrap();
    let h = v["handle"].as_str().unwrap();
    assert_eq!(
        p.read(&me(), &who, h, "people.csv", 0, 100).unwrap(),
        SSN.as_bytes()
    );
}

#[test]
fn the_table_says_what_the_portal_acts_on() {
    assert_eq!(label_of_text(SSN), Label::Classified);
    assert_eq!(label_of_text("just some words"), Label::Public);
}

/// This process, as the kernel names it on a socket pair (S1: handles belong to a process).
fn me() -> sankasi_caller_identity::CallerIdentity {
    thread_local! {
        static PAIR: (std::os::unix::net::UnixStream, std::os::unix::net::UnixStream) =
            std::os::unix::net::UnixStream::pair().unwrap();
    }
    PAIR.with(|p| sankasi_caller_identity::CallerIdentity::of(&p.0).unwrap())
}
