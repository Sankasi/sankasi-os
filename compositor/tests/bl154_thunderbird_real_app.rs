//! BL154: real Thunderbird starts its account wizard and paints through Sankasi.
//! Explicit opt-in: `--test bl154_thunderbird_real_app -- --ignored`.
//! THUNDERBIRD_BIN / THUNDERBIRD_LIBRARY_PATH allow an extracted Debian package.
//! No existing profile, mail account, desktop session or network is required.
#![cfg(feature = "wayland")]

use sankasi_compositor::{
    backend::Presented,
    shell,
    state::{CompositorState, OutputConfig, Rect, WindowId},
    wayland_socket::WaylandSocket,
};
use serde_json::{json, Value};
use std::os::unix::{fs::PermissionsExt, process::CommandExt};
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const TEXT: &str = "Sankasi BL154 Wizard Render";
const DISCOVER: &str = r#"
const services = typeof Services !== 'undefined' ? Services : window.Services;
const windows = [...services.wm.getEnumerator(null)];
function roots(root) {
  const out = [root];
  for (const e of root.querySelectorAll('*')) {
    if (e.shadowRoot) out.push(...roots(e.shadowRoot));
    if (['iframe', 'browser'].includes(e.localName)) {
      try { if (e.contentDocument) out.push(...roots(e.contentDocument)); } catch (_) {}
    }
  }
  return out;
}
function visible(e) {
  if (!e || e.disabled) return false;
  const r = e.getBoundingClientRect();
  return r.width > 60 && r.height > 12 && (!e.checkVisibility || e.checkVisibility());
}
for (const w of windows) {
  for (const root of roots(w.document)) {
    const name = root.querySelector('input#realNameInput, input#realname, input#realName');
    const email = root.querySelector('input#emailInput, input#email, input[type=email]');
    if (!visible(name) || !visible(email)) continue;
    const doc = name.ownerDocument;
    const wizard = !!name.closest('email-auto-form, account-hub-email') || /account(setup|creation)/i.test(doc.documentURI);
    if (!wizard) continue;
    const r = name.getBoundingClientRect();
    return { wizard, url: doc.documentURI, name, email, nameId: name.id, emailId: email.id,
      value: name.value, dpr: doc.defaultView.devicePixelRatio,
      rect: { x:r.x, y:r.y, w:r.width, h:r.height } };
  }
}
return null;
"#;

// bind_with_output also sets WAYLAND_DISPLAY; restore the caller's environment.
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Environment {
    fn capture() -> Self {
        Self(
            ["XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "WAYLAND_DISPLAY"]
                .into_iter()
                .map(|key| (key, sankasi_env::var_os(key)))
                .collect(),
        )
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

struct App(Child);
impl Drop for App {
    fn drop(&mut self) {
        // This group was created solely for this test's Thunderbird instance.
        if self.0.try_wait().ok().flatten().is_some() {
            return;
        }
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGKILL);
        }
        let _ = self.0.wait();
    }
}

struct Harness {
    socket: WaylandSocket,
    state: CompositorState,
    app: App,
    log: PathBuf,
}
impl Harness {
    fn pump(&mut self) {
        self.socket
            .poll_clients(&mut self.state)
            .expect("dispatch real Thunderbird client");
        self.socket.apply_maximize_toggles(&mut self.state);
        self.socket
            .send_frame_callbacks(Some(Presented::now(0)), &[]);
        if let Some(status) = self.app.0.try_wait().unwrap() {
            panic!(
                "Thunderbird exited {status}: {}",
                std::fs::read_to_string(&self.log).unwrap_or_default()
            );
        }
    }
    fn window(&self) -> Option<WindowId> {
        self.state
            .windows
            .values()
            .find(|w| {
                (w.app_id.to_lowercase().contains("thunderbird")
                    || w.title.to_lowercase().contains("thunderbird"))
                    && w.client_pixels
                        .as_ref()
                        .is_some_and(|b| !b.pixels.is_empty())
            })
            .map(|w| w.id)
    }
    fn snapshot(&mut self, id: WindowId) -> Snapshot {
        self.state.motion.active.clear();
        self.state.motion.ghosts.clear();
        let w = &self.state.windows[&id];
        let cb = w
            .client_pixels
            .as_ref()
            .expect("Thunderbird committed real client pixels");
        assert_eq!(cb.pixels.len(), (cb.width * cb.height * 4) as usize);
        let snapshot = Snapshot {
            seq: w.client_seq,
            raw: cb.pixels.clone(),
            size: (cb.width, cb.height),
            geometry: w.geometry,
            logical: w
                .client_dest
                .unwrap_or((cb.width / cb.scale.max(1), cb.height / cb.scale.max(1))),
            frame: Vec::new(),
        };
        Snapshot {
            frame: shell::capture_screenshot(&self.state)
                .expect("capture Thunderbird through compositor"),
            ..snapshot
        }
    }
}

struct Snapshot {
    seq: u64,
    raw: Vec<u8>,
    size: (u32, u32),
    geometry: Rect,
    logical: (u32, u32),
    frame: Vec<u8>,
}

// Marionette framing is documented at https://firefox-source-docs.mozilla.org/remote/marionette/Protocol.html.
fn take_packet(bytes: &mut Vec<u8>) -> Option<Value> {
    let colon = bytes.iter().position(|b| *b == b':')?;
    let count: usize = std::str::from_utf8(&bytes[..colon])
        .unwrap()
        .parse()
        .expect("numeric Marionette packet length");
    assert!(
        count < 16 * 1024 * 1024,
        "unexpectedly large Marionette packet"
    );
    let end = colon + 1 + count;
    if bytes.len() < end {
        return None;
    }
    let value = serde_json::from_slice(&bytes[colon + 1..end]).expect("Marionette JSON");
    bytes.drain(..end);
    Some(value)
}
struct Marionette {
    tcp: TcpStream,
    bytes: Vec<u8>,
    next: u32,
}
impl Marionette {
    fn receive(&mut self, harness: &mut Harness) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            harness.pump();
            if let Some(value) = take_packet(&mut self.bytes) {
                return value;
            }
            let mut buffer = [0u8; 16384];
            match self.tcp.read(&mut buffer) {
                Ok(0) => panic!(
                    "Marionette closed: {}",
                    std::fs::read_to_string(&harness.log).unwrap_or_default()
                ),
                Ok(n) => self.bytes.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => panic!("Marionette read: {e}"),
            }
            assert!(
                Instant::now() < deadline,
                "Marionette response timeout; log {}",
                harness.log.display()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn command(&mut self, harness: &mut Harness, command: &str, params: Value) -> Value {
        self.next += 1;
        let packet = serde_json::to_vec(&json!([0, self.next, command, params])).unwrap();
        let mut wire = format!("{}:", packet.len()).into_bytes();
        wire.extend(packet);
        self.tcp.set_nonblocking(false).unwrap();
        self.tcp
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        self.tcp.write_all(&wire).expect("write Marionette command");
        self.tcp.set_nonblocking(true).unwrap();
        let response = self.receive(harness);
        assert_eq!(response[0], 1, "response type");
        assert_eq!(response[1], self.next, "response must match this command");
        assert!(response[2].is_null(), "{command}: {}", response[2]);
        response[3].clone()
    }
    fn wizard(&mut self, harness: &mut Harness) -> Value {
        self.command(
            harness,
            "WebDriver:ExecuteScript",
            json!({"script":DISCOVER,"args":[],"newSandbox":true,"sandbox":null}),
        )["value"]
            .clone()
    }
}

fn bin() -> PathBuf {
    if let Some(path) = std::env::var_os("THUNDERBIRD_BIN") {
        return path.into();
    }
    std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|p| p.join("thunderbird")).find(|p| p.is_file())
        .expect("real Thunderbird is required; install it or set THUNDERBIRD_BIN (never a synthetic client)")
}
fn element(value: &Value) -> &str {
    value
        .get("element-6066-11e4-a52e-4f735466cecf")
        .and_then(Value::as_str)
        .expect("account wizard must expose a real WebDriver input element")
}
fn changed(a: &[u8], b: &[u8], size: (u32, u32), roi: Rect) -> usize {
    assert_eq!(a.len(), b.len());
    let mut n = 0;
    for y in roi.y.max(0) as u32..(roi.y + roi.height as i32).clamp(0, size.1 as i32) as u32 {
        for x in roi.x.max(0) as u32..(roi.x + roi.width as i32).clamp(0, size.0 as i32) as u32 {
            let i = ((y * size.0 + x) * 4) as usize;
            n += usize::from(a[i..i + 3] != b[i..i + 3]);
        }
    }
    n
}
fn field_rect(wizard: &Value, size: (u32, u32)) -> Rect {
    let r = &wizard["rect"];
    let d = wizard["dpr"].as_f64().unwrap();
    let x = (r["x"].as_f64().unwrap() * d).floor() as i32 - 48;
    let y = (r["y"].as_f64().unwrap() * d).floor() as i32 - 48;
    Rect {
        x: x.max(0),
        y: y.max(0),
        width: ((r["w"].as_f64().unwrap() * d).ceil() as u32 + 96)
            .min(size.0.saturating_sub(x.max(0) as u32)),
        height: ((r["h"].as_f64().unwrap() * d).ceil() as u32 + 96)
            .min(size.1.saturating_sub(y.max(0) as u32)),
    }
}
fn wait_paint(h: &mut Harness, id: WindowId, before: &Snapshot, roi: Rect) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        h.pump();
        let w = &h.state.windows[&id];
        let cb = w.client_pixels.as_ref().unwrap();
        if w.client_seq > before.seq
            && (cb.width, cb.height) == before.size
            && changed(&before.raw, &cb.pixels, before.size, roi) >= 200
        {
            return h.snapshot(id);
        }
        if Instant::now() >= deadline {
            let seq = w.client_seq;
            let size = (cb.width, cb.height);
            let all = if size == before.size {
                changed(
                    &before.raw,
                    &cb.pixels,
                    size,
                    Rect {
                        x: 0,
                        y: 0,
                        width: size.0,
                        height: size.1,
                    },
                )
            } else {
                0
            };
            let local = if size == before.size {
                changed(&before.raw, &cb.pixels, size, roi)
            } else {
                0
            };
            let snapshot = h.snapshot(id);
            save(
                &h.log.with_file_name("paint-timeout.png"),
                &snapshot,
                (1600, 1000),
            );
            panic!("wizard repaint timeout: seq {} -> {}, size {:?} -> {:?}, roi {:?}, changed all={all} local={local}; log {}",before.seq,seq,before.size,size,roi,h.log.display());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn save(path: &Path, snapshot: &Snapshot, output: (u32, u32)) {
    image::save_buffer(
        path,
        &snapshot.frame,
        output.0,
        output.1,
        image::ColorType::Rgba8,
    )
    .unwrap();
}

#[test]
#[ignore = "requires real Thunderbird; run explicitly with --ignored; missing client is a failure"]
fn bl154_thunderbird_account_wizard_maps_and_repaints_in_compositor() {
    let _environment = Environment::capture();
    let executable = bin();
    assert!(
        executable.is_file(),
        "missing Thunderbird {}",
        executable.display()
    );
    let evidence = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bl154-thunderbird");
    std::fs::create_dir_all(&evidence).unwrap();
    let workspace = tempfile::tempdir_in(&evidence).unwrap();
    let rt = workspace.path().join("runtime");
    let profile = workspace.path().join("profile");
    std::fs::create_dir_all(&rt).unwrap();
    std::fs::set_permissions(&rt, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(
        profile.join("user.js"),
        r#"
user_pref("marionette.port", 0);
user_pref("mail.shell.checkDefaultClient", false);
user_pref("mailnews.start_page.enabled", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("app.update.auto", false);
user_pref("gfx.webrender.software", true);
"#,
    )
    .unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig {
        name: "BL154".into(),
        physical_size: (1600, 1000),
        scale: 1.0,
        ..Default::default()
    };
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let log = evidence.join("thunderbird.log");
    let mut command = Command::new(&executable);
    command
        .args(["--no-remote", "--new-instance", "--profile"])
        .arg(&profile)
        .args(["--offline", "--marionette"])
        .env("WAYLAND_DISPLAY", socket.socket_path())
        .env("XDG_RUNTIME_DIR", &rt)
        .env("GDK_BACKEND", "wayland")
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("MOZ_REMOTE_ALLOW_SYSTEM_ACCESS", "1")
        .env("MOZ_CRASHREPORTER_DISABLE", "1")
        .env("XDG_CONFIG_HOME", workspace.path().join("config"))
        .env("XDG_CACHE_HOME", workspace.path().join("cache"))
        .env("XDG_DATA_HOME", workspace.path().join("data"))
        .env_remove("DISPLAY")
        .env("LANG", "C.UTF-8")
        .stdout(std::fs::File::create(&log).unwrap())
        .stderr(Stdio::from(
            std::fs::OpenOptions::new().append(true).open(&log).unwrap(),
        ))
        .process_group(0);
    if let Some(path) = std::env::var_os("THUNDERBIRD_LIBRARY_PATH") {
        command.env("LD_LIBRARY_PATH", path);
    }
    let app = App(command.spawn().expect("launch actual Thunderbird"));
    let mut h = Harness {
        socket,
        state: CompositorState::new(output.clone()),
        app,
        log,
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    // Port 0 lets Thunderbird bind its own free port atomically. Read only
    // this private process's log, rather than racing another local session.
    let tcp = loop {
        h.pump();
        let log = std::fs::read_to_string(&h.log).unwrap_or_default();
        let port = log.lines().find_map(|line| {
            line.split("Listening on port ")
                .nth(1)
                .and_then(|value| value.trim().parse::<u16>().ok())
        });
        if let Some(port) = port {
            if let Ok(t) = TcpStream::connect_timeout(
                &format!("127.0.0.1:{port}").parse().unwrap(),
                Duration::from_millis(100),
            ) {
                break t;
            }
        }
        assert!(
            Instant::now() < deadline,
            "Thunderbird did not start Marionette: {log}"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    tcp.set_nonblocking(true).unwrap();
    let mut m = Marionette {
        tcp,
        bytes: Vec::new(),
        next: 0,
    };
    let hello = m.receive(&mut h);
    assert_eq!(hello["applicationType"], "gecko");
    let session = m.command(&mut h, "WebDriver:NewSession", json!({"capabilities":{}}));
    std::fs::write(
        evidence.join("session.json"),
        serde_json::to_vec_pretty(&session).unwrap(),
    )
    .unwrap();
    let used_profile = session["capabilities"]["moz:profile"]
        .as_str()
        .expect("Marionette profile identity");
    assert_eq!(
        Path::new(used_profile).canonicalize().unwrap(),
        profile.canonicalize().unwrap(),
        "automation must belong to this test's isolated Thunderbird profile"
    );
    m.command(&mut h, "Marionette:SetContext", json!({"value":"chrome"}));
    let wizard = loop {
        let found = m.wizard(&mut h);
        if found["wizard"] == true && h.window().is_some() {
            break found;
        }
        if Instant::now() >= deadline {
            let diagnostic=m.command(&mut h,"WebDriver:ExecuteScript",json!({"script":r#"
const services = typeof Services !== 'undefined' ? Services : window.Services;
function scan(root) {
 const out=[...root.querySelectorAll('input,button,dialog')].map(e=>({tag:e.localName,id:e.id,type:e.type,text:(e.textContent||'').trim().slice(0,120),rect:JSON.stringify(e.getBoundingClientRect()),hidden:e.hidden}));
 for (const el of root.querySelectorAll('*')) if(el.shadowRoot) out.push(...scan(el.shadowRoot));
 return out;
}
return [...services.wm.getEnumerator(null)].map(w=>({url:w.document.documentURI,title:w.document.title,body:(w.document.body?.innerText||'').slice(0,2000),elements:scan(w.document)}));
"#,"args":[],"newSandbox":true,"sandbox":null}));
            std::fs::write(
                evidence.join("startup-dom.json"),
                serde_json::to_vec_pretty(&diagnostic).unwrap(),
            )
            .unwrap();
            let windows:Vec<_>=h.state.windows.values().map(|w| json!({"id":w.id.0,"app":w.app_id,"title":w.title,"geometry":[w.geometry.x,w.geometry.y,w.geometry.width,w.geometry.height],"buffer":w.client_pixels.as_ref().map(|b|(b.width,b.height,b.pixels.len())),"seq":w.client_seq})).collect();
            std::fs::write(
                evidence.join("startup-windows.json"),
                serde_json::to_vec_pretty(&windows).unwrap(),
            )
            .unwrap();
            if let Some(id) = h.window() {
                let image = h.snapshot(id);
                save(&evidence.join("startup.png"), &image, output.physical_size);
            }
            panic!(
                "fresh Thunderbird did not expose its visible account wizard; evidence {}",
                evidence.display()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    std::fs::write(
        evidence.join("wizard.json"),
        serde_json::to_vec_pretty(&wizard).unwrap(),
    )
    .unwrap();
    let id = h.window().unwrap();
    let input = element(&wizard["name"]).to_string();
    m.command(&mut h, "WebDriver:ElementClear", json!({"id":input}));
    assert_eq!(m.wizard(&mut h)["value"], "");
    let before = h.snapshot(id);
    save(
        &evidence.join("wizard-before.png"),
        &before,
        output.physical_size,
    );
    assert!(before.geometry.width >= 600 && before.geometry.height >= 400);
    let roi = field_rect(&wizard, before.size);
    assert!(roi.width >= 60 && roi.height >= 12);
    m.command(
        &mut h,
        "WebDriver:ElementSendKeys",
        json!({"id":input,"text":TEXT}),
    );
    assert_eq!(
        m.wizard(&mut h)["value"],
        TEXT,
        "the account name must really change"
    );
    let typed = wait_paint(&mut h, id, &before, roi);
    save(
        &evidence.join("wizard-typed.png"),
        &typed,
        output.physical_size,
    );
    m.command(&mut h, "WebDriver:ElementClear", json!({"id":input}));
    assert_eq!(m.wizard(&mut h)["value"], "");
    let cleared = wait_paint(&mut h, id, &typed, roi);
    assert_eq!(
        before.geometry, typed.geometry,
        "typing must not merely move the app window"
    );
    let frame_roi = Rect {
        x: typed.geometry.x + (roi.x as i64 * typed.logical.0 as i64 / typed.size.0 as i64) as i32,
        y: typed.geometry.y + (roi.y as i64 * typed.logical.1 as i64 / typed.size.1 as i64) as i32,
        width: roi.width * typed.logical.0 / typed.size.0,
        height: roi.height * typed.logical.1 / typed.size.1,
    };
    assert!(
        changed(&before.frame, &typed.frame, output.physical_size, frame_roi) >= 200,
        "typed account name must reach the compositor's rendered field region"
    );
    assert!(
        changed(
            &typed.frame,
            &cleared.frame,
            output.physical_size,
            frame_roi
        ) >= 200,
        "account wizard edits must reach the compositor's rendered field region"
    );
    save(
        &evidence.join("wizard-before.png"),
        &before,
        output.physical_size,
    );
    save(
        &evidence.join("wizard-typed.png"),
        &typed,
        output.physical_size,
    );
    save(
        &evidence.join("wizard-cleared.png"),
        &cleared,
        output.physical_size,
    );
    let proof = json!({
        "before_seq": before.seq, "typed_seq": typed.seq, "cleared_seq": cleared.seq,
        "typed_client_pixels_changed": changed(&before.raw,&typed.raw,before.size,roi),
        "cleared_client_pixels_changed": changed(&typed.raw,&cleared.raw,typed.size,roi),
        "typed_composed_pixels_changed": changed(&before.frame,&typed.frame,output.physical_size,frame_roi),
        "cleared_composed_pixels_changed": changed(&typed.frame,&cleared.frame,output.physical_size,frame_roi)
    });
    std::fs::write(
        evidence.join("proof.json"),
        serde_json::to_vec_pretty(&proof).unwrap(),
    )
    .unwrap();
    eprintln!(
        "BL154 real Thunderbird wizard evidence: {}",
        evidence.display()
    );
}

#[test]
fn bl154_marionette_packets_can_arrive_split_or_coalesced() {
    let mut bytes = b"7:{\"a\":".to_vec();
    assert!(take_packet(&mut bytes).is_none());
    bytes.extend_from_slice(b"1}7:{\"b\":2}");
    assert_eq!(take_packet(&mut bytes), Some(json!({"a":1})));
    assert_eq!(take_packet(&mut bytes), Some(json!({"b":2})));
    assert!(bytes.is_empty());
}
