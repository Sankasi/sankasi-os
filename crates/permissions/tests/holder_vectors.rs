//! S1 (T03): holder-bound handles, the shared cases in `holder_vectors.json`. The Python mirror
//! (`sankasi_agent/consent.py`, `tests/test_holder_handles_s1.py`) runs the same file. Actors are separate processes of
//! this user, connected to a socket so the kernel names them.
#![cfg(feature = "service")]
use sankasi_caller_identity::{CallerIdentity, Handles, Holder};
use sankasi_permissions::service::{Ref, Shown};
use serde_json::Value;
use std::collections::HashMap;
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Child, Command, Stdio};

struct Actors {
    _d: tempfile::TempDir,
    l: UnixListener,
    path: std::path::PathBuf,
    procs: HashMap<String, (Child, UnixStream, CallerIdentity)>,
}

impl Actors {
    fn new() -> Actors {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("s");
        let l = UnixListener::bind(&path).unwrap();
        Actors {
            _d: d,
            l,
            path,
            procs: HashMap::new(),
        }
    }
    fn get(&mut self, name: &str) -> &CallerIdentity {
        if !self.procs.contains_key(name) {
            let c = Command::new("python3")
                .args(["-I", "-c", "import socket,sys\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\nsys.stdin.read()"])
                .arg(&self.path)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            let (s, _) = self.l.accept().unwrap();
            let id = CallerIdentity::of(&s).unwrap();
            self.procs.insert(name.into(), (c, s, id));
        }
        &self.procs[name].2
    }
    fn holder(&mut self, name: &str) -> Holder {
        let k = self.get(name).key();
        Holder::vouched(k.pid, k.start_time).unwrap()
    }
    fn exit(&mut self, name: &str) {
        self.get(name);
        let (c, _, _) = self.procs.get_mut(name).unwrap();
        c.kill().unwrap();
        c.wait().unwrap();
    }
}

impl Drop for Actors {
    fn drop(&mut self) {
        for (c, _, _) in self.procs.values_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn cases(kind: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(include_str!("holder_vectors.json")).unwrap();
    v[kind].as_array().unwrap().clone()
}

fn r#ref(s: &str) -> (Ref, u64) {
    let n = s[1..].parse().unwrap();
    (
        if s.starts_with('q') {
            Ref::Question
        } else {
            Ref::Refusal
        },
        n,
    )
}

#[test]
fn grants_are_the_named_process_s_alone() {
    for case in cases("grants") {
        let (mut a, mut h, mut ids): (Actors, Handles<()>, HashMap<String, u64>) =
            (Actors::new(), Handles::new(), HashMap::new());
        for st in case["steps"].as_array().unwrap() {
            let s = |k: &str| st[k].as_str().unwrap_or("").to_string();
            match st["op"].as_str().unwrap() {
                "issue" => {
                    let hold = a.holder(&s("to"));
                    ids.insert(s("as"), h.issue_to(hold, ()));
                }
                "use" => {
                    let id = ids[&s("handle")];
                    let c = a.get(&s("by"));
                    assert_eq!(h.get(c, id).is_ok(), st["expect"], "{}: {st}", case["name"]);
                }
                "visible" => {
                    let id = ids[&s("handle")];
                    let c = a.get(&s("by"));
                    assert_eq!(h.visible_to(c, id), st["expect"], "{}: {st}", case["name"]);
                }
                "exit" => a.exit(&s("who")),
                "release" => {
                    let c = a.get(&s("who"));
                    assert_eq!(h.release(c) as u64, st["count"], "{}: {st}", case["name"]);
                }
                op => panic!("{op}"),
            }
        }
    }
}

#[test]
fn what_a_surface_is_shown_is_its_process_s_alone() {
    for case in cases("shown") {
        let (mut a, mut sh) = (Actors::new(), Shown::new());
        for st in case["steps"].as_array().unwrap() {
            let s = |k: &str| st[k].as_str().unwrap_or("").to_string();
            match st["op"].as_str().unwrap() {
                "show" => {
                    let (r, n) = r#ref(&s("ref"));
                    sh.show(a.get(&s("to")), r, n);
                }
                "may_see" => {
                    let (r, n) = r#ref(&s("ref"));
                    assert_eq!(
                        sh.may_see(a.get(&s("by")), r, n),
                        st["expect"],
                        "{}: {st}",
                        case["name"]
                    );
                }
                "held" => {
                    let (r, n) = r#ref(&s("ref"));
                    assert_eq!(
                        sh.held(a.get(&s("by")), r, n),
                        st["expect"],
                        "{}: {st}",
                        case["name"]
                    );
                }
                "release" => sh.release(a.get(&s("who"))),
                "done" => {
                    let (r, n) = r#ref(&s("ref"));
                    sh.done(r, n);
                }
                "exit" => a.exit(&s("who")),
                op => panic!("{op}"),
            }
        }
    }
}
