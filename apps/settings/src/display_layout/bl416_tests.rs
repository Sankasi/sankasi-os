use super::*;
use crate::wlr_outputs::{OutputSettings, OutputTransaction};
use std::{
    os::unix::net::UnixStream,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
};
use wayland_protocols_wlr::output_management::v1::server::{
    zwlr_output_configuration_head_v1::{self as config_head, ZwlrOutputConfigurationHeadV1},
    zwlr_output_configuration_v1::{self as config, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self as head, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self as manager, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self as mode, ZwlrOutputModeV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};
#[derive(Clone)]
struct Shared {
    heads: Arc<Mutex<Vec<OutputSettings>>>,
    reject: Arc<AtomicBool>,
    applies: Arc<Mutex<usize>>,
}
struct Server(Shared);
impl GlobalDispatch<ZwlrOutputManagerV1, ()> for Server {
    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        client: &Client,
        new: New<ZwlrOutputManagerV1>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(new, ());
        for (index, setting) in state.0.heads.lock().unwrap().iter().enumerate() {
            let head = client
                .create_resource::<ZwlrOutputHeadV1, usize, Self>(dh, 4, index)
                .unwrap();
            let mode = client
                .create_resource::<ZwlrOutputModeV1, (), Self>(dh, 4, ())
                .unwrap();
            manager.head(&head);
            head.name(setting.name.clone());
            head.enabled(1);
            head.position(setting.position.0, setting.position.1);
            head.scale(setting.scale);
            head.mode(&mode);
            mode.size(setting.width, setting.height);
            mode.refresh(setting.refresh_mhz);
            head.current_mode(&mode);
        }
        manager.done(17);
    }
}
impl Dispatch<ZwlrOutputManagerV1, ()> for Server {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrOutputManagerV1,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let manager::Request::CreateConfiguration { id, .. } = request {
            init.init(
                id,
                Arc::new(Mutex::new(state.0.heads.lock().unwrap().clone())),
            );
        }
    }
}
type Draft = Arc<Mutex<Vec<OutputSettings>>>;
impl Dispatch<ZwlrOutputConfigurationV1, Draft> for Server {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &ZwlrOutputConfigurationV1,
        request: config::Request,
        data: &Draft,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            config::Request::EnableHead { id, head } => {
                init.init(id, (*head.data::<usize>().unwrap(), data.clone()));
            }
            config::Request::Apply => {
                *state.0.applies.lock().unwrap() += 1;
                if state.0.reject.load(Ordering::SeqCst) {
                    resource.failed();
                } else {
                    *state.0.heads.lock().unwrap() = data.lock().unwrap().clone();
                    resource.succeeded();
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<ZwlrOutputConfigurationHeadV1, (usize, Draft)> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwlrOutputConfigurationHeadV1,
        request: config_head::Request,
        data: &(usize, Draft),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let mut heads = data.1.lock().unwrap();
        let setting = &mut heads[data.0];
        match request {
            config_head::Request::SetCustomMode {
                width,
                height,
                refresh,
            } => {
                setting.width = width;
                setting.height = height;
                setting.refresh_mhz = refresh;
            }
            config_head::Request::SetScale { scale } => setting.scale = scale,
            config_head::Request::SetPosition { x, y } => setting.position = (x, y),
            _ => {}
        }
    }
}
impl Dispatch<ZwlrOutputHeadV1, usize> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwlrOutputHeadV1,
        _: head::Request,
        _: &usize,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
impl Dispatch<ZwlrOutputModeV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwlrOutputModeV1,
        _: mode::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
struct Wire(wayland_client::Connection);
impl Backend for Wire {
    fn settings(&self) -> Result<Vec<OutputSettings>, String> {
        Ok(OutputTransaction::from_connection(self.0.clone())?.settings())
    }
    fn apply_settings(&self, settings: &[OutputSettings]) -> Result<(), String> {
        OutputTransaction::from_connection(self.0.clone())?.apply_settings(settings)
    }
    fn positions(&self) -> Result<Positions, String> {
        Ok(self
            .settings()?
            .iter()
            .map(|s| (s.name.clone(), s.position.0, s.position.1))
            .collect())
    }
    fn apply(&self, positions: &[(String, i32, i32)]) -> Result<(), String> {
        OutputTransaction::from_connection(self.0.clone())?.apply_positions(positions)
    }
}
struct Fixture {
    shared: Shared,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl Fixture {
    fn new() -> Self {
        let heads = vec![
            OutputSettings {
                name: "DP-1".into(),
                width: 2560,
                height: 1440,
                refresh_mhz: 144000,
                scale: 1.25,
                position: (0, 0),
            },
            OutputSettings {
                name: "HDMI-2".into(),
                width: 1920,
                height: 1080,
                refresh_mhz: 59940,
                scale: 1.0,
                position: (2048, 0),
            },
        ];
        let shared = Shared {
            heads: Arc::new(Mutex::new(heads)),
            reject: Arc::new(AtomicBool::new(false)),
            applies: Arc::new(Mutex::new(0)),
        };
        let (server, client) = UnixStream::pair().unwrap();
        let mut display = Display::<Server>::new().unwrap();
        let mut dh = display.handle();
        dh.create_global::<Server, ZwlrOutputManagerV1, ()>(4, ());
        dh.insert_client(server, Arc::new(())).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let state = shared.clone();
        let thread = std::thread::spawn(move || {
            let mut state = Server(state);
            while !stopped.load(Ordering::SeqCst) {
                display.dispatch_clients(&mut state).unwrap();
                display.flush_clients().unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        BACKEND.with(|b| {
            *b.borrow_mut() = Box::new(Wire(
                wayland_client::Connection::from_socket(client).unwrap(),
            ))
        });
        PENDING.with(|p| *p.borrow_mut() = None);
        ERROR.with(|p| *p.borrow_mut() = None);
        write(
            &crate::desktop_config::config_path_for_layout(),
            &serde_json::json!({"wallpaper":"old","untouched":{"yes":true}}),
        )
        .unwrap();
        Self {
            shared,
            stop,
            thread: Some(thread),
        }
    }
    fn heads(&self) -> Vec<OutputSettings> {
        self.shared.heads.lock().unwrap().clone()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = revert();
        BACKEND.with(|b| *b.borrow_mut() = Box::new(Wayland::default()));
        self.stop.store(true, Ordering::SeqCst);
        self.thread.take().unwrap().join().unwrap();
    }
}

#[test]
fn bl416_real_settings_protocol_changes_selected_output_then_times_out_and_restores_policy() {
    let fixture = Fixture::new();
    let original = fixture.heads();
    begin(Edit::Output("HDMI-2".into(), ModeEdit::Scale(1.5))).unwrap();
    assert!(pending());
    assert_eq!(remaining(), 15);
    assert_eq!(fixture.heads()[0], original[0]);
    assert_eq!(fixture.heads()[1].scale, 1.5);
    assert_eq!(
        fixture.heads()[1].refresh_mhz,
        59940,
        "scale changes preserve exact fractional refresh"
    );
    let path = crate::desktop_config::config_path_for_layout();
    let mut saved = read(&path).unwrap();
    assert_eq!(saved["output_scales"]["HDMI-2"], 1.5);
    saved["wallpaper"] = serde_json::json!("new");
    write(&path, &saved).unwrap();
    let deadline = PENDING.with(|p| p.borrow().as_ref().unwrap().deadline);
    assert!(!tick(deadline - Duration::from_millis(1)));
    assert!(pending());
    assert!(tick(deadline));
    assert!(!pending());
    assert_eq!(fixture.heads(), original);
    let saved = read(&path).unwrap();
    assert_eq!(saved["wallpaper"], "new");
    assert!(saved.get("output_scales").is_none());
    assert_eq!(saved["untouched"]["yes"], true);
}

#[test]
fn bl416_real_settings_mode_and_refresh_keep_explicit_revert_and_rejection() {
    let fixture = Fixture::new();
    let original = fixture.heads();
    begin(Edit::Output(
        "HDMI-2".into(),
        ModeEdit::Resolution(1600, 900),
    ))
    .unwrap();
    assert_eq!(
        (fixture.heads()[1].width, fixture.heads()[1].height),
        (1600, 900)
    );
    let mut frame = sankasi_toolkit::render::Renderer::new(800, 600);
    frame.clear([0, 0, 0]);
    draw(
        &mut frame,
        &sankasi_ui::theme::Theme::dark(),
        &mut sankasi_toolkit::text::FontCache::new(13.0),
    );
    assert!(crate::panels::hits::centre_of(&crate::panels::hits::Act::DisplayKeep).is_some());
    assert!(crate::panels::hits::centre_of(&crate::panels::hits::Act::DisplayRevert).is_some());
    assert!(
        frame.pixels().iter().any(|p| *p & 0x00ffffff != 0),
        "confirmation must actually paint"
    );
    let rgb: Vec<u8> = frame
        .pixels()
        .iter()
        .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
        .collect();
    image::save_buffer(
        std::env::temp_dir().join("bl416-confirmation-dev.png"),
        &rgb,
        800,
        600,
        image::ColorType::Rgb8,
    )
    .unwrap();
    keep().unwrap();
    assert!(!pending());
    assert!(!tick(Instant::now() + Duration::from_secs(16)));
    assert_eq!(fixture.heads()[0], original[0]);
    assert_eq!(fixture.heads()[1].width, 1600);
    let kept = fixture.heads();
    begin(Edit::Output("HDMI-2".into(), ModeEdit::Refresh(120))).unwrap();
    assert_eq!(fixture.heads()[1].refresh_mhz, 120000);
    key(1);
    assert!(!pending());
    assert_eq!(fixture.heads(), kept);
    fixture.shared.reject.store(true, Ordering::SeqCst);
    let before = read(&crate::desktop_config::config_path_for_layout()).unwrap();
    assert!(begin(Edit::Output("HDMI-2".into(), ModeEdit::Scale(2.0))).is_err());
    assert!(!pending());
    assert_eq!(fixture.heads(), kept);
    assert_eq!(
        read(&crate::desktop_config::config_path_for_layout()).unwrap(),
        before
    );
    assert!(error().is_some());
    fixture.shared.reject.store(false, Ordering::SeqCst);
}

#[test]
fn bl416_rejected_keep_preserves_timeout_and_invalid_edits_do_not_apply() {
    let fixture = Fixture::new();
    let original = fixture.heads();
    assert!(begin(Edit::Output("HDMI-2".into(), ModeEdit::Scale(f64::NAN))).is_err());
    assert!(begin(Edit::Output("missing".into(), ModeEdit::Scale(1.5))).is_err());
    assert_eq!(*fixture.shared.applies.lock().unwrap(), 0);
    begin(Edit::Output("HDMI-2".into(), ModeEdit::Scale(2.0))).unwrap();
    assert!(
        error().is_none(),
        "an accepted preview clears an earlier validation error"
    );
    let deadline = PENDING.with(|p| p.borrow().as_ref().unwrap().deadline);
    assert!(begin(Edit::Output("DP-1".into(), ModeEdit::Refresh(60))).is_err());
    assert_eq!(
        PENDING.with(|p| p.borrow().as_ref().unwrap().deadline),
        deadline
    );
    fixture.shared.reject.store(true, Ordering::SeqCst);
    assert!(keep().is_err());
    assert!(pending());
    fixture.shared.reject.store(false, Ordering::SeqCst);
    assert!(tick(deadline));
    assert_eq!(fixture.heads(), original);
    assert!(!pending());
}

#[test]
fn bl416_display_controls_use_selected_connector_and_its_own_modes_through_the_wire() {
    use crate::panels::{
        hits::{self, Act},
        Panel,
    };
    let fixture = Fixture::new();
    let original = fixture.heads();
    let runtime = tempfile::tempdir().unwrap();
    std::fs::create_dir(runtime.path().join("sankasi")).unwrap();
    std::fs::write(runtime.path().join("sankasi/outputs.json"),r#"{"outputs":[
        {"name":"DP-1","physical_w":2560,"physical_h":1440,"refresh_hz":144,"scale":1.25,"primary":true},
        {"name":"HDMI-2","physical_w":1920,"physical_h":1080,"refresh_hz":60,"scale":1.0,"primary":false,
         "modes":[{"w":1920,"h":1080,"hz":59.94},{"w":1600,"h":900,"hz":75},{"w":1600,"h":900,"hz":120}]}]}"#).unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    let mut frame = sankasi_toolkit::render::Renderer::new(1040, 1200);
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    hits::clear();
    Panel::Display.draw(&mut frame, &theme, &mut font, 260, 16, 760);
    crate::panels::ARRANGE.with(|a| a.borrow_mut().sel = 1);
    hits::clear();
    Panel::Display.draw(&mut frame, &theme, &mut font, 260, 16, 760);
    assert_eq!(
        crate::panels::selected_display_output().as_deref(),
        Some("HDMI-2")
    );
    hits::perform(&Act::Resolution).unwrap();
    assert_eq!(
        (
            fixture.heads()[1].width,
            fixture.heads()[1].height,
            fixture.heads()[1].refresh_mhz
        ),
        (1600, 900, 75000)
    );
    assert_eq!(fixture.heads()[0], original[0]);
    assert!(pending());
    keep().unwrap();
    hits::perform(&Act::RefreshCycle("HDMI-2".into())).unwrap();
    assert_eq!(fixture.heads()[1].refresh_mhz, 120000);
    keep().unwrap();
    // The selected monitor's Scale row goes through SettingsState's actual hit path.
    let mut state = crate::state::SettingsState::new();
    state.set_active_panel(
        crate::PANELS
            .iter()
            .position(|p| matches!(p, Panel::Display))
            .unwrap(),
    );
    hits::clear();
    Panel::Display.draw(&mut frame, &theme, &mut font, 260, 16, 760);
    // HDMI-2 runs 1600 x 900 here (the mode edit above): its first card is the smallest desktop of that panel, 1333 x 750
    let first = hits::all().into_iter().find_map(|h| match h.act { Act::LooksLike(n, w, hh) if n == "HDMI-2" => Some((w, hh)), _ => None })
        .expect("the selected secondary draws its Looks like cards");
    let (x, y) = hits::centre_of(&Act::LooksLike("HDMI-2".into(), first.0, first.1)).unwrap();
    assert!(
        hits::at(x, y) == Some(Act::LooksLike("HDMI-2".into(), first.0, first.1)),
        "the visible card must own its hit, without interception by an earlier control"
    );
    state.handle_click(x, y);
    assert!(pending());
    assert!((fixture.heads()[1].scale - 1920.0 / first.0 as f64).abs() < 0.005, "the card sets the scale of its own mode (the wire carries 1/256 steps)");
    assert_eq!(fixture.heads()[0], original[0]);
    revert().unwrap();
}

#[test]
fn bl416_closing_settings_reverts_an_unconfirmed_mode_preview() {
    let fixture = Fixture::new();
    let original = fixture.heads();
    begin(Edit::Output("DP-1".into(), ModeEdit::Scale(2.0))).unwrap();
    assert_eq!(fixture.heads()[0].scale, 2.0);
    drop(RevertOnExit);
    assert!(!pending());
    assert_eq!(fixture.heads(), original);
}
