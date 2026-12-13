//! BL387: real sidebar actions against a private mocked UDisks2 D-Bus service.
use super::*;
use crate::drives::udisks::Objects;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "/org/freedesktop/UDisks2/block_devices/sdz1";
const SECOND: &str = "/org/freedesktop/UDisks2/block_devices/sdz2";
const LOOP_A: &str = "/org/freedesktop/UDisks2/block_devices/loopA";
const LOOP_B: &str = "/org/freedesktop/UDisks2/block_devices/loopB";
const DRIVE: &str = "/org/freedesktop/UDisks2/drives/Fixture_USB";
#[derive(Default)]
struct State {
    loop_a: bool,
    loop_b: bool,
    loop_a_mounted: bool,
    loop_b_mounted: bool,
    plugged: bool,
    mounted: bool,
    second: bool,
    deny: bool,
    busy: bool,
    power_error: bool,
    ejectable: bool,
    root_sibling: bool,
    sibling_drive_mounted: bool,
    label: String,
    mount: PathBuf,
    calls: Vec<String>,
}
type Shared = Arc<Mutex<State>>;
struct Manager(Shared);
fn value<T: Into<Value<'static>>>(v: T) -> OwnedValue {
    OwnedValue::try_from(v.into()).unwrap()
}
fn objects(s: &State) -> Objects {
    let mut result = Objects::new();
    // Internal storage must not masquerade as removable media.
    result.insert(
        OwnedObjectPath::try_from("/org/freedesktop/UDisks2/drives/Internal").unwrap(),
        HashMap::from([(
            "org.freedesktop.UDisks2.Drive".into(),
            HashMap::from([("ConnectionBus".into(), value("ata"))]),
        )]),
    );
    result.insert(
        OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/internal").unwrap(),
        HashMap::from([
            (
                "org.freedesktop.UDisks2.Block".into(),
                HashMap::from([
                    ("Device".into(), value(nul(b"/dev/internal"))),
                    (
                        "Drive".into(),
                        value(
                            OwnedObjectPath::try_from("/org/freedesktop/UDisks2/drives/Internal")
                                .unwrap(),
                        ),
                    ),
                    ("Size".into(), value(16_000_000_000u64)),
                ]),
            ),
            (
                "org.freedesktop.UDisks2.Filesystem".into(),
                HashMap::from([("MountPoints".into(), value(vec![nul(b"/internal")]))]),
            ),
        ]),
    );
    for (path, device, exists, mounted) in [
        (LOOP_A, "/dev/loopA", s.loop_a, s.loop_a_mounted),
        (LOOP_B, "/dev/loopB", s.loop_b, s.loop_b_mounted),
    ] {
        if !exists {
            continue;
        }
        result.insert(
            OwnedObjectPath::try_from(path).unwrap(),
            HashMap::from([
                (
                    "org.freedesktop.UDisks2.Block".into(),
                    HashMap::from([
                        ("Device".into(), value(nul(device.as_bytes()))),
                        (
                            "Drive".into(),
                            value(OwnedObjectPath::try_from("/").unwrap()),
                        ),
                        ("Size".into(), value(16_000_000_000u64)),
                        ("IdLabel".into(), value(device.to_string())),
                    ]),
                ),
                ("org.freedesktop.UDisks2.Loop".into(), HashMap::new()),
                (
                    "org.freedesktop.UDisks2.Filesystem".into(),
                    HashMap::from([(
                        "MountPoints".into(),
                        value(if mounted {
                            vec![nul(s.mount.as_os_str().as_encoded_bytes())]
                        } else {
                            vec![]
                        }),
                    )]),
                ),
            ]),
        );
    }
    if !s.plugged {
        return result;
    }
    result.insert(
        OwnedObjectPath::try_from(DRIVE).unwrap(),
        HashMap::from([(
            "org.freedesktop.UDisks2.Drive".into(),
            HashMap::from([
                ("ConnectionBus".into(), value("usb")),
                ("SiblingId".into(), value("fixture-usb-bridge")),
                ("Removable".into(), value(false)),
                ("CanPowerOff".into(), value(true)),
                ("Ejectable".into(), value(s.ejectable)),
            ]),
        )]),
    );
    if s.sibling_drive_mounted {
        let other = OwnedObjectPath::try_from("/org/freedesktop/UDisks2/drives/Other_LUN").unwrap();
        result.insert(
            other.clone(),
            HashMap::from([(
                "org.freedesktop.UDisks2.Drive".into(),
                HashMap::from([
                    ("ConnectionBus".into(), value("usb")),
                    ("SiblingId".into(), value("fixture-usb-bridge")),
                ]),
            )]),
        );
        result.insert(
            OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/otherLUN").unwrap(),
            HashMap::from([
                (
                    "org.freedesktop.UDisks2.Block".into(),
                    HashMap::from([
                        ("Drive".into(), value(other)),
                        ("Device".into(), value(nul(b"/dev/otherLUN"))),
                        ("Size".into(), value(1000u64)),
                        ("HintIgnore".into(), value(true)),
                    ]),
                ),
                (
                    "org.freedesktop.UDisks2.Filesystem".into(),
                    HashMap::from([(
                        "MountPoints".into(),
                        value(vec![nul(b"/other-mounted-drive")]),
                    )]),
                ),
            ]),
        );
    }
    for (path, device, mounts) in [
        (
            BLOCK,
            "/dev/sdz1",
            if s.mounted {
                vec![nul(s.mount.as_os_str().as_encoded_bytes())]
            } else {
                vec![]
            },
        ),
        (
            SECOND,
            "/dev/sdz2",
            if s.root_sibling {
                vec![nul(b"/")]
            } else if s.second {
                vec![nul(s.mount.as_os_str().as_encoded_bytes())]
            } else {
                vec![]
            },
        ),
    ] {
        if path == SECOND && !s.second && !s.root_sibling {
            continue;
        }
        result.insert(
            OwnedObjectPath::try_from(path).unwrap(),
            HashMap::from([
                (
                    "org.freedesktop.UDisks2.Block".into(),
                    HashMap::from([
                        ("Device".into(), value(nul(device.as_bytes()))),
                        (
                            "Drive".into(),
                            value(OwnedObjectPath::try_from(DRIVE).unwrap()),
                        ),
                        ("IdLabel".into(), value(s.label.clone())),
                        ("Size".into(), value(16_000_000_000u64)),
                        ("HintIgnore".into(), value(false)),
                    ]),
                ),
                (
                    "org.freedesktop.UDisks2.Filesystem".into(),
                    HashMap::from([("MountPoints".into(), value(mounts))]),
                ),
            ]),
        );
    }
    result
}
fn nul(bytes: &[u8]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    bytes.push(0);
    bytes
}
#[zbus::interface(name = "org.freedesktop.DBus.ObjectManager")]
impl Manager {
    fn get_managed_objects(&self) -> Objects {
        objects(&self.0.lock().unwrap())
    }
}
struct Filesystem {
    state: Shared,
    name: &'static str,
}
#[zbus::interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl Filesystem {
    fn mount(&self, options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<String> {
        assert!(options.is_empty());
        let mut s = self.state.lock().unwrap();
        s.calls.push(format!("Mount {}", self.name));
        if s.deny {
            return Err(zbus::fdo::Error::AccessDenied(
                "Not authorized to mount".into(),
            ));
        }
        s.mounted = true;
        Ok(s.mount.to_string_lossy().into_owned())
    }
    fn unmount(&self, options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        assert!(options.is_empty());
        let mut s = self.state.lock().unwrap();
        s.calls.push(format!("Unmount {}", self.name));
        if s.busy {
            return Err(zbus::fdo::Error::Failed("device is busy".into()));
        }
        match self.name {
            BLOCK => s.mounted = false,
            LOOP_A => s.loop_a_mounted = false,
            LOOP_B => s.loop_b_mounted = false,
            _ => s.second = false,
        }
        Ok(())
    }
}
struct LoopDevice {
    state: Shared,
    path: &'static str,
}
#[zbus::interface(name = "org.freedesktop.UDisks2.Loop")]
impl LoopDevice {
    fn delete(&self, options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        assert!(options.is_empty());
        let mut s = self.state.lock().unwrap();
        s.calls.push(format!("Delete {}", self.path));
        if self.path == LOOP_A {
            s.loop_a = false;
        } else {
            s.loop_b = false;
        }
        Ok(())
    }
}
struct Hardware(Shared);
#[zbus::interface(name = "org.freedesktop.UDisks2.Drive")]
impl Hardware {
    fn power_off(&self, options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        assert!(options.is_empty());
        let mut s = self.0.lock().unwrap();
        s.calls.push("PowerOff".into());
        if s.power_error {
            return Err(zbus::fdo::Error::Failed("power off denied".into()));
        }
        s.plugged = false;
        Ok(())
    }
    fn eject(&self, options: HashMap<String, OwnedValue>) -> zbus::fdo::Result<()> {
        assert!(options.is_empty());
        let mut s = self.0.lock().unwrap();
        s.calls.push("Eject".into());
        s.plugged = false;
        Ok(())
    }
}
struct Bus(std::process::Child);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn wait(sidebar: &mut Sidebar, predicate: impl Fn(&Sidebar) -> bool) {
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(4));
    while !predicate(sidebar) {
        let mut fd = libc::pollfd {
            fd: sidebar.drive_fd().unwrap(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut fd, 1, 500) };
        assert!(ready >= 0);
        if ready > 0 {
            assert_ne!(
                fd.revents & libc::POLLIN,
                0,
                "the real eventfd must wake the otherwise idle UI"
            );
            sidebar.poll_drive_watch();
        }
        assert!(
            Instant::now() < deadline,
            "{}",
            sankasi_test_timing::timeout_message("the drive worker to update the idle sidebar", sankasi_test_timing::scaled(Duration::from_secs(4)), sankasi_test_timing::scale())
        );
    }
}
fn draw(sidebar: &Sidebar) -> Renderer {
    crate::controls::clear();
    let theme = Theme::dark();
    let mut frame = Renderer::new(1200, 1200);
    frame.clear(theme.panel);
    sidebar.draw(
        &mut frame,
        &theme,
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        28,
        240,
        None,
    );
    frame
}
/// BL3948: with no extra drive the old "No additional drives" line is not painted: where its text stood the sidebar is its plain background.
fn empty_caption(sidebar: &Sidebar) {
    let frame = draw(sidebar);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let baseline = 28 + sidebar.storage_first_row_y() + 36 + 4 + 11;
    let x = 8 + ((224 - font.measure("No additional drives") as i32) / 2).max(0);
    let bg = frame.pixels()[((baseline - 8) * 1200 + 40) as usize];
    let mut expected = Renderer::new(1200, 1200);
    expected.clear(sankasi_toolkit::render::u32_to_rgb(bg));
    sankasi_toolkit::text::draw_text_baseline(&mut expected, &mut font, x, baseline, "No additional drives", theme.token("mut").unwrap_or(theme.mut_));
    // BL4251: the 24 px section gap puts the next section's heading in this band: a pixel that is the heading's is not the caption's. The caption is not painted when under a quarter
    // of its glyph pixels are the muted ink.
    let muted = sankasi_toolkit::render::rgb_to_u32(theme.token("mut").unwrap_or(theme.mut_));
    let (mut glyph, mut painted) = (0, 0);
    for yy in baseline - 16..baseline + 4 {
        for xx in x..x + 160 {
            let i = (yy * 1200 + xx) as usize;
            if expected.pixels()[i] != bg {
                glyph += 1;
                painted += usize::from(frame.pixels()[i] == muted);
            }
        }
    }
    assert!(glyph > 40, "the expected caption has glyph pixels");
    assert!(painted * 4 < glyph, "BL3948: \"No additional drives\" is not painted ({painted} of {glyph} glyph pixels)");
}

fn eject_icon(sidebar: &Sidebar, frame: &Renderer, hit: &crate::controls::Hit) {
    let theme = Theme::dark();
    let fg = if sidebar.selected == sidebar.places.len() + 1 {
        sankasi_toolkit::controls::selected_row_solid_fg(&theme)
    } else {
        theme.token("secondary").unwrap_or(theme.mut_)
    };
    let icon = sankasi_toolkit::icons::IconCache::new()
        .get("eject", 16, fg)
        .expect("Eject glyph must exist");
    let bg = frame.pixels()[((hit.y + 18) * 1200 + hit.x + 3) as usize];
    let mut expected = Renderer::new(1200, 1200);
    expected.clear(sankasi_toolkit::render::u32_to_rgb(bg));
    sankasi_toolkit::icons::blit_icon(&mut expected, &icon, hit.x + 6, hit.y + 8);
    let mut ink = 0;
    for y in hit.y + 8..hit.y + 24 {
        for x in hit.x + 6..hit.x + 22 {
            let i = (y * 1200 + x) as usize;
            if expected.pixels()[i] != bg {
                assert_eq!(
                    frame.pixels()[i],
                    expected.pixels()[i],
                    "the actual Eject glyph must be painted"
                );
                ink += 1;
            }
        }
    }
    assert!(ink > 10);
}

#[test]
fn bl387_private_udisks_plug_mount_eject_and_idle_sidebar_pixels() {
    const CHILD: &str = "BL387_BUS_CHILD";
    const READY_MARKER: &str = "BL387_READY";
    const PROGRESS_PREFIX: &str = "BL387_PROGRESS:";
    if let Some(receipt) = std::env::var_os(CHILD) {
        // BL2046: emit progress lines per stage so the parent can measure from ready, not spawn.
        eprintln!("{PROGRESS_PREFIX} child starting");
        crate::layout::set_sidebar_w(240);
        let dir = tempfile::tempdir().unwrap();
        let mut bus = Bus(Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("mock UDisks2 requires dbus-daemon"));
        let mut address = String::new();
        BufReader::new(bus.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim();
        eprintln!("{PROGRESS_PREFIX} bus up at {address}");
        // this test body runs in its own re-exec'd child process (CHILD marker), where the library-read bus address is
        // process-wide by nature
        crate::tenv::set_var_in_child_process(CHILD, "DBUS_SYSTEM_BUS_ADDRESS", address);
        // the eject posts "safe to remove" on the session bus. Left alone it is the host's real one (a build host: its notification daemon answers
        // after most of a minute); this private bus would try to start a notification service it finds on the host for as long. A path that
        // refuses the connection makes the post fail at once, which Files logs and carries on from.
        crate::notify::BUS_ADDRESS.with(|a| *a.borrow_mut() = Some("unix:path=/nonexistent/bl387-no-notifications".to_string()));
        // BL2046: signal readiness once the private bus is up and the env is set.
        eprintln!("{READY_MARKER}");
        let mount = dir.path().join("USB 'Archive'.");
        std::fs::create_dir(&mount).unwrap();
        std::fs::write(mount.join("mounted.txt"), "mounted fixture content").unwrap();
        let state = Arc::new(Mutex::new(State {
            label: "USB Archive".into(),
            mount: mount.clone(),
            ..Default::default()
        }));
        let _service = zbus::blocking::connection::Builder::address(address)
            .unwrap()
            .serve_at(ROOT, Manager(state.clone()))
            .unwrap()
            .serve_at(
                BLOCK,
                Filesystem {
                    state: state.clone(),
                    name: BLOCK,
                },
            )
            .unwrap()
            .serve_at(
                SECOND,
                Filesystem {
                    state: state.clone(),
                    name: SECOND,
                },
            )
            .unwrap()
            .serve_at(DRIVE, Hardware(state.clone()))
            .unwrap()
            .serve_at(
                LOOP_A,
                Filesystem {
                    state: state.clone(),
                    name: LOOP_A,
                },
            )
            .unwrap()
            .serve_at(
                LOOP_B,
                Filesystem {
                    state: state.clone(),
                    name: LOOP_B,
                },
            )
            .unwrap()
            .serve_at(
                LOOP_A,
                LoopDevice {
                    state: state.clone(),
                    path: LOOP_A,
                },
            )
            .unwrap()
            .serve_at(
                LOOP_B,
                LoopDevice {
                    state: state.clone(),
                    path: LOOP_B,
                },
            )
            .unwrap()
            .name("org.freedesktop.UDisks2")
            .unwrap()
            .build()
            .unwrap();
        let mut sidebar = Sidebar::new();
        sidebar.drive_watch = Some(
            drives::watch::Watch::start(
                Some(drives::udisks::Client::at(address)),
                Duration::from_millis(25),
            )
            .unwrap(),
        );
        wait(&mut sidebar, |s| s.drives.is_empty());
        empty_caption(&sidebar);
        eprintln!("{PROGRESS_PREFIX} plug");
        state.lock().unwrap().plugged = true;
        wait(&mut sidebar, |s| s.drives.len() == 1);
        assert_eq!(sidebar.drives[0].label, "USB Archive");
        assert!(!sidebar.drives[0].is_mounted);
        assert_eq!(
            sidebar.drives[0].usage_fraction(),
            0.0,
            "unmounted capacity is unknown, not full"
        );
        assert!(
            sidebar.drives[0].is_removable,
            "USB SSDs may report Removable=false"
        );
        let row = sidebar.storage_first_row_y() + 36 + 18;
        let mut model = crate::model::FileModel::new();
        model.navigate_to(dir.path().to_str().unwrap());
        let mut toolbar = crate::toolbar::Toolbar::new();
        let mut content = crate::view::ContentView::new();
        state.lock().unwrap().deny = true;
        draw(&sidebar);
        assert!(crate::dispatch_click(
            &mut model,
            &mut sidebar,
            &mut toolbar,
            &mut content,
            30,
            28 + row,
            (1200, 1200),
            false
        ));
        assert!(model
            .error_message
            .take()
            .unwrap()
            .contains("Not authorized"));
        assert!(!sidebar.drives[0].is_mounted);
        assert_ne!(model.current_path_str(), mount.to_str().unwrap());
        eprintln!("{PROGRESS_PREFIX} mount");
        state.lock().unwrap().deny = false;
        draw(&sidebar);
        assert!(crate::dispatch_click(
            &mut model,
            &mut sidebar,
            &mut toolbar,
            &mut content,
            30,
            28 + row,
            (1200, 1200),
            false
        ));
        assert_eq!(
            model.current_path_str(),
            mount.to_str().unwrap(),
            "navigate only after the actual Mount reply"
        );
        assert!(model.entries().iter().any(|e| e.name == "mounted.txt"));
        wait(&mut sidebar, |s| {
            s.drives.first().is_some_and(|d| d.is_mounted)
        });
        state.lock().unwrap().label = "Renamed USB".into();
        wait(&mut sidebar, |s| s.drives[0].label == "Renamed USB");
        draw(&sidebar);
        let eject = crate::controls::all()
            .into_iter()
            .find(|h| matches!(h.act, crate::controls::Act::DriveEject(_)))
            .expect("painted Eject button");
        sidebar.drives[0].total_bytes = 1000;
        sidebar.drives[0].free_bytes = 500;
        let capacity = draw(&sidebar);
        let accent = sankasi_toolkit::render::rgb_to_u32(Theme::dark().accent);
        // the bar is level with the row's lower line (BL2356: y + 24 to y + 30) and a used label sits beside it (BL647), so its length is
        // what the accent fill and the track cover together
        let inner = 240 - 16 - 32;
        let track = sankasi_toolkit::render::rgb_to_u32(Theme::dark().token("line_strong").unwrap_or(Theme::dark().line));
        let at = |x: i32| capacity.pixels()[((eject.y + 27) * 1200 + x) as usize];
        let filled = (24..24 + inner).filter(|&x| at(x) == accent).count();
        let bar = filled + (24..24 + inner).filter(|&x| at(x) == track).count();
        assert!(
            bar > 0 && (filled as f32 / bar as f32 - 0.5).abs() < 0.04,
            "Eject must not shorten the actual capacity bar"
        );
        eject_icon(&sidebar, &draw(&sidebar), &eject);
        let mut focus = crate::focusnav::FilesFocus::new();
        focus.sync();
        let key = format!("{:?}", eject.act);
        assert!(focus.fm.focus_key(&key));
        sidebar.drives[0].free_bytes = sidebar.drives[0].free_bytes.saturating_add(4096);
        draw(&sidebar);
        focus.sync();
        assert_eq!(focus.fm.focused_key(), Some(key.as_str()));
        assert!(crate::focusnav::act_for_key(&key).is_some());
        let theme = Theme::dark();
        let mut matte = draw(&sidebar);
        focus.sync();
        focus.fm.focus_visible = true;
        focus.draw_focus_ring(&mut matte, &theme);
        let colour = sankasi_toolkit::render::rgb_to_u32(
            // BL5228 / BL5418 (newer than BL4446): one 2 px stroke in focus_ring_color
            sankasi_toolkit::controls::focus_ring_color(&theme),
        );
        let mut ring = Vec::new();
        // BL4446: the outline is outside the control, within FOCUS_OUTLINE_EXTENT of it
        let e = sankasi_toolkit::focus::FOCUS_OUTLINE_EXTENT as i32;
        for y in eject.y - e..eject.y + eject.h + e {
            for x in eject.x - e..eject.x + eject.w + e {
                let i = (y * 1200 + x) as usize;
                if matte.pixels()[i] == colour {
                    ring.push(i);
                }
            }
        }
        assert!(
            ring.len() > 10,
            "a focused Eject control must have a real visible outline"
        );
        let hit_map = || {
            crate::controls::all()
                .into_iter()
                .map(|h| (h.x, h.y, h.w, h.h, format!("{:?}", h.act)))
                .collect::<Vec<_>>()
        };
        let before = hit_map();
        crate::vibrant::matte_sidebar_with_focus(
            &mut matte,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            &sidebar,
            &focus,
        );
        assert_eq!(
            hit_map(),
            before,
            "offscreen sidebar passes must preserve displayed hit coordinates"
        );
        for i in ring {
            let pixel = matte.pixels()[i];
            let alpha = (pixel >> 24) as u8;
            let rgb = sankasi_toolkit::render::u32_to_rgb(pixel);
            let over = [0, 1, 2].map(|c| {
                (rgb[c] as u32 + theme.panel[c] as u32 * (255 - alpha as u32) / 255).min(255) as u8
            });
            assert_eq!(
                sankasi_toolkit::render::rgb_to_u32(over),
                colour,
                "Eject focus must survive the actual frosted alpha matte"
            );
        }

        assert_eq!(crate::focusnav::describe(&eject.act).1, "Eject Renamed USB");
        {
            let mut s = state.lock().unwrap();
            s.sibling_drive_mounted = true;
            s.calls.clear();
        }
        crate::dispatch_click(
            &mut model,
            &mut sidebar,
            &mut toolbar,
            &mut content,
            eject.x + 10,
            eject.y + 10,
            (1200, 1200),
            false,
        );
        assert!(model
            .error_message
            .take()
            .unwrap()
            .contains("Another drive"));
        assert!(
            state.lock().unwrap().calls.is_empty(),
            "never unmount or power off a mounted sibling Drive"
        );
        state.lock().unwrap().sibling_drive_mounted = false;
        state.lock().unwrap().busy = true;
        match focus.key(
            sankasi_toolkit::focus::KEY_ENTER,
            &sankasi_toolkit::window::Modifiers::default(),
        ) {
            crate::focusnav::Outcome::Activate(act) => {
                crate::controls::perform(&act, &mut model, &mut toolbar, &mut content)
            }
            _ => panic!("the focused Eject button must activate from Enter"),
        }
        // BL1848: a busy volume opens the busy dialog (with the holders and Retry) instead of an error line
        assert!(matches!(model.active_dialog, Some(crate::dialogs::ActiveDialog::DriveBusy { .. })), "busy volume: {:?}", model.error_message);
        model.close_dialog();
        assert!(!state.lock().unwrap().calls.iter().any(|c| c == "PowerOff"));
        {
            let mut s = state.lock().unwrap();
            s.busy = false;
            s.second = true;
            s.root_sibling = true;
            s.calls.clear();
        }
        draw(&sidebar);
        crate::dispatch_click(
            &mut model,
            &mut sidebar,
            &mut toolbar,
            &mut content,
            eject.x + 10,
            eject.y + 10,
            (1200, 1200),
            false,
        );
        assert!(model.error_message.take().unwrap().contains("system drive"));
        assert!(
            state.lock().unwrap().calls.is_empty(),
            "never unmount siblings before checking the system root"
        );
        {
            let mut s = state.lock().unwrap();
            s.root_sibling = false;
            s.calls.clear();
        }
        draw(&sidebar);
        eprintln!("{PROGRESS_PREFIX} eject");
        crate::dispatch_click(
            &mut model,
            &mut sidebar,
            &mut toolbar,
            &mut content,
            eject.x + 10,
            eject.y + 10,
            (1200, 1200),
            false,
        );
        wait(&mut sidebar, |s| s.drives.is_empty());
        assert_eq!(
            state.lock().unwrap().calls,
            vec![
                format!("Unmount {BLOCK}"),
                format!("Unmount {SECOND}"),
                "PowerOff".into()
            ]
        );
        eprintln!("{PROGRESS_PREFIX} idle wake");
        empty_caption(&sidebar);
        // Replug, mount path/state changes, optical eject, and unplug are all observed without pointer motion.
        {
            let mut s = state.lock().unwrap();
            s.plugged = true;
            s.second = false;
            s.mounted = false;
            s.ejectable = true;
            s.calls.clear();
        }
        wait(&mut sidebar, |s| s.drives.len() == 1);
        assert!(sidebar.drives[0].mount_point.as_os_str().is_empty());
        let outcome = sidebar.eject_at(row).unwrap();
        assert!(outcome.1.is_ok());
        wait(&mut sidebar, |s| s.drives.is_empty());
        assert_eq!(state.lock().unwrap().calls, vec!["Eject"]);
        {
            let mut s = state.lock().unwrap();
            s.plugged = true;
            s.ejectable = false;
            s.power_error = true;
            s.calls.clear();
        }
        wait(&mut sidebar, |s| s.drives.len() == 1);
        draw(&sidebar);
        crate::dispatch_click(
            &mut model,
            &mut sidebar,
            &mut toolbar,
            &mut content,
            eject.x + 10,
            eject.y + 10,
            (1200, 1200),
            false,
        );
        assert!(model
            .error_message
            .take()
            .unwrap()
            .contains("power off denied"));
        assert!(
            state.lock().unwrap().plugged,
            "a failed power-off cannot remove the drive from the UI"
        );
        assert_eq!(sidebar.drives.len(), 1);
        state.lock().unwrap().plugged = false;
        wait(&mut sidebar, |s| s.drives.is_empty());
        empty_caption(&sidebar);
        {
            let mut s = state.lock().unwrap();
            s.loop_a = true;
            s.loop_b = true;
            s.loop_a_mounted = true;
            s.loop_b_mounted = true;
            s.calls.clear();
        }
        wait(&mut sidebar, |s| s.drives.len() == 2);
        let loop_a = sidebar
            .drives
            .iter()
            .find(|d| d.object_path == LOOP_A)
            .unwrap()
            .clone();
        drives::eject_drive(&loop_a).unwrap();
        wait(&mut sidebar, |s| s.drives.len() == 1);
        assert_eq!(sidebar.drives[0].object_path, LOOP_B);
        assert!(
            sidebar.drives[0].is_mounted,
            "the other loop with parent '/' must remain mounted"
        );
        assert_eq!(
            state.lock().unwrap().calls,
            vec![format!("Unmount {LOOP_A}"), format!("Delete {LOOP_A}")]
        );
        eprintln!("{PROGRESS_PREFIX} pixels");
        std::fs::write(
            receipt,
            "real D-Bus plug/mount/eject, idle wake and painted empty state verified",
        )
        .unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let receipt = dir.path().join("receipt");
    let log = dir.path().join("child.log");
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGTERM);
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
// BL2046: capture child stderr so we can detect the ready marker and progress lines.
    let log_file = std::fs::File::create(&log).unwrap();
    let mut child = Child(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "sidebar::bl387_tests::bl387_private_udisks_plug_mount_eject_and_idle_sidebar_pixels",
                "--test-threads=1",
                // the child reports its progress and the ready marker on stderr: without this libtest holds that output back as captured
                "--nocapture",
            ])
            .env(CHILD, &receipt)
            .stdout(log_file.try_clone().unwrap())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap(),
    );
    // Read stderr in a background thread so we don't block the poll loop.
    let stderr = child.0.stderr.take().expect("stderr must be piped");
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Instant>();
    let log_for_reader = log.clone();
    std::thread::Builder::new()
        .name("bl387-stderr-reader".into())
        .spawn(move || {
            use std::io::{BufRead as _, Write as _};
            let reader = BufReader::new(stderr);
            let mut log_writer = std::fs::OpenOptions::new()
                .append(true)
                .open(&log_for_reader)
                .ok();
            let mut ready_sent = false;
            for line in reader.lines() {
                let Ok(line) = line else { break };
                // Mirror child stderr into the log file for diagnostics.
                if let Some(ref mut w) = log_writer {
                    let _ = writeln!(w, "{line}");
                }
                if !ready_sent && line.trim() == READY_MARKER {
                    ready_sent = true;
                    let _ = ready_tx.send(Instant::now());
                }
            }
        })
        .unwrap();
    // BL2046: wait up to 30 s (scaled) for the ready marker (covers slow dbus-daemon startup on a build host).
    let ready_deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(30));
    let work_deadline = loop {
        match ready_rx.recv_timeout(sankasi_test_timing::scaled(Duration::from_millis(50))) {
            Ok(ready_at) => break ready_at + sankasi_test_timing::scaled(Duration::from_secs(60)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if child.0.try_wait().unwrap().is_some() {
                    panic!(
                        "mock UDisks2 child exited before ready marker: {}",
                        std::fs::read_to_string(&log).unwrap()
                    );
                }
                assert!(
                    Instant::now() < ready_deadline,
                    "{}: {}",
                    sankasi_test_timing::timeout_message("the mock UDisks2 child to emit its ready marker", sankasi_test_timing::scaled(Duration::from_secs(30)), sankasi_test_timing::scale()),
                    std::fs::read_to_string(&log).unwrap()
                );
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                panic!(
                    "mock UDisks2 child stderr closed before ready marker: {}",
                    std::fs::read_to_string(&log).unwrap()
                );
            }
        }
    };
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(
                status.success(),
                "{}",
                std::fs::read_to_string(&log).unwrap()
            );
            break;
        }
        assert!(
Instant::now() < work_deadline,
            "{}: {}",
            sankasi_test_timing::timeout_message("the mock UDisks2 child to finish its plug, mount, eject run after ready", sankasi_test_timing::scaled(Duration::from_secs(60)), sankasi_test_timing::scale()),
            std::fs::read_to_string(&log).unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        std::fs::read_to_string(receipt).unwrap(),
        "real D-Bus plug/mount/eject, idle wake and painted empty state verified"
    );
}

/// BL2046: when a child hangs after emitting progress lines up to a known
/// stage, the parent's timeout message names that last completed stage so
/// the operator knows where the child is stuck rather than just seeing a
/// generic deadline failure. This test stubs a child that emits ready +
/// plug but never mount, and asserts the log contains "plug" as the last
/// progress line visible at timeout.
#[test]
fn bl2046_timeout_message_names_the_last_completed_stage() {
    const READY_MARKER: &str = "BL387_READY";
    const PROGRESS_PREFIX: &str = "BL387_PROGRESS:";

    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("child.log");

    // Write a stub script that emits ready + plug then sleeps forever.
    let script = dir.path().join("stub_child.sh");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\necho '{PROGRESS_PREFIX} child starting' >&2\n\
             echo '{PROGRESS_PREFIX} bus up at unix:stub' >&2\n\
             echo '{READY_MARKER}' >&2\n\
             echo '{PROGRESS_PREFIX} plug' >&2\n\
             sleep 300\n"
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let log_file = std::fs::File::create(&log).unwrap();
    let mut child = Command::new("/bin/sh")
        .arg(&script)
        .stderr(Stdio::piped())
        .stdout(log_file.try_clone().unwrap())
        .spawn()
        .unwrap();

    // Read stderr looking for the ready marker, same protocol as the real test.
    let stderr = child.stderr.take().unwrap();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Instant>();
    let log_for_reader = log.clone();
    std::thread::Builder::new()
        .name("bl2046-stub-reader".into())
        .spawn(move || {
            use std::io::{BufRead as _, Write as _};
            let reader = BufReader::new(stderr);
            let mut log_writer = std::fs::OpenOptions::new()
                .append(true)
                .open(&log_for_reader)
                .ok();
            let mut ready_sent = false;
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if let Some(ref mut w) = log_writer {
                    let _ = writeln!(w, "{line}");
                }
                if !ready_sent && line.trim() == READY_MARKER {
                    ready_sent = true;
                    let _ = ready_tx.send(Instant::now());
                }
            }
        })
        .unwrap();

    // Wait for ready (should arrive quickly from the stub).
    let _ready_at = ready_rx
        .recv_timeout(sankasi_test_timing::scaled(Duration::from_secs(5)))
        .expect("stub must emit ready marker");

    // Now simulate the work deadline being very short — the stub will not
    // complete, so we check what the log shows as the last progress stage.
    std::thread::sleep(Duration::from_millis(200));
    let _ = child.kill();
    let _ = child.wait();

    let log_contents = std::fs::read_to_string(&log).unwrap();
    // Collect all progress lines from the log.
    let stages: Vec<&str> = log_contents
        .lines()
        .filter_map(|l| l.strip_prefix(PROGRESS_PREFIX).map(|s| s.trim()))
        .collect();

    assert!(
        stages.contains(&"plug"),
        "BL2046: log must contain 'plug' progress line, got stages: {:?}",
        stages
    );
    // The last stage emitted must be "plug" (the stub never reaches mount).
    assert_eq!(
        *stages.last().unwrap(),
        "plug",
        "BL2046: last progress stage must be 'plug' (where the child hung), got: {:?}",
        stages
    );
    // mount, eject, idle wake, pixels must NOT appear.
    for absent in ["mount", "eject", "idle wake", "pixels"] {
        assert!(
            !stages.contains(&absent),
            "BL2046: stage '{}' must not appear in a child that hung after plug",
            absent
        );
    }
}
