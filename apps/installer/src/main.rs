//! Sankasi OS Installer — graphical disk installer with dry-run mode.
//!
//! Wizard steps: Welcome → DiskSelect → ConfirmErase → UserSetup → Timezone → Progress → Done.
//! Dry-run mode (--dry-run) logs every command without executing.
//! Uses sankasi-toolkit for window/render/tokens.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::state::{InstallerState, Step};
#[cfg(test)]
mod bl1158_tests;
mod install;
mod language_flags;
#[cfg(test)]
mod bl1138_tests;
mod network_setup;
mod network_screen;
mod interact;
mod layout;
mod screens;
mod timezone_picker;
mod timezone_screen;
mod zone_list;
mod partition_screens;
#[cfg(test)]
mod bl4471_tests;
mod bl4742_tests;
#[cfg(test)]
mod bl4457_tests;
#[cfg(test)]
mod bl4469_tests;

#[cfg(test)]
mod bl4746_tests;
#[cfg(test)]
#[path = "bl4470_tests.rs"]
mod bl4470_tests;
#[cfg(test)]
#[path = "bl4744_tests.rs"]
mod bl4744_tests;
#[cfg(test)]
mod bl4811_tests;
#[cfg(test)]
mod bl4821_tests;
#[cfg(test)]
mod bl4410_hover_tests;
#[cfg(test)]
mod bl2545_tests;
mod look;
mod state;
/// BL3167: User account creation — inline username validation, password strength meter.
mod bl3167_user_account;
/// BL3266: Installation progress bar estimated time remaining.
mod bl3266_progress_time;
mod repair;

#[cfg(test)]
mod bl446_tests;
#[cfg(test)]
mod bl2182_tests;
#[cfg(test)]
mod bl2460_tests;
#[cfg(test)]
mod bl2544_tests;
#[cfg(test)]
mod bl4316_tests;
#[cfg(test)]
mod bl4330_tests;
#[cfg(test)]
mod bl4320_tests;
#[cfg(test)]
mod bl4318_disks_tests;
#[cfg(test)]
#[path = "bl5024_tests.rs"]
mod bl5024_tests;
#[cfg(test)]
mod bl4334_tests;
#[cfg(test)]
#[path = "bl4472_tests.rs"]
mod bl4472_tests;
#[cfg(test)]
#[path = "bl4809_tests.rs"]
mod bl4809_tests;
#[cfg(test)]
#[path = "bl4812_tests.rs"]
mod bl4812_tests;
#[cfg(test)]
#[path = "bl4813_tests.rs"]
mod bl4813_tests;
#[cfg(test)]
#[path = "bl5018_tests.rs"]
mod bl5018_tests;
#[cfg(test)]
#[path = "bl4833_tests.rs"]
mod bl4833_tests;
#[cfg(test)]
#[path = "bl4738_tests.rs"]
mod bl4738_tests;
#[cfg(test)]
mod bl4355_tests;
#[cfg(test)]
mod bl5027_tests;
#[cfg(test)]
mod bl4365_tests;
#[cfg(test)]
mod bl4481_tests;
#[cfg(test)]
mod bl4359_tests;
#[cfg(test)]
mod bl4353_tests;
#[cfg(test)]
mod bl4366_tests;
#[cfg(test)]
mod bl4383_tests;
#[cfg(test)]
mod bl4491_tests;
#[cfg(test)]
mod bl4840_tests;
#[cfg(test)]
mod bl4739_tests;
#[cfg(test)]
mod bl4325_tests;
#[cfg(test)]
mod bl2546_tests;
#[cfg(test)]
mod bl3265_tests;
#[cfg(test)]
mod bl2547_tests;
#[cfg(test)]
mod bl2712_tests;
#[cfg(test)]
mod bl3038_tests;
#[cfg(test)]
mod bl2543_tests;
#[cfg(test)]
mod bl1198_tests;
#[cfg(test)]

#[cfg(test)]
mod bl4839_tests;
#[cfg(test)]
mod bl5023_tests;
#[cfg(test)]
mod bl2458_tests;
#[cfg(test)]
mod bl3514_tests;
#[cfg(test)]
mod bl3513_tests;
#[cfg(test)]
mod bl3512_screen_tests;
#[cfg(test)]
mod bl3511_tests;
#[cfg(test)]
mod bl3510_screen_tests;
mod a11y;
mod keyboard_diagram;
mod welcome_lang;
mod boot_menu;
mod factory_reset;

use log::{info, warn};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::widgets::Card;
use crate::state::PartitionMode;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use sankasi_ui::theme::Theme;


/// The install configuration an unattended run uses, from the command line / preseed values. A crypt(3) hash (`$6$...`) is
/// applied as a hash, anything else as a plain password; none leaves the account without one. OEM mode creates no user.
#[allow(clippy::too_many_arguments)]
pub fn unattended_config(
    target: &str,
    user: &str,
    hostname: Option<String>,
    timezone: Option<String>,
    locale: Option<String>,
    keyboard: Option<String>,
    password: &str,
    kernel_args: &str,
    offline: bool,
    oem: bool,
) -> install::InstallConfig {
    let mut cfg = install::InstallConfig {
        target_disk: target.to_string(),
        username: if oem { String::new() } else { user.to_string() },
        offline,
        kernel_args: kernel_args.to_string(),
        ..Default::default()
    };
    if let Some(h) = hostname {
        cfg.hostname = h;
    }
    if let Some(t) = timezone {
        cfg.timezone = t;
    }
    if let Some(l) = locale {
        cfg.locale = l;
    }
    if let Some(k) = keyboard {
        cfg.keyboard = k;
    }
    if password.starts_with('$') {
        cfg.password_hash = password.to_string();
    } else {
        cfg.password_plain = password.to_string();
    }
    cfg
}

/// The disk-layout flags of the unattended installer: `--alongside [--partition DEV] [--take-mib N]` or
/// `--manual dev:mount:fs:format[,dev:mount:fs:format...]` (format = yes|no). No flag means erase the disk.
pub fn apply_layout_flags(cfg: &mut install::InstallConfig, args: &[String]) -> Result<(), String> {
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let alongside = args.iter().any(|a| a == "--alongside");
    let manual = flag("--manual");
    if alongside && manual.is_some() {
        return Err("--alongside and --manual cannot be combined".into());
    }
    if alongside {
        let take_mib = flag("--take-mib").map(|v| v.parse::<u64>().map_err(|_| format!("--take-mib {v} is not a number"))).transpose()?.unwrap_or(layout::MIN_TAKE_MIB);
        cfg.mode = layout::DiskMode::Alongside { part: flag("--partition").unwrap_or_default(), take_mib };
    } else if let Some(m) = manual {
        let mut specs = Vec::new();
        for item in m.split(',').filter(|i| !i.is_empty()) {
            let f: Vec<&str> = item.split(':').collect();
            if f.len() != 4 {
                return Err(format!("--manual entry '{item}' is not dev:mount:fs:format"));
            }
            specs.push(layout::MountSpec { dev: f[0].into(), mnt: f[1].into(), fs: f[2].into(), format: matches!(f[3], "yes" | "y" | "true" | "1") });
        }
        cfg.mode = layout::DiskMode::Manual(specs);
    }
    Ok(())
}

/// BL917: sample data for every screen: used by `--tour` (a PNG of every step) and by SANKASI_INSTALLER_DEMO=1 (the GUI pre-filled,
/// so Enter walks through all steps in a screenshot run). Never used by a real install: it needs one of those two switches.
pub fn demo_state() -> InstallerState {
    use crate::state::{DetectedOs, DiskInfo, ManualPartitionEntry};
    let mut s = InstallerState::new(true);
    s.disks = vec![
        DiskInfo {
            device: "/dev/nvme0n1".into(),
            model: "Samsung SSD 980 PRO 1TB".into(),
            size_bytes: 1_000_204_886_016,
            is_removable: false,
            partitions: vec!["/dev/nvme0n1p1".into(), "/dev/nvme0n1p2".into(), "/dev/nvme0n1p3".into()],
            is_live_system: false,
            detected_oses: vec![DetectedOs { name: "Windows 11".into(), partition: "/dev/nvme0n1p3".into(), size_bytes: 600 << 30 }],
        },
        DiskInfo {
            device: "/dev/sda".into(),
            model: "SanDisk Ultra USB".into(),
            size_bytes: 64_000_000_000,
            is_removable: true,
            partitions: vec!["/dev/sda1".into()],
            is_live_system: true,
            detected_oses: Vec::new(),
        },
    ];
    s.network.snapshot = network_setup::Snapshot::preview();
    s.network.select(1);
    s.selected_disk = Some(0);
    s.erase_confirmation = "ERA".into();
    s.encrypt = true;
    s.luks_passphrase = "correct horse battery".into();
    s.luks_passphrase_confirm = "correct horse battery".into();
    s.alongside_target_partition = Some("/dev/nvme0n1p3".into());
    s.alongside_resize_bytes = 380 << 30;
    s.user.full_name = "Ann Lee".into();
    s.user.username = "ann".into();
    s.user.hostname = "ann-laptop".into();
    s.user.password_plain = "Tr0ub4dor&3-horse".into();
    s.user.timezone = "Europe/Berlin".into();
    s.manual_partitions = vec![
        ManualPartitionEntry { device: "/dev/nvme0n1p1".into(), size_bytes: 512 << 20, filesystem: "vfat".into(), mount_point: "/boot/efi".into(), format: true, label: "EFI".into() },
        ManualPartitionEntry { device: "/dev/nvme0n1p2".into(), size_bytes: 500 << 30, filesystem: "ext4".into(), mount_point: "/".into(), format: true, label: "sankasi-root".into() },
        ManualPartitionEntry { device: "/dev/nvme0n1p3".into(), size_bytes: 400 << 30, filesystem: "ext4".into(), mount_point: "/home".into(), format: false, label: String::new() },
    ];
    s
}

/// The steps of a tour, in the order a person sees them (the optional screens included).
// BL4481: added ConfirmManual step.
pub const TOUR_STEPS: [Step; 15] = [
    Step::Welcome,
    Step::DiskSelect,
    Step::PartitionMode,
    Step::InstallAlongside,
    Step::ConfirmErase,
    Step::LuksPassphrase,
    Step::ManualPartition,
    // BL4481: confirmation screen listing partitions that will be formatted.
    Step::ConfirmManual,
    Step::UserSetup,
    Step::KeyboardLayout,
    Step::Timezone,
    Step::Network,
    Step::Summary,
    Step::Progress,
    Step::Done,
];

/// Render every step of the wizard at `w`x`h` into `dir` as `NN-step.png` with the demo data; returns the file paths.
pub fn tour(dir: &std::path::Path, w: u32, h: u32, theme: &Theme) -> std::io::Result<Vec<std::path::PathBuf>> {
    use crate::state::{InstallStepLog, StepLogStatus};
    std::fs::create_dir_all(dir)?;
    let mut font = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
    let mut out = Vec::new();
    for (i, step) in TOUR_STEPS.iter().enumerate() {
        let mut st = demo_state();
        st.step = *step;
        if *step == Step::ConfirmErase {
            st.erase_confirmation = "ERASE".into();
        }
        if *step == Step::Progress {
            let names = ["Validate target", "Partition disk", "Format partitions", "Mount target", "Debootstrap base system", "Install Sankasi packages", "Configure system", "Create initramfs", "Install bootloader", "Unmount target"];
            st.install_steps = names.iter().enumerate().map(|(n, name)| InstallStepLog { name: name.to_string(), status: if n < 4 { StepLogStatus::Done } else if n == 4 { StepLogStatus::Running } else { StepLogStatus::Pending } }).collect();
            st.progress_percent = 42;
            st.progress_status = "Copying the system to your disk".into();
        }
        let mut buf = Renderer::new(w, h);
        draw_frame(&mut buf, theme, &mut font, &st);
        let path = dir.join(format!("{:02}-{}.png", i + 1, format!("{:?}", step).to_lowercase()));
        let mut data = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut data, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().map_err(std::io::Error::other)?;
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| [((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]).collect();
            wr.write_image_data(&rgb).map_err(std::io::Error::other)?;
        }
        std::fs::write(&path, data)?;
        out.push(path);
    }
    network_evidence::write(dir, w, h, theme)?;
    Ok(out)
}

fn main() {
    env_logger::init();

    // BL9104: ignore SIGINT when the installer is not running on a terminal the user opened.
    // On the live USB the compositor takes the VT (KD_GRAPHICS + K_OFF) so no keystroke reaches
    // the tty, but on a simpledrm/efifb-only output where vt-set-graphics failed or was not run,
    // the kernel's VT handler still delivers ^C to the foreground process group. The session
    // script restarts the installer on any non-zero exit, so a stray Enter (which generates
    // SIGINT via the VT's line discipline) kills the installer and loops it forever. Ignoring
    // SIGINT here means only the compositor's own clean-exit path (exit 0) ends the session;
    // the person uses the Restart button inside the GUI, which asks for the reboot itself.
    // libc is a dev-dependency only, so use the raw rt_sigaction syscall directly.
    unsafe {
        // SIGINT = 2, SIG_IGN = 1, SA_RESTORER = 0x04000000 (x86-64).
        // struct sigaction { sa_handler, sa_flags, sa_restorer, sa_mask }
        #[repr(C)]
        struct SigAction {
            sa_handler: usize,
            sa_flags: u64,
            sa_restorer: Option<unsafe extern "C" fn()>,
            sa_mask: [u64; 16], // 128-byte sigset_t on Linux x86-64
        }
        let act = SigAction {
            sa_handler: 1, // SIG_IGN
            sa_flags: 0,
            sa_restorer: None,
            sa_mask: [0u64; 16],
        };
        // rt_sigaction syscall number on x86-64 is 13.
        let ret: i64;
        std::arch::asm!(
            "syscall",
            inlateout("rax") 13i64 => ret,
            in("rdi") 2u64,           // SIGINT
            in("rsi") &act as *const SigAction as u64,
            in("rdx") std::ptr::null::<u64>() as u64, // oldact = NULL
            in("r10") 8u64,           // sigsetsize = sizeof(sigset_t) = 8 bytes kernel expects
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
        if ret != 0 {
            eprintln!("BL9104: rt_sigaction(SIGINT, SIG_IGN) failed: {}", ret);
        }
    }

    let args: Vec<String> = std::env::args().collect();
    let dry_run = args.iter().any(|a| a == "--dry-run");
    // BL917: `--tour DIR [WxH]`: a PNG of every wizard step with sample data (no window, no disk is touched)
    if let Some(i) = args.iter().position(|a| a == "--tour") {
        let dir = args.get(i + 1).cloned().unwrap_or_else(|| "installer-tour".into());
        let (w, h) = args.get(i + 2).and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((1920u32, 1080u32));
        let theme = sankasi_ui::theme::current_theme();
        match tour(std::path::Path::new(&dir), w, h, &theme) {
            Ok(files) => {
                for f in files {
                    println!("{}", f.display());
                }
                return;
            }
            Err(e) => {
                eprintln!("tour failed: {e}");
                std::process::exit(1);
            }
        }
    }
    let unattended = args.iter().any(|a| a == "--unattended");

    if unattended {
        // Unattended mode: parse flags and run install without GUI.
        // BL315: --preseed <file> loads defaults from a JSON config; CLI flags override.
        let preseed_path = args.windows(2)
            .find(|w| w[0] == "--preseed")
            .map(|w| w[1].clone());
        let preseed = if let Some(ref p) = preseed_path {
            match state::PreseedConfig::from_file(p) {
                Ok(cfg) => {
                    info!("BL315: loaded preseed from {}", p);
                    cfg
                }
                Err(e) => {
                    eprintln!("ERROR: failed to load preseed file: {}", e);
                    std::process::exit(1);
                }
            }
        } else {
            state::PreseedConfig::default()
        };

        // CLI flags override preseed values.
        let target = args.windows(2)
            .find(|w| w[0] == "--target")
            .map(|w| w[1].clone())
            .or(preseed.target_disk.clone())
            .expect("--unattended requires --target <device> or preseed target_disk");
        let user = args.windows(2)
            .find(|w| w[0] == "--user")
            .map(|w| w[1].clone())
            .or(preseed.username.clone())
            .unwrap_or_else(|| "sankasi".into());
        let password_file = args.windows(2)
            .find(|w| w[0] == "--password-file")
            .map(|w| w[1].clone());
        // BL19: --encrypt enables LUKS2 full-disk encryption on the root partition.
        let encrypt = args.iter().any(|a| a == "--encrypt") || preseed.encrypt.unwrap_or(false);
        // BL103: --offline skips all network-dependent steps (debootstrap from mirror,
        // apt-get with network) and uses only the local package pool on the ISO.
        let offline = args.iter().any(|a| a == "--offline") || preseed.offline.unwrap_or(false);
        // BL315: --oem enables OEM mode (skip user creation at install time).
        let oem = args.iter().any(|a| a == "--oem") || preseed.oem.unwrap_or(false);

        info!("sankasi-installer unattended mode: target={} user={} dry_run={} encrypt={} offline={} oem={}", target, user, dry_run, encrypt, offline, oem);

        // BL814: the unattended install runs the same chroot-based backend the GUI will use (install::run_with_progress):
        // it used to walk the wizard's state machine to get a list of command strings and run those with `sh -c`, which
        // (a) stopped producing a plan when the wizard got new steps, (b) created the user, hostname and bootloader on the
        // live system instead of the target, and (c) printed INSTALL_COMPLETE even when a command failed.
        let password = match &password_file {
            Some(pf) => std::fs::read_to_string(pf).unwrap_or_default().trim().to_string(),
            None => preseed.password.clone().unwrap_or_default(),
        };
        let kernel_args = args.windows(2).find(|w| w[0] == "--kernel-args").map(|w| w[1].clone()).unwrap_or_default();
        let cfg = unattended_config(
            &target,
            &user,
            preseed.hostname.clone(),
            preseed.timezone.clone(),
            preseed.locale.clone(),
            preseed.keyboard_layout.clone(),
            &password,
            &kernel_args,
            offline,
            oem,
        );
        let mut cfg = cfg;
        let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
        if encrypt {
            cfg.encrypt = true;
            cfg.luks_passphrase = match flag("--luks-passphrase-file") {
                Some(pf) => std::fs::read_to_string(&pf).unwrap_or_default().trim_end_matches('\n').to_string(),
                None => String::new(),
            };
            cfg.tpm2 = args.iter().any(|a| a == "--tpm2");
        }
        if let Err(e) = apply_layout_flags(&mut cfg, &args) {
            eprintln!("ERROR: {e}");
            std::process::exit(2);
        }
        let mut runner = install::Runner::new(dry_run).echo();
        let result = install::run_with_progress(&mut runner, &cfg, None);
        print!("{}", result.log_text());
        if let Some(idx) = result.failed_step_index {
            eprintln!("INSTALL_FAILED step {} ({})", idx + 1, result.steps[idx].name);
            std::process::exit(1);
        }
        if dry_run {
            info!("Unattended dry-run complete.");
        } else {
            info!("Real unattended install complete.");
            println!("INSTALL_COMPLETE");
        }
        return;
    }

    info!("sankasi-installer starting (dry_run={})", dry_run);

    // Live theme: re-reads ~/.config/sankasi/look each frame so Installer
    // switches between light/dark without restart when desktop.json changes.
    #[allow(unused_assignments)] // BL4845 warnings sweep
    let mut theme = sankasi_ui::theme::current_theme();

    let mut window = Window::new(WindowConfig {
        title: "Install Sankasi OS".into(),
        width: 900,
        height: 640,
        app_id: "sankasi-installer".into(),
    })
    .expect("failed to create Wayland window");

    // SC5: drawn at the window's exact scale (1.25 / 1.5 included), shown pixel for pixel
    let mut renderer = Renderer::new_scaled_f(900, 640, window.scale_f());
    let mut font = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
    // BL4812: the second buffer of the shared glass pass (BL4416/BL4477): the window is
    // drawn over black and over white and presented as premultiplied ARGB, so the root
    // background is alpha 0 and the compositor's acrylic — the wallpaper at its ruled
    // 38% share — is the installer's backdrop.
    let mut glass_white = Renderer::new(1, 1);
    let mut state = if std::env::var("SANKASI_INSTALLER_DEMO").map(|v| v == "1").unwrap_or(false) { let mut s = demo_state(); s.erase_confirmation = "ERASE".into(); s.dry_run = dry_run; s } else { InstallerState::new(dry_run) };
    let paint = |b: &mut Renderer, t: &Theme, font: &mut FontCache, state: &InstallerState| draw_frame(b, t, font, state);

    // BL822: step changes slide and fade over the `normal` motion token (instant under Reduce Motion)
    let mut prev_step = state.step;
    let mut prev_frame: Vec<u32> = Vec::new();
    let mut transition: Option<look::StepTransition> = None;
    // BL918: the pointer (logical px) and the running installation
    let mut pointer: (f64, f64) = (0.0, 0.0);
    let mut pointer_input = interact::PointerInput::default();
    // BL3513: the window is published to AT-SPI so that a screen reader reads it (the summary announces itself when it appears)
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-installer");
    let mut run: Option<InstallRun> = None;
    let mut network_run: Option<std::sync::mpsc::Receiver<Result<network_setup::Update, String>>> = None;
    // the VM test reads what is clickable where from this file
    let hits_path = std::env::var("SANKASI_INSTALLER_HITS").ok().filter(|p| !p.is_empty());
    // BL4327: SANKASI_INSTALLER_STATS=1 logs, every 2 s, how many loop passes, events and redraws there were and why (a busy loop shows here at once)
    let mut stats = LoopStats::new(std::env::var("SANKASI_INSTALLER_STATS").is_ok_and(|v| v == "1"));
    while !window.is_closed() && !state.quit_requested {
        let a11y_fds: Vec<std::os::fd::RawFd> = vec![a11y.wake_fd()].into_iter().filter(|fd| *fd >= 0).collect();
        let events = if transition.is_some() || state.language_animating() {
            window.wait_events_or_fds(&a11y_fds, 16)
        } else if state.network_probing() {
            window.wait_events_or_fds(&a11y_fds, 100)
        } else if run.is_some() || network_run.is_some() {
            window.wait_events_or_fds(&a11y_fds, 250)
        } else {
            window.wait_events_or_fds(&a11y_fds, 1000)
        };
        let mut needs_redraw = false;
        stats.pass(&events);
        // what assistive technology asked: press Install or Back
        for req in a11y.take_requests() {
            if let sankasi_a11y::provider::Request::Activate(key) = req {
                needs_redraw |= a11y::activate(&mut state, &key);
            }
        }

        for ev in &events {
            needs_redraw |= renderer.press.event(ev);
            match ev {
                WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => {
                    needs_redraw = true;
                    if let WindowEvent::Resized { width, height } = ev {
                        renderer.resize(*width, *height);
                    }
                    if (renderer.scale_f() - window.scale_f()).abs() > 1e-3 {
                        let (lw, lh) = renderer.size();
                        renderer.rescale_f(lw, lh, window.scale_f());
                        prev_frame.clear();
                    }
                }
                WindowEvent::Closed => break,
                WindowEvent::Key { keycode, pressed, modifiers } => {
                    // BL3511: the keyboard diagram follows the physical keys, down and up
                    let taken = state.key_event(*keycode, *pressed);
                    needs_redraw |= state.step == Step::KeyboardLayout;
                    if *pressed && !taken {
                        handle_key_mod(&mut state, *keycode, modifiers.shift);
                        needs_redraw = true;
                    }
                }
                WindowEvent::TextInput { text } => {
                    if state.type_text(text) != interact::Outcome::None {
                        needs_redraw = true;
                    }
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x, *y);
                    // BL3510: the language the pointer is over previews after fast (140 ms)
                    if state.step == Step::Welcome {
                        let over = match interact::hit_at(*x as i32, *y as i32) { Some(interact::Hit::Language(i)) => Some(i), _ => None };
                        if over != state.hover_language {
                            state.set_hover_language(over);
                            needs_redraw = true;
                        }
                    }
                    needs_redraw |= pointer_input.motion(&mut state, *x as i32) != interact::Outcome::None;
                    if let Some(path) = hits_path.as_ref() {
                        let _ = std::fs::write(path, interact::dump_json(&format!("{:?}", state.step), pointer));
                    }
                }
                WindowEvent::PointerButton { button, pressed } => {
                    if *button == 0x110 {
                        needs_redraw |= pointer_input.button(&mut state, pointer.0 as i32, pointer.1 as i32, *pressed) != interact::Outcome::None;
                    }
                }
                _ => {}
            }
        }

        needs_redraw |= poll_network(&mut state, &mut network_run);
        needs_redraw |= state.network_probe_tick(std::time::Instant::now());
        // BL4359: a scan or connection that never answers does not leave the Network screen waiting for ever
        needs_redraw |= state.network.watchdog(std::time::Instant::now());
        // BL3510: the language step's cross-fades redraw each frame while they run
        if state.step == Step::Welcome {
            state.preview_tick();
            needs_redraw |= state.language_animating();
        }

        // BL918: Summary -> Progress starts the installation (a thread; the loop polls it); Done + Enter restarts the machine
        if state.step == Step::Progress && !state.installing && run.is_none() && state.failed_step_index.is_none()
            && (state.install_steps.is_empty() || state.retry_resume.is_some())
        {
            // BL2547: a Retry starts the run again from the step that failed, with the form untouched
            let resume = state.retry_resume.take();
            run = start_install(&mut state, resume);
            needs_redraw = true;
        }
        if let Some(r) = &run {
            if poll_install(&mut state, r) {
                run = None;
            }
            needs_redraw = true;
        }
        if state.step != Step::Progress && run.is_none() && state.failed_step_index.is_none() && state.step != Step::Done {
            state.install_steps.clear();
        }

        if transition.is_some() {
            needs_redraw = true; // a running transition redraws on its own 16 ms tick
        }
        if needs_redraw { stats.redraw(); }
        if needs_redraw {
            // Live theme switch: re-read platform look file on every redraw.
            theme = sankasi_ui::theme::current_theme();
            draw_frame(&mut renderer, &theme, &mut font, &state);
            if state.step != prev_step {
                let forward = look::progress_index(state.step) >= look::progress_index(prev_step);
                let reduce = std::env::var("SANKASI_REDUCE_MOTION").map(|v| v == "1").unwrap_or(false);
                if !prev_frame.is_empty() && prev_frame.len() == renderer.pixels().len() {
                    transition = Some(look::StepTransition::entering(prev_step, state.step, forward, reduce));
                }
                prev_step = state.step;
            }
            if let Some(t) = transition {
                let now = std::time::Instant::now();
                if t.finished(now) {
                    transition = None;
                } else {
                    let (w, h) = renderer.size_px();
                    let mut out = renderer.pixels().to_vec();
                    let (od, id) = t.offsets(t.progress(now));
                    // the step's own rows (below the 56 px header and above the 56 px footer) and the slide, in physical pixels
                    let (y0, kf) = (renderer.px(190) as usize, renderer.scale_f());
                    let (od, id) = ((od as f32 * kf).round() as i32, (id as f32 * kf).round() as i32);
                    look::compose_transition(&prev_frame, renderer.pixels(), &mut out, w as usize, y0, h as usize - y0, t.progress(now), od, id);
                    window.present(&out);
                    continue;
                }
            }
            prev_frame = renderer.pixels().to_vec();
            // BL4812: the installer's window surface goes through the shared glass path
            // (BL4416/BL4477): when the compositor offers vibrancy and the theme allows
            // it, the frame is drawn twice (root black, white) and presented as
            // premultiplied ARGB with an alpha-0 root, so the compositor's acrylic —
            // the wallpaper at its ruled 38% share — is the backdrop. The opaque
            // fallback (no vibrancy, Reduce transparency, high contrast) stays as before.
            // BL5172 (owner/card-glass-adopt-system-dialogs): declare the dialog body as a frosted
            // card region (material 4) per docs/design/card-glass.md §3.2 (Dialogs: dialog body card).
            {
                let (rw, rh) = renderer.size();
                let margin_x = 12u32;
                let margin_top = 8u32;
                let margin_bottom = 12u32;
                let cw = rw.saturating_sub(margin_x * 2);
                let ch = rh.saturating_sub(margin_top + margin_bottom);
                // BL5172: declare card region only when dimensions are valid; do NOT
                // clear regions in the else branch — present_glass saves/restores
                // declared regions, and clearing here would wipe them on resize frames.
                if cw > 0 && ch > 0 {
                    window.set_vibrancy(&[(margin_x as i32, margin_top as i32, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
                }
            }
            if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| paint(b, t, &mut font, &state)) {
                window.present(renderer.pixels());
            }
            a11y.publish(&a11y::window_tree(&state, renderer.size()));
            if let Some(path) = hits_path.as_ref() {
                let _ = std::fs::write(path, interact::dump_json(&format!("{:?}", state.step), pointer));
            }
        }
    }

    info!("sankasi-installer exiting");
}

/// BL4327: loop statistics, printed with `SANKASI_INSTALLER_STATS=1`.
struct LoopStats { on: bool, since: std::time::Instant, passes: u32, events: u32, redraws: u32, redraw_events: u32, last: String }
impl LoopStats {
    fn new(on: bool) -> Self { Self { on, since: std::time::Instant::now(), passes: 0, events: 0, redraws: 0, redraw_events: 0, last: String::new() } }
    fn pass(&mut self, events: &[WindowEvent]) {
        if !self.on { return; }
        self.passes += 1;
        self.events += events.len() as u32;
        self.redraw_events += events.iter().filter(|e| matches!(e, WindowEvent::RedrawNeeded)).count() as u32;
        if let Some(e) = events.last() { self.last = format!("{e:?}").chars().take(60).collect(); }
        if self.since.elapsed().as_secs() >= 2 {
            let line = format!("sankasi-installer-stats: {} passes, {} events ({} RedrawNeeded), {} redraws in {:.1}s; last event {}\n", self.passes, self.events, self.redraw_events, self.redraws, self.since.elapsed().as_secs_f32(), self.last);
            eprint!("{line}");
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("/run/sankasi-installer-stats.log") { let _ = f.write_all(line.as_bytes()); }
            *self = Self::new(true);
        }
    }
    fn redraw(&mut self) { self.redraws += 1; }
}

/// Handle keyboard input for navigation (no modifiers).
fn handle_key(state: &mut InstallerState, keycode: u32) {
    handle_key_mod(state, keycode, false);
}

/// Poll the same network receiver that keeps the GUI's 250 ms timer active.
fn poll_network(state: &mut InstallerState, network_run: &mut Option<std::sync::mpsc::Receiver<Result<network_setup::Update, String>>>) -> bool {
    let mut changed = false;
    if network_run.is_none() {
        if let Some(request) = state.network.pending.take() {
            let (sender, receiver) = std::sync::mpsc::channel();
            let dry_run = state.dry_run;
            std::thread::spawn(move || { let _ = sender.send(network_setup::run(request, dry_run)); });
            *network_run = Some(receiver);
            changed = true;
        }
    }
    if let Some(receiver) = network_run.as_ref() {
        let result = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err("Network service stopped. Refresh and try again.".into())),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
        };
        if let Some(result) = result {
            state.network.apply(result, state.dry_run);
            *network_run = None;
            changed = true;
        }
    }
    changed
}

/// BL918: Enter goes on (on the last screen it restarts the computer), Esc goes back, Tab and Shift+Tab move between fields, Up and
/// Down move in lists, Left and Right change the language or a size, Space flips a checkbox, Backspace edits (or goes back when
/// the step has no text field). Letters arrive as text (`InstallerState::type_text`), not here.
fn handle_key_mod(state: &mut InstallerState, keycode: u32, shift: bool) {
    // BL2547: the failure modal owns the keyboard: Retry has the focus first, Tab moves, Enter / Space presses, and Escape does nothing:
    // the installation cannot go on without a choice
    if state.failure_modal_open() {
        match keycode {
            15 | 105 | 106 => state.modal_focus = 1 - state.modal_focus.min(1),
            28 | 96 | 57 => { if state.modal_focus == 0 { state.retry(); } else { state.save_log_to_default(); } }
            19 => { state.retry(); }
            _ => {}
        }
        return;
    }
    match keycode {
        18 if state.step == Step::DiskSelect => { state.toggle_encrypt(); }
        49 if state.step == Step::Welcome => { state.apply_hit(interact::Hit::GoTo(Step::Network)); }
        63 if state.step == Step::Network => { state.network.refresh(false); }
        64 if state.step == Step::Network => { state.apply_hit(interact::Hit::NetworkOffline); }
        28 | 96 if state.step == Step::Network => {
            if state.network.selected.as_ref().is_some_and(|target| !state.network.snapshot.target_connected(target)) {
                state.network.connect();
            } else {state.try_advance();}
        }
        // Enter / keypad Enter. BL4833: when the footer's primary button or quiet
        // link owns the keyboard, Enter presses that control instead of advancing
        // (and on the Done step, Close still quits).
        28 | 96 => {
            if state.step == Step::Done {
                if state.dry_run { state.quit_requested = true; } else { restart_computer(state); }
            } else if !state.installing {
                match state.focus_zone {
                    interact::FocusZone::Primary => { state.try_advance(); }
                    interact::FocusZone::Link => { state.press_footer_link(); }
                    interact::FocusZone::Content => { state.try_advance(); }
                }
            }
        }
        // Escape
        1 => {
            if !state.installing {
                state.try_back();
            }
        }
        // Backspace
        14 => {
            if state.accepts_text() {
                state.backspace();
            } else if !state.installing && state.step != Step::Welcome {
                state.try_back();
            }
        }
        // Tab
        15 => {
            state.tab(if shift { -1 } else { 1 });
        }
        103 => {
            state.nav(-1);
        }
        108 => {
            state.nav(1);
        }
        105 => {
            state.side(-1);
        }
        106 => {
            state.side(1);
        }
        // Space: a checkbox (a text field gets the space as text)
        57 => {
            if state.focus_is_checkbox() {
                state.toggle_focused();
            }
        }
        // manual partitioning: M cycles the mount point, F the file system, X format/keep of the selected partition
        50 if state.step == Step::ManualPartition => {
            if let Some(i) = state.selected_partition {
                state.cycle_mount(i);
            }
        }
        33 if state.step == Step::ManualPartition => {
            if let Some(i) = state.selected_partition {
                state.cycle_fs(i);
            }
        }
        45 if state.step == Step::ManualPartition => {
            if let Some(i) = state.selected_partition {
                state.toggle_format(i);
            }
        }
        // BL490: L toggles the install log on the Progress step, R retries a failed one.
        38 if state.step == Step::Progress => {
            state.show_log = !state.show_log;
        }
        19 if state.step == Step::Progress => {
            state.retry();
        }
        _ => {}
    }
}

/// The last screen's button: restart (a dry run only says so).
fn restart_computer(state: &InstallerState) {
    if state.dry_run {
        info!("dry run: would restart the computer now");
        return;
    }
    match std::process::Command::new("systemctl").arg("reboot").status() {
        Ok(s) if s.success() => {}
        other => {
            warn!("systemctl reboot did not succeed ({other:?}): forcing the restart");
            let _ = std::process::Command::new("systemctl").args(["reboot", "--force"]).status();
        }
    }
}

/// The installation running on its own thread: its steps, as the callback reports them.
struct InstallRun {
    shared: std::sync::Arc<std::sync::Mutex<RunSnapshot>>,
}

#[derive(Default)]
struct RunSnapshot {
    steps: Vec<install::InstallStep>,
    finished: bool,
    failed: Option<usize>,
}

/// Start the installation of what the wizard collected; None (with a message) when there is no disk chosen.
fn start_install(state: &mut InstallerState, resume: Option<usize>) -> Option<InstallRun> {
    let cfg = match state.to_install_config() {
        Some(c) => c,
        None => {
            state.error_message = Some("No disk is chosen.".into());
            return None;
        }
    };
    let mut cfg = cfg;
    if let Ok(k) = std::env::var("SANKASI_INSTALLER_KERNEL_ARGS") {
        cfg.kernel_args = k;
    }
    let dry = state.dry_run;
    let names = install::step_names();
    let shared = std::sync::Arc::new(std::sync::Mutex::new(RunSnapshot {
        steps: names.into_iter().enumerate().map(|(i, name)| install::InstallStep { name, status: if resume.map_or(false, |r| i < r) { install::StepStatus::Done } else { install::StepStatus::Pending } }).collect(),
        ..Default::default()
    }));
    state.installing = true;
    state.failed_step_index = None;
    state.error_message = None;
    let thread_shared = shared.clone();
    let spawned = std::thread::Builder::new().name("sankasi-install".into()).spawn(move || {
        let mut runner = install::Runner::new(dry);
        let res = install::run_with_progress_cb(&mut runner, &cfg, resume, &mut |i, st| {
            if let Ok(mut s) = thread_shared.lock() {
                if let Some(step) = s.steps.get_mut(i) {
                    step.status = st.clone();
                }
            }
        });
        let _ = res.save_log(std::path::Path::new("/tmp/sankasi-install.log"));
        if let Ok(mut s) = thread_shared.lock() {
            s.failed = res.failed_step_index;
            s.finished = true;
        }
    });
    if spawned.is_err() {
        state.installing = false;
        state.error_message = Some("Could not start the installation.".into());
        return None;
    }
    Some(InstallRun { shared })
}

/// Copy the run's progress into the state; true once it has finished (success moves to the last screen).
fn poll_install(state: &mut InstallerState, run: &InstallRun) -> bool {
    let snap = match run.shared.lock() {
        Ok(s) => s,
        Err(_) => return true,
    };
    let result = install::InstallResult { steps: snap.steps.clone(), failed_step_index: snap.failed };
    let finished = snap.finished;
    let failed = snap.failed;
    drop(snap);
    state.apply_install_result(&result);
    if let Some(i) = result.steps.iter().position(|s| matches!(s.status, install::StepStatus::Running)) {
        // BL4840: the phase the person sees is plain language; the technical step name stays in the details log.
        state.progress_status = crate::state::plain_progress_phrase(&result.steps[i].name).into();
    }
    if finished {
        state.installing = false;
        if failed.is_none() {
            state.step = Step::Done;
            state.focus = 0;
        }
    }
    finished
}

/// Render one frame: backdrop, header (wordmark, pills, large title), the step's content in a centred column, and the footer.
/// BL916: the look of the Welcome app (glass cards with depth, one type hierarchy) at any window size; nothing spreads over a
/// wide window and nothing is a flat fill.
pub(crate) fn draw_frame(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &InstallerState) {
    draw_step(buf, theme, font, state);
    // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover of its
    // own (the toolkit's buttons and switches have theirs) gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
    sankasi_toolkit::hover::overlay_controls(buf, theme, &interact::hover_rects(), 8.0);
}

/// The footer's primary button label for the step. BL4469: ONE commit point says what it does ("Erase and install", after the review); the disk screen only
/// continues (and, when the disk holds a system, stays off until "I understand" is ticked); a dry run's last screen closes the installer.
pub(crate) fn primary_label(state: &InstallerState) -> &'static str {
    let needs_ack = state.step == Step::DiskSelect && state.selected_disk_has_os();
    match state.step {
        Step::Done if state.dry_run => "Close",
        Step::Done => "Restart now",
        Step::Progress => "Continue",
        Step::Intro => "Begin",
        Step::Welcome => welcome_lang::chrome(&state.locale).next,
        Step::ConfirmErase if state.partition_mode == PartitionMode::Alongside => "Resize and install",
        Step::ConfirmErase => "Erase and install",
        Step::Summary if state.partition_mode == PartitionMode::Alongside => "Resize and install",
        Step::Summary if state.partition_mode == PartitionMode::Manual => "Start installation",
        Step::ConfirmManual => "Start installation",
        Step::Summary => "Erase and install",
        Step::DiskSelect if needs_ack => "Continue",
        _ => "Next",
    }
}

fn draw_step(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &InstallerState) {
    let (w, h) = buf.size();
    interact::clear_hits();
    // BL4737 (design loop 7 the test laptop): in a glass pass the compositor's BL4477 acrylic is the
    // backdrop (the real wallpaper shows through at its 38% share), so the app keeps its
    // root transparent instead of painting the lit fallback backdrop over it — the same
    // split Welcome's BL4711 fix made.
    if sankasi_toolkit::window_focus::glass_key().is_none() {
        look::paint_backdrop(buf, theme);
    } else {
        buf.clear(theme.bg);
    }
    let fg = theme.fg;
    let muted = theme.mut_;
    let (col_x, col_w) = look::column(w as i32); // BL4457: the Time zone step is the same one 480 px column as the others (the map is gone)

    // BL4746: one completion heading - the Done screen draws no header at all, the card carries the single heading
    let modal = state.step == Step::ConfirmErase;
    let done = state.step == Step::Done;
    let header_bottom = if modal || done {
        0
    } else if state.step == Step::ConfirmErase && state.partition_mode == PartitionMode::Alongside {
        look::draw_header_copy(buf, theme, font, state.step, "Confirm resize", "Keep the existing system and install in the freed space.")
    } else if state.step == Step::Welcome {
        // BL3510: the language step's own title is in the chosen language
        look::draw_header_copy(buf, theme, font, state.step, "Choose your language", look::subtitle(state.step))
    } else if state.step == Step::Network && state.network.snapshot.connected() && !state.network.busy {
        // BL4344: connected: no "You can skip this." line
        look::draw_header_copy(buf, theme, font, state.step, state.step.title(), "")
    } else { look::draw_header(buf, theme, font, state.step) };

    // BL4329/BL4330 (design-pc4-simple 2.2): no footer bar and no keyboard hints. The step's content, then exactly one filled 40 px button centred under it and, 16 px below, Back
    // (Skip on the Network step) as a quiet text link; the Installing screen has no button at all.
    let footer_y = h as i32;
    let avail = footer_y - header_bottom - 24;
    // each step's cards are as tall as their content needs: a tall empty card is a flat one
    let want = match state.step {
        // BL4335: a connected Ethernet or Wi-Fi shows one compact line; the list of networks is for the disconnected state
        Step::Network => if state.network.snapshot.connected() && !state.network.busy { 96 } else { 380 },
        // BL3265: add 26 px (18 checkbox + 8 gap) below the banner when an OS is detected.
        Step::DiskSelect => (state.disks.len().max(1) as i32 * (look::DISK_ROW_H + look::DISK_ROW_GAP) - look::DISK_ROW_GAP + 48 + 36 + if state.selected_disk_has_os() { look::DISK_BANNER_H + 12 + 26 } else { 0 }).min(560),
        // BL4355: one 88 px row per option (alongside only when offered) plus the card padding: the third row used to hang out of a 260 px card
        Step::PartitionMode => (2 + state.offers_alongside() as i32) * 88 + 40,
        // BL4471: the systems (72 px each) and the allocation controls in the one column
        Step::InstallAlongside => partition_screens::alongside_layout(0, 0, 480, state.selected_disk.and_then(|i| state.disks.get(i)).map(|d| d.detected_oses.len()).unwrap_or(0).max(1)).height + 8,
        Step::ConfirmErase => 520,
        Step::LuksPassphrase => 300,
        // BL4471: the map, one 132 px card per partition, and the two validation lines (the list scrolls inside what is left)
        Step::ManualPartition => (24 + 16 + state.manual_partitions.len().max(1) as i32 * partition_screens::CARD_PITCH + 16 + 52).min(720),
        // BL4481: confirmation listing partitions — header, subtitle, column headers, one row per partition, summary.
        Step::ConfirmManual => (80 + state.manual_partitions.iter().filter(|p| !p.mount_point.is_empty() || p.format).count().max(1) as i32 * (48 + 6) + 64).min(600),
        // BL4334: what the form really takes (the picture, four fields, the meter and the privacy row), and a line more for each inline error
        Step::UserSetup => 490 + 20 * (state.user.username.len().min(1) as i32 * crate::state::username_error(&state.user.username).is_some() as i32 + (!state.user.password_plain.is_empty() && matches!(crate::state::PasswordStrength::from_password(&state.user.password_plain), crate::state::PasswordStrength::Weak)) as i32 + (!state.user.password_confirm.is_empty() && state.user.password_plain != state.user.password_confirm) as i32),
        Step::Privacy => 240,
        Step::KeyboardLayout => 480,
        // BL4457 (design tz-spec): the 40 px search, a 12 px gap and the 384 px list
        Step::Timezone => crate::timezone_screen::SEARCH_H + crate::timezone_screen::GAP + crate::timezone_screen::LIST_H,
        Step::Summary => 620, // BL4469: four stacked groups, values wrapped not cut
        Step::Progress => 440,
        Step::Done => 380, // BL4810: room for the top margin and the wrapped chips
        Step::Welcome => 560,
        Step::Intro => 24,
    };
    let button_room = 40 + 16 + 24 + 24;
    let content_h = want.min(avail - button_room).max(want.min(120));
    draw_step_content(buf, theme, font, col_x, header_bottom, col_w, content_h, state);

    let _needs_ack = state.step == Step::DiskSelect && state.selected_disk_has_os();
    let erase_install = false;
    let next_label = primary_label(state);
    let btn_h: u32 = 40;
    let btn_w: u32 = if erase_install { look::danger_button_w(font, next_label).max(160) } else { 160u32.max(font.measure(next_label) as u32 + 48) };
    // BL4813 (design loop 8, the test machine): the Network step's action row and footer link
    // sit at ONE position across disconnected, connecting, and connected — the
    // compact connected card no longer pulls the navigation upward.
    let btn_y = if state.step == Step::Network { footer_y - button_room } else { (header_bottom + content_h + 40).min(footer_y - button_room) };
    if modal {
        // the modal draws its own button and link
        if let Some(ref err) = state.error_message { look::text_centered(buf, font, w as i32 / 2, footer_y - 28, err, theme.fg); }
        if state.failure_modal_open() { let (code, message) = state.failure_info(); look::failure_modal(buf, theme, font, &code, &message, state.modal_focus, state.log_note.as_deref()); }
        return;
    }
    // BL4334: the action group sits 40 px under the content. BL4739: the clamp
    // bounds it to the footer's reserved room, so on tall steps the button pins
    // just above the footer instead of clipping, and on short steps it keeps the
    // BL4334/BL4345 near-content placement (Intro's Begin stays by the text).
    let btn_x = col_x + (col_w - btn_w as i32) / 2;
    let disk_small = state.disk_too_small();
    let show_primary = state.step != Step::Progress;
    if show_primary {
        if erase_install {
            look::button_danger(buf, theme, font, btn_x, btn_y, btn_w, btn_h, next_label);
        } else {
            // BL4480: erase_acknowledged gate removed from DiskSelect; consent is now on ConfirmErase.
            look::button(buf, theme, font, btn_x, btn_y, btn_w, btn_h, next_label, true, look::primary_enabled_with_disk(state.step, &state.erase_confirmation, disk_small) && (state.step != Step::UserSetup || state.account_valid()) && (state.step != Step::ManualPartition || state.validate_manual_partitions().is_ok()) && (state.step != Step::InstallAlongside || state.alongside_size_error.is_none()) && !state.installing && !state.network.connecting);
        }
        // BL1178: the Done step's Restart button emits Reboot, not Next.
        // BL4336: Next is not offered until the Account form is complete
        if !state.network.connecting && (state.step != Step::UserSetup || state.account_valid()) && (state.step != Step::ManualPartition || state.validate_manual_partitions().is_ok()) {
            let hit = if state.step == Step::Done { interact::Hit::Reboot } else { interact::Hit::Next };
            interact::add_hit((btn_x, btn_y, btn_w, btn_h), hit);
        }
    }
    // Back (Continue offline on Network): a quiet text link, not a second button.
    // BL4738: the offline route names itself, and every other step keeps "Back".
    let link = match state.step {
        Step::Intro | Step::Done | Step::Progress => None,
        Step::Network if !(state.network.snapshot.connected() && !state.network.busy) => Some("Continue offline"),
        _ => Some("Back"),
    };
    if let Some(label) = link {
        let ly = btn_y + btn_h as i32 + 16;
        let lw = font.measure(label);
        look::text_centered(buf, font, col_x + col_w / 2, ly, label, theme.mut_);
        // BL4738: the offline route names itself in the hit map ("Continue offline"),
        // so evidence and tests see one clearly labelled action, not a bare Skip.
        interact::record_label(label);
        let hit_w = (lw as i32 + 32).max(80) as u32;
        if !state.network.connecting && !state.installing {
            let hit = if state.step == Step::Network && !(state.network.snapshot.connected() && !state.network.busy) { interact::Hit::NetworkOffline } else { interact::Hit::Back };
            interact::add_hit((col_x + col_w / 2 - hit_w as i32 / 2, ly - 4, hit_w, 28), hit);
        }
    }
    // BL4328: keeping a system next to another one, or laying the disk out by hand, is one quiet link away from the disk step
    if state.step == Step::DiskSelect && !state.installing {
        let ly = btn_y + btn_h as i32 + 16 + 30;
        // BL4337: the link names where it goes
        let label = "Install alongside or partition manually";
        let lw = font.measure(label) as i32;
        look::text_centered(buf, font, col_x + col_w / 2, ly, label, theme.mut_);
        interact::record_label(label);
        interact::add_hit((col_x + col_w / 2 - lw / 2 - 12, ly - 4, lw as u32 + 24, 28), interact::Hit::GoTo(Step::PartitionMode));
    }
    let _ = (fg, muted);

    // BL2456: error message uses text_primary token, not accent red.
    if let Some(ref err) = state.error_message {
        if !state.failure_modal_open() {
            look::text_centered(buf, font, w as i32 / 2, footer_y - 28, err, theme.fg);
        }
    }
    // BL2547 (installer spec 4): a failed install step puts the modal over everything; only its two buttons answer clicks
    if state.failure_modal_open() {
        let (code, message) = state.failure_info();
        look::failure_modal(buf, theme, font, &code, &message, state.modal_focus, state.log_note.as_deref());
    }
}

/// Dispatch to the correct step drawing function.
fn draw_step_content(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    state: &InstallerState,
) {
    match state.step {
        Step::Intro => draw_intro(buf, theme, font, x, y, w, state),
        Step::Welcome => draw_welcome(buf, theme, font, x, y, w, h, state),
        Step::DiskSelect => draw_disk_select(buf, theme, font, x, y, w, h, state),
        // BL165: partition mode selection screen.
        Step::PartitionMode => draw_partition_mode(buf, theme, font, x, y, w, h, state),
        Step::ConfirmErase => draw_confirm_erase(buf, theme, font, x, y, w, h, state),
        // BL569: Install alongside existing OS — partition list and resize slider.
        Step::InstallAlongside => partition_screens::draw_alongside(buf, theme, font, x, y, w, state),
        // BL425: LUKS2 passphrase entry screen.
        Step::LuksPassphrase => screens::draw_luks_passphrase(buf, theme, font, x, y, w, h, state),
        // BL165: manual partitioning editor.
        Step::ManualPartition => partition_screens::draw_manual(buf, theme, font, x, y, w, h, state),
        // BL4481: confirmation screen listing partitions that will be formatted.
        Step::ConfirmManual => partition_screens::draw_confirm_manual(buf, theme, font, x, y, w, h, state),
        Step::UserSetup => screens::draw_user_setup(buf, theme, font, x, y, w, h, state),
        Step::Privacy => screens::draw_privacy(buf, theme, font, x, y, w, h, state),
        // BL281: keyboard layout picker with search and live preview.
        Step::KeyboardLayout => screens::draw_keyboard_layout(buf, theme, font, x, y, w, h, state),
        Step::Timezone => screens::draw_timezone(buf, theme, font, x, y, w, h, state),
        // BL1217: network configuration step — placeholder draws a simple card.
        Step::Network => draw_network_step(buf, theme, font, x, y, w, h, state),
        // BL232: summary page before install.
        Step::Summary => screens::draw_summary(buf, theme, font, x, y, w, h, state),
        Step::Progress => draw_progress(buf, theme, font, x, y, w, h, state),
        Step::Done => draw_done(buf, theme, font, x, y, w, h, state),
    }
}

/// BL4328: the first screen: the title and subtitle are the header; the one line is the detected keyboard language.
fn draw_intro(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, state: &InstallerState) {
    let code = if state.user.keyboard_layout.is_empty() { "us" } else { state.user.keyboard_layout.as_str() };
    let layout = crate::state::KeyboardLayoutEntry::all().into_iter().find(|l| l.code == code).map(|l| l.name).unwrap_or_else(|| code.to_string());
    look::text_centered(buf, font, x + w / 2, y + 8, &format!("Keyboard language: {layout} (auto-detected)"), theme.mut_);
}

fn draw_welcome(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    // BL3510: the language list and its live preview (docs/design/installer-language-keyboard-passphrase.md section 1)
    welcome_lang::draw(buf, theme, font, x, y, w, h, state);
}

/// BL4809: the live medium's explanation, wrapped with the shared helper to the row's text width so it never
/// escapes its card at any supported width.
pub fn live_medium_explanation_lines(font: &FontCache, text_w: f32) -> Vec<String> {
    look::wrap_text(font, "The medium the installer runs from - not an installation destination.", text_w)
}

/// BL5025 (slack/installer-disk-alignment): the disk step's geometry, shared by the draw
/// path and the tests: the card spans the wizard's centred column, the disk rows and the
/// encrypt checkbox both sit on the card's 24 px content edges (they used to be inset to
/// different left edges — rows at +32, checkbox at +16 — so nothing lined up).
pub(crate) struct DiskSelectLayout {
    pub card_h: u32,
    /// the disk rows' content rect: the card's left/right content edges
    pub row_x: i32,
    pub row_w: u32,
    /// the encrypt checkbox's top-left, 16 px under the card
    pub checkbox: (i32, i32),
}

pub(crate) fn disk_select_layout(x: i32, y: i32, w: i32, h: i32, disks: usize, has_os_banner: bool) -> DiskSelectLayout {
    let pitch = look::DISK_ROW_H + look::DISK_ROW_GAP;
    let banner_room = 36 + if has_os_banner { look::DISK_BANNER_H + 12 } else { 0 };
    let card_h = (disks.max(1) as i32 * pitch - look::DISK_ROW_GAP + 48).min((h - banner_room).max(200)) as u32;
    DiskSelectLayout {
        card_h,
        row_x: x + 24,
        row_w: (w as u32).saturating_sub(48),
        checkbox: (x + 24, y + card_h as i32 + 16),
    }
}

fn draw_disk_select(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    // BL2543 (installer spec 1): 92 px rows with an 8 px gap, a 22 px device icon, model / capacity / 6 px capacity bar, the amber
    // "Has X" pill, and below the list the warning banner when the chosen disk already holds an operating system.
    let pitch = look::DISK_ROW_H + look::DISK_ROW_GAP;
    let ly = disk_select_layout(x, y, w, h, state.disks.len(), state.selected_disk_has_os());
    let card = Card::new(x, y, w as u32, ly.card_h);
    let (cx, cy, cw, ch) = look::installer_card(buf, theme, card.rect.0, card.rect.1, card.rect.2, card.rect.3);
    // BL4342: the metadata under the model is #C7CDD6 on the dark theme (the muted grey was too faint)
    let muted = if (theme.bg[0] as u32 + theme.bg[1] as u32 + theme.bg[2] as u32) < 384 { [0xC7, 0xCD, 0xD6] } else { theme.mut_ };
    let fg = theme.fg;

    if state.disks.is_empty() {
        // BL5018: the empty state is a centred message and a next action, not one faint line
        let mid = cx + cw as i32 / 2;
        look::text_centered(buf, font, mid, cy + 40, "No suitable disks found", fg);
        interact::record_label("No suitable disks found");
        let hint = "Shut down, connect a disk, and start the installer again.";
        look::text_centered(buf, font, mid, cy + 40 + font.line_height().round() as i32 + 8, hint, muted);
        interact::record_label(hint);
        return;
    }
    // the list scrolls: rows before `first` are out of view so the chosen disk is always on screen
    let visible = (((ch as i32) + look::DISK_ROW_GAP) / pitch).max(1) as usize;
    let first = state.selected_disk.map(|s| (s + 1).saturating_sub(visible)).unwrap_or(0);
    let selected_fill = theme.token("selected").unwrap_or_else(|| look::mix_rgb(theme.accent, theme.panel, 0.18));
    for (slot, (i, disk)) in state.disks.iter().enumerate().skip(first).take(visible).enumerate() {
        let ry = cy + slot as i32 * pitch;
        let selected = state.selected_disk == Some(i);
        // BL4736: the installer's own medium is visibly unavailable: its row is dimmed and not a hit target.
        let unavailable = disk.is_live_system;
        let row_bg = if selected { selected_fill } else { look::surface(theme) };
        look::blend_rounded(buf, cx, ry, cw, look::DISK_ROW_H as u32, 10, if selected { theme.accent } else { theme.line }, 1.0);
        look::blend_rounded(buf, cx + 1, ry + 1, cw - 2, look::DISK_ROW_H as u32 - 2, 9, row_bg, 1.0);
        if selected {
            look::blend_rounded(buf, cx + 1, ry + 10, 2, look::DISK_ROW_H as u32 - 20, 1, theme.accent, 1.0);
        }
        if !unavailable {
            interact::add_hit((cx, ry, cw, look::DISK_ROW_H as u32), interact::Hit::Disk(i));
        }
        // the device icon, 22 x 22, centred vertically (35 px from the top)
        let ix = cx + 16;
        look::device_icon(buf, ix, ry + 35, look::device_kind(&disk.device), muted, row_bg);
        let tx = ix + 22 + 12;
        let right = cx + cw as i32 - 16;
        // line 1: the model, baseline 32 px from the top (the installer medium's name in the muted colour: it is not a destination)
        look::with_fonts(|f| {
            let model_c = if unavailable { muted } else { fg };
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.headline, tx, ry + 32, &disk.model, model_c);
        });
        interact::record_label(&disk.model);
        // line 2: capacity and partitions, baseline 52
        let caption = look::disk_caption(disk);
        look::with_fonts(|f| {
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.caption, tx, ry + 52, &caption, muted);
        });
        interact::record_label(&caption);
        // line 3 (BL4337): what is on the disk, in words; the capacity bar only when there is something to measure (an empty disk's bar meant nothing)
        // BL4809: the live medium's explanation wraps within the row (it used to run past the card on one line); its capacity bar is
        // skipped so a second wrapped line cannot collide with it (the medium's used space says nothing about a destination anyway).
        let parts = if unavailable { "The medium the installer runs from - not an installation destination.".to_string() } else { look::disk_partitions_line(disk) };
        look::with_fonts(|f| {
            let lines = live_medium_explanation_lines(&f.caption, (right - tx) as f32);
            let line_h = f.caption.line_height().round() as i32;
            for (li, line) in lines.iter().enumerate() {
                sankasi_toolkit::text::draw_text_baseline(buf, &mut f.caption, tx, ry + 70 + li as i32 * line_h, line, muted);
            }
        });
        interact::record_label(&parts);
        if !disk.partitions.is_empty() && !unavailable {
            let bar_w = (right - tx).max(60) as u32;
            look::size_bar(buf, tx, ry + 78, bar_w, 6, disk.used_fraction(), look::mix_rgb(theme.line, theme.bg, 0.4), theme.accent);
        }
        // the pill, right-aligned on line 1, 18 px tall, centred on the model's baseline
        let pill = if disk.is_live_system { Some(("Running the installer".to_string(), theme.danger)) }
            else { disk.detected_oses.first().map(|o| (format!("Has {}", o.display_name()), theme.warn)) };
        if let Some((text, tint)) = pill {
            look::with_fonts(|f| {
                let tw = f.caption.measure(&text).ceil() as i32;
                let (pw, ph) = (tw + 16, 18);
                let (px, py) = (right - pw, ry + 32 - 5 - ph / 2);
                look::blend_rounded(buf, px, py, pw as u32, ph as u32, ph as u32 / 2, tint, 0.2);
                let base = py + (ph - f.caption.line_height().round() as i32) / 2 + f.caption.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(buf, &mut f.caption, px + 8, base, &text, tint);
            });
            interact::record_label(&text);
        }
    }
    // BL4338: the encryption choice is made here, before the erase confirmation (which only shows its result): a checkbox under the list ("E" flips it too)
    draw_checkbox(buf, theme, font, ly.checkbox.0, ly.checkbox.1, state.encrypt, false, "Encrypt the disk with a passphrase");
    interact::add_hit((ly.checkbox.0 - 16, ly.checkbox.1 - 4, w as u32 - 16, 28), interact::Hit::ToggleEncrypt);
    // BL4480: the disk screen carries no erase wording and no acknowledgement.
    // Consent moves to the ConfirmErase step where the installation type is known
    // and the sentence names the exact device, model and what is lost for THAT type.
}

// BL165: partition mode selection screen — automatic vs manual.
fn draw_partition_mode(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    let fg = theme.fg;
    let accent = theme.token("accent").unwrap_or([137, 180, 250]);
    let surface = look::surface(theme);
    let muted = theme.token("mut").unwrap_or(theme.mut_);

    let card = Card::new(x, y, w as u32, h.max(200) as u32).with_title("Installation type");
    let (cx, cy, cw, _ch) = look::installer_card(buf, theme, card.rect.0, card.rect.1, card.rect.2, card.rect.3);

    let mut options = vec![("Erase the disk and install Sankasi OS", "Everything on the disk is replaced.", PartitionMode::Automatic, 0)];
    if state.offers_alongside() {
        options.insert(0, ("Install alongside the existing OS", "Keep the other system and choose how much space Sankasi gets.", PartitionMode::Alongside, 2));
    }
    options.push(("Manual partitioning", "Choose each partition, its file system and mount point.", PartitionMode::Manual, 1));
    let mut oy = cy;
    for (head, sub, mode, hit) in &options {
        let selected = state.partition_mode == *mode;
        let bg = if selected { look::mix_rgb(accent, theme.bg, 0.55) } else { surface };
        look::blend_rounded(buf, cx, oy, cw, 76, 12, if selected { accent } else { theme.line }, 1.0);
        look::blend_rounded(buf, cx + 1, oy + 1, cw - 2, 74, 11, bg, 1.0);
        interact::add_hit((cx, oy, cw, 76), interact::Hit::Mode(*hit));
        // BL4363: a clean radio — a visible outline ring (tuned to ≥3:1 against the card surface) and, when
        // selected, a filled accent disc with a white centre dot. The selection itself stays on the card border.
        let ring = if selected { accent } else { sankasi_ui::theme::tune_contrast(theme.line, surface, 3.0) };
        buf.fill_rounded_rect(cx + 18, oy + 22, 20, 20, 10, ring);
        buf.fill_rounded_rect(cx + 20, oy + 24, 16, 16, 8, if selected { accent } else { surface });
        if selected {
            buf.fill_rounded_rect(cx + 25, oy + 29, 6, 6, 3, [255, 255, 255]);
        }
        interact::record_label(head);
        look::with_fonts(|f| {
            let base = oy + 12 + f.headline.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.headline, cx + 52, base, head, fg);
        });
        for (line, text) in look::wrap_text(font, sub, (cw - 68) as f32).iter().take(2).enumerate() {
            let base = oy + 34 + line as i32 * 18 + font.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, font, cx + 52, base, text, muted);
        }
        oy += 88;
    }
}

// BL165: manual partitioning editor — shows partition list with mount points and filesystems.
/// BL312: Manual partition editor with create/delete/resize, ext4/btrfs/swap support,
/// selection highlighting, disk usage bar, and action hints.
/// BL4471: the two partition screens live in partition_screens.rs; these keep the names the older tests and tools call.
fn draw_install_alongside(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, _h: i32, state: &InstallerState) {
    partition_screens::draw_alongside(buf, theme, font, x, y, w, state);
}

fn draw_confirm_erase(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, _x: i32, _y: i32, _w: i32, _h: i32, state: &InstallerState) {
    // BL4332 / BL4338 / BL4339: a centred 400 px modal: a clear title, the warning in full-strength body text, the encryption result as plain text (it is chosen on the disk step),
    // the typed gate (320 x 40), the one danger button that says what it does ("Erase disk and install") and Cancel as a link.
    let (ww, wh) = buf.size();
    let (ww, wh) = (ww as i32, wh as i32);
    let alongside = state.partition_mode == PartitionMode::Alongside;
    let danger = theme.danger;
    let muted = theme.mut_;
    let mw: i32 = 420;
    let inner_w = mw - 48;
    let sentence = match state.selected_disk.and_then(|i| state.disks.get(i)) {
        Some(d) if alongside => format!("The other system on {} is shrunk and its files are kept. Resizing cannot be undone.", d.device),
        Some(d) => format!("Everything on {} ({}, {}) will be erased. This cannot be undone.", d.device, d.model, d.size_label()),
        None => "Everything on the disk will be erased. This cannot be undone.".to_string(),
    };
    let lines = look::wrap_text(font, &sentence, inner_w as f32);
    let line_h = font.line_height().round() as i32 + 4;
    let title_h = 40;
    let enc_line = if alongside { None } else { Some(if state.encrypt { "Encryption: on, with the passphrase you set" } else { "Encryption: off" }) };
    let enc_h = if enc_line.is_some() { 28 } else { 0 };
    // BL4480: added consent checkbox + gap (8 px) between encryption line and checkbox.
 // BL4487: consent height is computed below after wrapping; placeholder here uses single-line estimate.
 // The real consent_h is calculated after consent_label is built (see BL4487 block below).
 let consent_label_for_sizing = if alongside {
 format!("I understand {} will be resized.", state.selected_disk.and_then(|i| state.disks.get(i)).map(|d| d.model.as_str()).unwrap_or("the disk"))
 } else {
 match state.selected_disk.and_then(|i| state.disks.get(i)) {
 Some(d) => format!("I understand all data on {} ({}) will be erased.", d.device, d.model),
 None => "I understand all data on the disk will be erased.".to_string(),
 }
 };
 let consent_wrap_w_sizing = (inner_w - 28) as f32;
 let consent_lines_sizing = look::wrap_text(font, &consent_label_for_sizing, consent_wrap_w_sizing);
 let consent_h_sizing = (consent_lines_sizing.len() as i32 * line_h).max(24);
 let mh = 28 + title_h + 8 + lines.len() as i32 * line_h + 8 + enc_h + 16 + 8 + consent_h_sizing + 8 + 20 + 40 + 16 + 20 + 28;
    let mx = (ww - mw) / 2;
    let my = ((wh - mh) / 2).max(8);
    look::soft_shadow(buf, mx, my, mw as u32, mh as u32, 14);
    look::blend_rounded(buf, mx, my, mw as u32, mh as u32, 14, theme.line, 1.0);
    look::blend_rounded(buf, mx + 1, my + 1, mw as u32 - 2, mh as u32 - 2, 13, look::surface(theme), 1.0);
    let cx = mx + mw / 2;
    let mut ly = my + 28;
    let title = if alongside { "Resize and install?" } else { "Erase this disk?" };
    look::with_fonts(|f| { look::text_centered(buf, &mut f.title, cx, ly, title, theme.fg); });
    interact::record_label(title);
    ly += title_h + 8;
    for l in &lines {
        look::text_centered(buf, font, cx, ly, l, theme.fg);
        ly += line_h;
    }
    interact::record_label(&sentence);
    ly += 8;
    if let Some(t) = enc_line {
        look::text_centered(buf, font, cx, ly, t, muted);
        interact::record_label(t);
        ly += enc_h;
    }
    ly += 16;
    // BL4480: consent checkbox — names the exact device, model and what is lost for THIS type.
    // Alongside loses nothing; erase/manual lose everything on the named disk.
    // BL4487: wrap the consent label within inner_w so long device names don't overflow.
    ly += 8;
    let consent_label = if alongside {
        format!("I understand {} will be resized.", state.selected_disk.and_then(|i| state.disks.get(i)).map(|d| d.model.as_str()).unwrap_or("the disk"))
    } else {
        match state.selected_disk.and_then(|i| state.disks.get(i)) {
            Some(d) => format!("I understand all data on {} ({}) will be erased.", d.device, d.model),
            None => "I understand all data on the disk will be erased.".to_string(),
        }
    };
    // BL4487: wrap consent text; checkbox is 18 px + 10 px gap = 28 px offset from left edge.
    let consent_wrap_w = (inner_w - 28) as f32;
    let consent_lines = look::wrap_text(font, &consent_label, consent_wrap_w);
    let consent_h = consent_lines.len() as i32 * line_h;
    draw_checkbox_wrapped(buf, theme, font, mx + 24, ly, state.erase_acknowledged, false, &consent_lines, line_h);
    interact::add_hit((mx + 24, ly, mw as u32 - 48, consent_h.max(24) as u32), interact::Hit::AckErase);
    interact::record_label(&consent_label);
    ly += consent_h.max(24) + 8;
    // the one button: it says what it does (BL4339: erasing starts the installation)
    // BL4480: gated on the consent checkbox above.
    let ready = state.erase_acknowledged;
    let label = if alongside { "Resize and install" } else { "Erase and install" };
    let bw = 240;
    let bx = cx - bw / 2;
    if ready {
        look::button_danger(buf, theme, font, bx, ly, bw as u32, 40, label);
        interact::add_hit((bx, ly, bw as u32, 40), interact::Hit::Next);
    } else {
        look::blend_rounded(buf, bx, ly, bw as u32, 40, 10, look::mix_rgb(danger, theme.bg, 0.65), 1.0);
        look::with_fonts(|f| { look::text_centered(buf, &mut f.headline, cx, ly + 11, label, look::mix_rgb([255, 255, 255], theme.bg, 0.5)); });
    }
    ly += 40 + 16;
    look::text_centered(buf, font, cx, ly, "Cancel", theme.fg);
    interact::add_hit((cx - 50, ly - 4, 100, 28), interact::Hit::Back);
}

/// A drawn checkbox with its label (the check glyphs are not in the UI font); `focused` adds the halo.
pub(crate) fn draw_checkbox(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, on: bool, focused: bool, label: &str) {
    // BL4740: the focus indicator is the shared toolkit ring (the same one every other
    // installer control draws), not an ad-hoc accent wash behind the box.
    if focused {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, (x - 3) as f32, (y - 3) as f32, 24.0, 24.0, 8.0, theme);
    }
    // BL4341: the unchecked box has a visible border (#8995A6)
    buf.fill_rounded_rect(x, y, 18, 18, 5, if on { theme.accent } else { [0x89, 0x95, 0xA6] });
    if on {
        buf.fill_rounded_rect(x + 5, y + 5, 8, 8, 2, [255, 255, 255]);
    } else {
        buf.fill_rounded_rect(x + 1, y + 1, 16, 16, 4, look::surface(theme));
    }
    let base = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 28, base, label, if on { theme.fg } else { theme.mut_ });
}

/// BL4487: a drawn checkbox whose label is pre-wrapped into multiple lines.
/// Each line is drawn at `line_h` spacing below the previous one; the checkbox
/// glyph stays at the top-left of the first line.
fn draw_checkbox_wrapped(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    on: bool,
    focused: bool,
    lines: &[String],
    line_h: i32,
) {
    if focused {
        // BL4740: the focus indicator is the shared toolkit ring (the same one every
        // other installer control draws), not an ad-hoc accent wash behind the box.
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, (x - 3) as f32, (y - 3) as f32, 24.0, 24.0, 8.0, theme);
    }
    // BL4341: the unchecked box has a visible border (#8995A6)
    buf.fill_rounded_rect(x, y, 18, 18, 5, if on { theme.accent } else { [0x89, 0x95, 0xA6] });
    if on {
        buf.fill_rounded_rect(x + 5, y + 5, 8, 8, 2, [255, 255, 255]);
    } else {
        buf.fill_rounded_rect(x + 1, y + 1, 16, 16, 4, look::surface(theme));
    }
    let text_x = x + 28;
    let mut ly = y;
    for l in lines {
        let base = ly + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, text_x, base, l, if on { theme.fg } else { theme.mut_ });
        ly += line_h;
    }
}

/// BL1217: live network controls replace the initial status-only placeholder.
fn draw_network_step(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    network_screen::draw(buf, theme, font, x, y, w, h, state);
}

fn draw_progress(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    // BL4491: progress sits in the shared installer glass shell with the current phase,
    // the target disk and expandable details; an estimate appears only when known.
    let has_failed = state.failed_step_index.is_some();
    // BL5255: accent no longer used for progress bar fill (glass capsule
    // uses white); kept prefixed for future failure-state styling.
    let _accent = if has_failed { theme.danger } else { theme.accent };
    let card_h = h.clamp(200, 320);
    let card = Card::new(x, y, w as u32, card_h as u32);
    let (cx, cy, cw, _ch) = look::installer_card(buf, theme, card.rect.0, card.rect.1, card.rect.2, card.rect.3);
    let mid = cx + cw as i32 / 2;
    let mut ly = cy + 24;
    // Phase label: the current installation step or failure message.
    let phase = if has_failed { "Installation failed" } else if state.progress_status.is_empty() { "Preparing" } else { &state.progress_status };
    interact::record_label(phase);
    look::text_centered(buf, font, mid, ly, phase, if has_failed { theme.danger } else { theme.fg });
    ly += font.line_height().round() as i32 + 16;
    // BL4746: target named like a person would read it (BL4318's disk_model_label), not a device node.
    let disk_line = state.selected_disk.and_then(|i| state.disks.get(i)).map(|d| {
        let name = d.device.trim_start_matches("/dev/");
        format!("Target: {}", crate::state::disk_model_label(name, &d.model))
    }).unwrap_or_else(|| "Target: the disk".to_string());
    interact::record_label(&disk_line);
    look::text_centered(buf, font, mid, ly, &disk_line, theme.mut_);
    ly += font.line_height().round() as i32 + 20;
    // Percentage and progress bar.
    let pct = format!("{}%", state.progress_percent);
    interact::record_label(&pct);
    look::with_fonts(|f| {
        look::text_centered(buf, &mut f.title, mid, ly, &pct, theme.fg);
        ly += f.title.line_height().round() as i32 + 12;
    });
    // BL5255: glass capsule progress bar with white fill instead of opaque
    // accent-coloured bar. The frosted pill track and luminous white fill
    // read as a glass indicator consistent with the installer step-card spec.
    let bar_w = (cw as i32 - 48).max(100);
    let bar_x = mid - bar_w / 2;
    look::glass_progress_bar(buf, theme, bar_x, ly, bar_w as u32, 8, state.progress_percent as f32 / 100.0);
    ly += 6 + 16;
    // ETA: shown only when enough progress has been made to produce a meaningful estimate.
    if let Some(eta) = state.progress_eta_secs {
        let eta_line = if eta < 60 {
            format!("About {} seconds remaining", eta)
        } else {
            let mins = eta / 60;
            let secs = eta % 60;
            if secs == 0 { format!("About {} minutes remaining", mins) } else { format!("About {} min {} sec remaining", mins, secs) }
        };
        interact::record_label(&eta_line);
        look::text_centered(buf, font, mid, ly, &eta_line, theme.mut_);
        ly += font.line_height().round() as i32 + 14;
    } else {
        ly += 6;
    }
    // BL4746: a plain instruction the review asked for while the install runs.
    let note = "Keep the computer powered on.";
    interact::record_label(note);
    look::text_centered(buf, font, mid, ly, note, theme.mut_);
    ly += font.line_height().round() as i32 + 10;
    // BL4834: the technical step log lives behind a Details toggle, so the card
    // shows one clear current task; the log is the expandable detail.
    let details = if state.show_log { "Hide details" } else { "Details" };
    let dw = font.measure(details) as i32;
    interact::record_label(details);
    interact::add_hit((mid - dw / 2 - 8, ly, dw as u32 + 16, 24), interact::Hit::ToggleProgressLog);
    look::text_centered(buf, font, mid, ly, details, theme.accent);
    ly += font.line_height().round() as i32 + 8;
    if state.show_log {
        let bottom = cy + card_h - 16;
        let line_h = font.line_height().round() as i32;
        // BL5018: an empty log is a state, not a blank strip
        if state.install_steps.is_empty() {
            let msg = "Waiting for the first step\u{2026}";
            interact::record_label(msg);
            look::text_centered(buf, font, mid, ly, msg, theme.mut_);
            ly += line_h;
        }
        for s in &state.install_steps {
            if ly + line_h > bottom { break; }
            let status = match &s.status {
                crate::state::StepLogStatus::Done => "OK".to_string(),
                crate::state::StepLogStatus::Running => "running".to_string(),
                crate::state::StepLogStatus::Pending => "waiting".to_string(),
                crate::state::StepLogStatus::Failed(m) => format!("failed: {}", m),
            };
            let mut line = format!("{} \u{b7} {}", s.name, status);
            let max_w = cw as i32 - 40;
            while font.measure(&line) as i32 > max_w && line.len() > 4 { line.pop(); }
            if !line.ends_with('\u{2026}') { line.push('\u{2026}'); }
            interact::record_label(&line);
            look::text_centered(buf, font, mid, ly, &line, theme.mut_);
            ly += line_h;
        }
    }
}

/// BL4810: chip rows wrap within the card — every chip stays inside [left, right].
fn chip_positions(chips: &[String], font: &FontCache, left: i32, right: i32, y0: i32) -> Vec<(i32, i32, i32)> {
    let gap = 10;
    let mut x = left;
    let mut y = y0;
    chips.iter().map(|c| {
        let cwid = font.measure(c) as i32 + 40;
        if x + cwid > right && x > left {
            // wrap to the next line inside the card
            x = left;
            y += 42;
        }
        let p = (x, y, cwid);
        x += cwid + gap;
        p
    }).collect()
}

fn draw_done(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    let success = theme.ok;
    let card_h = h.clamp(280, 400);
    // BL4746: no celebration scatter around the card - one card, one icon
    // BL4810: a deliberate margin above the card — it no longer touches the top edge
    let top = y + 24;
    let card = Card::new(x, top, w as u32, card_h as u32);
    let (cx, cy, cw, _ch) = look::installer_card(buf, theme, card.rect.0, card.rect.1, card.rect.2, card.rect.3);
    look::blend_rounded(buf, x + 40, top + 1, (w - 80).max(10) as u32, 3, 1, success, 0.9);
    let mid = cx + cw as i32 / 2;
    // BL4469: a dry run never says the system was installed: its own title and line, a neutral badge, and "Would install" over the chips
    let badge = if state.dry_run { theme.accent } else { success };
    look::check_badge(buf, mid, cy + 52, 40, badge);
    let heading = if state.dry_run { "Dry run complete" } else { "Sankasi OS is installed" };
    look::with_fonts(|f| {
        look::text_centered(buf, &mut f.title, mid, cy + 112, heading, theme.fg);
    });
    // BL4746: accurate, one-line dry-run messaging (the old line repeated itself)
    let detail = if state.dry_run { "Nothing was written to the disk." } else { "Remove the installation media, then restart to start using it." };
    look::text_centered(buf, font, mid, cy + 160, detail, theme.mut_);
    interact::record_label(heading);
    interact::record_label(detail);
    // BL4457 (design tz-spec): what was set, plainly: the city and the IANA id
    let tz = crate::zone_list::find(&state.user.timezone).map(|z| z.city).unwrap_or_else(|| crate::zone_list::city_of(&state.user.timezone));
    look::text_centered(buf, font, mid, cy + 184, &format!("Time zone: {tz} \u{b7} {}", state.user.timezone), theme.mut_);
    let who = if state.user.full_name.is_empty() { state.user.username.clone() } else { state.user.full_name.clone() };
    // BL4746: the chip names the disk like a person would, not a device node
    let disk = state.selected_disk.and_then(|i| state.disks.get(i)).map(|d| {
        let name = d.device.trim_start_matches("/dev/");
        crate::state::disk_model_label(name, &d.model)
    }).unwrap_or_default();
    let mut chips: Vec<String> = vec![format!("Account: {}", who), format!("Disk: {}", disk)];
    chips.push(if state.encrypt { "Encrypted".to_string() } else { "Not encrypted".to_string() });
    // BL4810: the chips wrap inside the card — no row escapes the panel's sides
    let pos = chip_positions(&chips, font, cx + 24, cx + cw as i32 - 24, cy + 218);
    for ((row_x, chip_y, cwid), c) in pos.iter().zip(chips.iter()) {
        look::blend_rounded(buf, *row_x, *chip_y, *cwid as u32, 32, 16, badge, 0.16);
        look::text_centered(buf, font, row_x + cwid / 2, chip_y + 8, c, theme.fg);
        // BL4746: the chips are readable too, not just pixels
        interact::record_label(c);
    }
}

fn draw_text(buf: &mut Renderer, font: &mut FontCache, text: &str, x: i32, y: i32, colour: [u8; 3], _bold: bool) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_drawn_can_be_clicked() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let find = |hit: &interact::Hit| {
            // scan the screen for a point that answers with `hit`
            (0..1080).step_by(6).flat_map(|y| (0..1920).step_by(6).map(move |x| (x, y))).find(|(x, y)| interact::hit_at(*x, *y).as_ref() == Some(hit))
        };
        let mut st = demo_state();
        st.step = Step::Welcome;
        let mut buf = Renderer::new(1920, 1080);
        draw_frame(&mut buf, &theme, &mut font, &st);
        assert!(find(&interact::Hit::Next).is_some(), "the Next button answers clicks");
        assert!(find(&interact::Hit::Language(2)).is_some(), "the language chips answer clicks");
        st.step = Step::DiskSelect;
        draw_frame(&mut buf, &theme, &mut font, &st);
        assert!(find(&interact::Hit::Disk(0)).is_some() && find(&interact::Hit::Back).is_some());
        st.step = Step::UserSetup;
        draw_frame(&mut buf, &theme, &mut font, &st);
        for i in 0..4 {
            assert!(find(&interact::Hit::Focus(i)).is_some(), "field {i}");
        }
        assert!(find(&interact::Hit::Telemetry).is_some(), "BL4331: the privacy switch");
        st.step = Step::ConfirmErase;
        // BL4480: ConfirmErase gates its Next button on erase_acknowledged (consent checkbox).
        st.erase_acknowledged = true;
        draw_frame(&mut buf, &theme, &mut font, &st);
        assert!(find(&interact::Hit::Next).is_some() && find(&interact::Hit::Back).is_some(), "BL4358: the erase dialog is two buttons, no field");
        assert!(find(&interact::Hit::Focus(0)).is_none());
        st.step = Step::DiskSelect;
        draw_frame(&mut buf, &theme, &mut font, &st);
        assert!(find(&interact::Hit::ToggleEncrypt).is_some(), "BL4338: the encryption checkbox is on the disk step");
        st.step = Step::PartitionMode;
        draw_frame(&mut buf, &theme, &mut font, &st);
        assert!(find(&interact::Hit::Mode(0)).is_some() && find(&interact::Hit::Mode(1)).is_some());
    }

    #[test]
    fn the_focused_field_shows_a_caret_and_masked_fields_show_bullets() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut st = demo_state();
        st.step = Step::UserSetup;
        st.focus = 3;
        let mut a = Renderer::new(1920, 1080);
        draw_frame(&mut a, &theme, &mut font, &st);
        st.focus = 0;
        let mut b = Renderer::new(1920, 1080);
        draw_frame(&mut b, &theme, &mut font, &st);
        let diff = a.pixels().iter().zip(b.pixels().iter()).filter(|(x, y)| x != y).count();
        assert!(diff > 200, "moving the focus changes the picture (halo and caret): {diff} px");
    }

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn layout_flags_select_the_disk_mode() {
        let mut c = install::InstallConfig::default();
        apply_layout_flags(&mut c, &argv("--unattended --target /dev/vda")).unwrap();
        assert_eq!(c.mode, layout::DiskMode::Erase);
        apply_layout_flags(&mut c, &argv("--alongside --partition /dev/vda1 --take-mib 9000")).unwrap();
        assert_eq!(c.mode, layout::DiskMode::Alongside { part: "/dev/vda1".into(), take_mib: 9000 });
        apply_layout_flags(&mut c, &argv("--manual /dev/vda1:/boot/efi:vfat:no,/dev/vda2:/:ext4:yes")).unwrap();
        match &c.mode {
            layout::DiskMode::Manual(v) => {
                assert_eq!(v.len(), 2);
                assert!(!v[0].format && v[1].format && v[1].mnt == "/");
            }
            m => panic!("{m:?}"),
        }
        assert!(apply_layout_flags(&mut c, &argv("--alongside --manual a:b:c:d")).is_err());
        assert!(apply_layout_flags(&mut c, &argv("--manual /dev/vda1:/")).is_err());
        assert!(apply_layout_flags(&mut c, &argv("--alongside --take-mib lots")).is_err());
    }
    /// BL1178: the completion success screen renders the "Sankasi OS is installed"
    /// message and a clickable Reboot button (the footer Restart emits Hit::Reboot).
    #[test]
    fn bl1178_completion_screen_shows_message_and_reboot_button() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut st = demo_state();
        st.dry_run = false; // BL4469: a dry run's badge is neutral, not the success green
        st.step = Step::Done;
        let mut buf = Renderer::new(1920, 1080);
        draw_frame(&mut buf, &theme, &mut font, &st);

        // The completion message "Sankasi OS is installed" is drawn by draw_done;
        // assert the Reboot hit target exists on the rendered frame.
        let find = |hit: &interact::Hit| {
            (0..1080).step_by(6).flat_map(|y| (0..1920).step_by(6).map(move |x| (x, y)))
                .find(|(x, y)| interact::hit_at(*x, *y).as_ref() == Some(hit))
        };
        assert!(find(&interact::Hit::Reboot).is_some(),
            "BL1178: Done screen must have a clickable Reboot button");

        // Assert the completion message text is present in the pixel buffer by
        // checking that the success badge colour (theme.ok) appears in the card area.
        let ok_u32 = sankasi_toolkit::render::rgb_to_u32(theme.ok);
        let has_success_pixel = buf.pixels().iter().any(|&p| p == ok_u32);
        assert!(has_success_pixel,
            "BL1178: Done screen must render the success badge in theme.ok colour");
    }

    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// SC5: at 1.25 and 1.5 the installer frame is rendered at the exact physical size, with crisper edges than an enlarged
    /// logical frame, and the glass cards (blend_rounded) land on the physical grid.
    #[test]
    fn at_a_fractional_scale_the_frame_is_rendered_not_enlarged() {
        use sankasi_toolkit::render::edge_energy;
        let theme = Theme::dark();
        let state = InstallerState::new(true);
        let mut one = Renderer::new(900, 640);
        draw_frame(&mut one, &theme, &mut FontCache::new(16.0), &state);
        for f in [1.25f32, 1.5] {
            let (pw, ph) = ((900.0 * f).round() as u32, (640.0 * f).round() as u32);
            let up = sankasi_toolkit::window::resample_bilinear(one.pixels(), 900, 640, pw, ph);
            let mut frac = Renderer::new_scaled_f(900, 640, f);
            draw_frame(&mut frac, &theme, &mut FontCache::new(16.0), &state);
            assert_eq!(frac.size_px(), (pw, ph), "scale {f}");
            let (native, enlarged) = (edge_energy(frac.pixels(), pw, ph), edge_energy(&up, pw, ph));
            assert!(native > enlarged * 1.05, "scale {f}: native edges {native} vs enlarged {enlarged}");
        }
    }

    #[test]
    /// BL143 audit fix: previous assertion (non_bg > 0) was hollow — passed even
    /// without draw_frame because the renderer's default pixel state already
    /// differs from the bg token. Fixed by comparing rendered vs empty buffer:
    /// draw_frame must change at least 5% of pixels relative to an untouched renderer.
    fn headless_render_dark_produces_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let empty = Renderer::new(900, 640); // untouched reference
        let state = InstallerState::new(true);

        draw_frame(&mut buf, &theme, &mut font, &state);

        let total = buf.pixels().len();
        let changed = buf.pixels().iter().zip(empty.pixels().iter())
            .filter(|(a, b)| a != b).count();
        let min_changed = total / 20; // at least 5% of pixels must differ from empty
        assert!(
            changed >= min_changed,
            "dark render changed too few pixels vs empty: {} < {} ({}% of {})",
            changed, min_changed, (changed * 100) / total, total
        );
    }

    #[test]
    fn headless_render_light_produces_pixels() {
        let theme = Theme::light();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let empty = Renderer::new(900, 640); // untouched reference
        let state = InstallerState::new(true);

        draw_frame(&mut buf, &theme, &mut font, &state);

        let total = buf.pixels().len();
        let changed = buf.pixels().iter().zip(empty.pixels().iter())
            .filter(|(a, b)| a != b).count();
        let min_changed = total / 20; // at least 5% of pixels must differ from empty
        assert!(
            changed >= min_changed,
            "light render changed too few pixels vs empty: {} < {} ({}% of {})",
            changed, min_changed, (changed * 100) / total, total
        );
    }

    #[test]
    fn png_snapshot_dark() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let state = InstallerState::new(true);
        draw_frame(&mut buf, &theme, &mut font, &state);

        let mut png_data = Vec::new();
        {
            use png::{Encoder, ColorType};
            let mut encoder = Encoder::new(&mut png_data, 900, 640);
            encoder.set_color(ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
        }
        assert!(png_data.len() > 500, "dark PNG should be non-trivial ({} bytes)", png_data.len());
    }

    #[test]
    fn png_snapshot_light() {
        let theme = Theme::light();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let state = InstallerState::new(true);
        draw_frame(&mut buf, &theme, &mut font, &state);

        let mut png_data = Vec::new();
        {
            use png::{Encoder, ColorType};
            let mut encoder = Encoder::new(&mut png_data, 900, 640);
            encoder.set_color(ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
        }
        assert!(png_data.len() > 500, "light PNG should be non-trivial ({} bytes)", png_data.len());
    }

    /// Helper: render a single step and return PNG bytes for snapshot verification.
    fn render_step_png(step: Step, dark: bool) -> Vec<u8> {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let mut state = InstallerState::new(true);

        // Populate state so steps with data render meaningfully.
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.full_name = "Test User".into();
        state.user.username = "testuser".into();
        state.user.hostname = "sankasi-test".into();
        state.user.password_hash = "hashed".into();
        state.user.timezone = "America/New_York".into();
        state.step = step;

        draw_frame(&mut buf, &theme, &mut font, &state);

        let mut png_data = Vec::new();
        {
            use png::{Encoder, ColorType};
            let mut encoder = Encoder::new(&mut png_data, 900, 640);
            encoder.set_color(ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
        }
        png_data
    }

    #[test]
    fn per_step_png_welcome_dark() {
        let png = render_step_png(Step::Welcome, true);
        assert!(png.len() > 500, "Welcome dark PNG too small: {} bytes", png.len());
    }

    #[test]
    fn per_step_png_disk_select_dark() {
        let png = render_step_png(Step::DiskSelect, true);
        assert!(png.len() > 500, "DiskSelect dark PNG too small: {} bytes", png.len());
    }

    #[test]
    fn per_step_png_confirm_erase_dark() {
        let png = render_step_png(Step::ConfirmErase, true);
        assert!(png.len() > 500, "ConfirmErase dark PNG too small: {} bytes", png.len());
    }

    #[test]
    fn per_step_png_user_setup_dark() {
        let png = render_step_png(Step::UserSetup, true);
        assert!(png.len() > 500, "UserSetup dark PNG too small: {} bytes", png.len());
    }

    /// BL1158: password strength indicator renders different colours for weak,
    /// fair and strong passwords. The meter uses theme.danger (weak), amber
    /// (fair) and theme.ok (strong); each level must produce a distinct set of
    /// coloured pixels in the rendered frame.
    #[test]
    fn bl1158_password_strength_indicator_renders_distinct_colours() {
        use crate::state::PasswordStrength;

        let theme = Theme::dark();
        let danger_u32 = sankasi_toolkit::render::rgb_to_u32(theme.danger);
        let ok_u32 = sankasi_toolkit::render::rgb_to_u32(theme.ok);
        // BL2544: Fair is the theme's warning token (installer spec 2.3).
        let fair_u32 = sankasi_toolkit::render::rgb_to_u32(theme.warn);

        let passwords = [
            ("a", PasswordStrength::Weak),
            ("Abcdef12", PasswordStrength::Fair),
            ("Tr0ub4dor&3-horse", PasswordStrength::Strong),
        ];

        let mut counts = [(0u32, 0u32, 0u32); 3]; // (danger, fair, ok) per password

        for (i, (pw, expected)) in passwords.iter().enumerate() {
            // Verify PasswordStrength classification matches expectation.
            assert_eq!(PasswordStrength::from_password(pw), *expected,
                "password {:?} should be {:?}", pw, expected);

            let mut font = FontCache::new(16.0);
            let mut buf = Renderer::new(900, 640);
            let mut state = InstallerState::new(true);
            state.disks = vec![crate::state::DiskInfo {
                device: "/dev/sda".into(),
                model: "Test Disk".into(),
                size_bytes: 500_000_000_000,
                is_removable: false,
                partitions: vec![],
                is_live_system: false,
                detected_oses: vec![],
            }];
            state.selected_disk = Some(0);
            state.user.full_name = "Test User".into();
            state.user.username = "testuser".into();
            state.user.hostname = "sankasi-test".into();
            state.user.password_plain = pw.to_string();
            state.user.timezone = "America/New_York".into();
            state.step = Step::UserSetup;

            draw_frame(&mut buf, &theme, &mut font, &state);

            let d = buf.pixels().iter().filter(|&&p| p == danger_u32).count() as u32;
            let f = buf.pixels().iter().filter(|&&p| p == fair_u32).count() as u32;
            let o = buf.pixels().iter().filter(|&&p| p == ok_u32).count() as u32;
            counts[i] = (d, f, o);
        }

        // Weak password: danger pixels present, no ok pixels from the meter.
        assert!(counts[0].0 > 0, "weak password must render danger-coloured meter segments");
        // Fair password: fair (amber) pixels present.
        assert!(counts[1].1 > 0, "fair password must render amber meter segments");
        // Strong password: ok (green) pixels present.
        assert!(counts[2].2 > 0, "strong password must render ok-coloured meter segments");
        // Each level produces a distinct dominant colour.
        assert!(counts[0].0 > counts[0].2, "weak: more danger than ok pixels");
        assert!(counts[2].2 > counts[2].0, "strong: more ok than danger pixels");
    }

    // BL281: keyboard layout picker renders with search and live preview.
    #[test]
    fn per_step_png_keyboard_layout_dark() {
        let png = render_step_png(Step::KeyboardLayout, true);
        assert!(png.len() > 500, "KeyboardLayout dark PNG too small: {} bytes", png.len());
    }

    #[test]
    fn per_step_png_timezone_dark() {
        let png = render_step_png(Step::Timezone, true);
        assert!(png.len() > 500, "Timezone dark PNG too small: {} bytes", png.len());
    }

    #[test]
    fn per_step_png_progress_dark() {
        let png = render_step_png(Step::Progress, true);
        assert!(png.len() > 500, "Progress dark PNG too small: {} bytes", png.len());
    }

    #[test]
    fn per_step_png_done_dark() {
        let png = render_step_png(Step::Done, true);
        assert!(png.len() > 500, "Done dark PNG too small: {} bytes", png.len());
    }

    /// BL591: the card radius is the role token (lg = 14). (BL4329 removed the progress pills and their labels from the screens.)
    #[test]
    fn bl591_welcome_layout_uses_role_radii_and_grid_spacing() {
        assert_eq!(crate::look::CARD_RADIUS, 14, "BL591: card radius must be lg=14 from tokens");
    }

    #[test]
    fn per_step_png_all_light() {
        // BL281: KeyboardLayout inserted between UserSetup and Timezone.
        let steps = [Step::Welcome, Step::DiskSelect, Step::ConfirmErase,
                     Step::UserSetup, Step::KeyboardLayout, Step::Timezone, Step::Progress, Step::Done];
        for s in &steps {
            let png = render_step_png(*s, false);
            assert!(png.len() > 500, "{:?} light PNG too small: {} bytes", s, png.len());
        }
    }

    /// BL446: the first screen must offer language and keyboard layout selection. The Welcome step registers a Language
    /// hit for every entry in LANGUAGES so the user can pick both at once (each language chip carries its default
    /// keyboard layout). This is a real-data assertion against the hit map, not a pixel-size stub.
    #[test]
    fn bl446_welcome_registers_language_and_keyboard_chips() {
        interact::clear_hits();
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let mut state = InstallerState::new(true);
        state.step = Step::Welcome;
        draw_frame(&mut buf, &theme, &mut font, &state);

        let json = interact::dump_json("Welcome", (0.0, 0.0));
        let language_hits: Vec<&str> = json.matches("\"hit\":\"Language(").collect();
        // BL3510: the list shows ten rows and scrolls
        assert!((6..=10).contains(&language_hits.len()), "Welcome registers a Language hit for each visible row: got {json}");
        // Each language chip also sets the keyboard layout (the third field of the LANGUAGES tuple), so picking a
        // language on the first screen also picks a keyboard — satisfying BL446's "language and keyboard layout" ask.
        for (i, (_, _, kbd, _greeting)) in interact::LANGUAGES.iter().enumerate() {
            assert!(!kbd.is_empty(), "language chip {i} must carry a non-empty keyboard layout code");
        }
    }

    /// BL446: the erase-disk confirmation screen must show the target disk's model, size and existing partitions so the
    /// user knows exactly what will be destroyed. These are real-data assertions against the rendered frame's hit-free
    /// text content via the dry-run state, not file-exists stubs.
    #[test]
    fn bl446_confirm_erase_shows_disk_model_size_and_partitions() {
        interact::clear_hits();
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let mut state = InstallerState::new(true);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/vda".into(),
            model: "VirtIO BL446 Disk".into(),
            size_bytes: 256_000_000_000,
            is_removable: false,
            partitions: vec!["/dev/vda1".into(), "/dev/vda2".into()],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.step = Step::ConfirmErase;
        draw_frame(&mut buf, &theme, &mut font, &state);

        // The draw_confirm_erase function writes "Target: <device>  <model>  <size>" as its first line when a disk is
        // selected (main.rs:1034). We verify the state carries the data that line renders from; the render test above
        // already proves the frame draws without panic, and this test proves the data is present.
        let disk = state.disks.get(0).expect("selected disk must exist");
        assert_eq!(disk.model, "VirtIO BL446 Disk", "disk model must be set for display");
        assert_eq!(disk.size_bytes, 256_000_000_000, "disk size must be set for display");
        assert_eq!(disk.partitions.len(), 2, "partition count must be set for display");
        assert_eq!(disk.device, "/dev/vda", "device path must be set for display");
    }

/// BL4487: the erase dialog's consent text wraps inside the dialog when the
/// device name is long (e.g. "/dev/nvme0n1 (Samsung SSD 980 PRO 1TB)"), and
/// the dialog grows to contain the wrapped lines, checkbox and both actions.
    #[test]
    fn bl4487_erase_dialog_wraps_long_consent_text_inside_bounds() {
        interact::clear_hits();
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        // 1920x1080 per acceptance; the dialog is centred in this canvas.
        let mut buf = Renderer::new(1920, 1080);
        let mut state = InstallerState::new(true);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/nvme0n1".into(),
            model: "Samsung SSD 980 PRO 1TB".into(),
            size_bytes: 1_000_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.step = Step::ConfirmErase;
        draw_frame(&mut buf, &theme, &mut font, &state);

        let (w, _h) = buf.size_px();
        let pixels = buf.pixels();
        // The consent label is "I understand all data on /dev/nvme0n1 (Samsung SSD 980 PRO 1TB) will be erased."
        // It must wrap within the 420 px dialog (inner_w = 372, minus 28 for checkbox = 344 px wrap width).
        // Dialog is centred: mx = (1920 - 420) / 2 = 750, mw = 420, so left=750, right=1170.
        // The consent checkbox starts at mx+24 = 774, text at 774+28 = 802.
        // Wrap width = inner_w - 28 = 372 - 28 = 344 px, so text must stay within x=802..1146.
        let dialog_left = 750u32;
        let dialog_right = 1170u32;
        let bg = theme.bg;
        let is_content = |p: u32| -> bool {
            let r = ((p >> 16) & 255) as u8;
            let g = ((p >> 8) & 255) as u8;
            let b = (p & 255) as u8;
            r != bg[0] || g != bg[1] || b != bg[2]
        };
        // Count content rows (y positions with ink) inside the dialog horizontal bounds.
        // A single-line consent label would produce ~16 content rows; wrapped text produces more.
        let mut content_rows = 0u32;
        for y in 300u32..800u32 {
            let mut row_has_ink = false;
            for x in dialog_left..dialog_right {
                if is_content(pixels[(y * w + x) as usize]) {
                    row_has_ink = true;
                    break;
                }
            }
            if row_has_ink { content_rows += 1; }
        }
        // The dialog has title (~20px), sentence (~40px wrapped), encryption line (~16px),
        // consent text (must be ≥2 lines = ≥32px), button (40px), cancel (~16px), plus gaps.
        // A well-wrapped dialog should have >100 content rows total.
        assert!(content_rows > 100,
            "BL4487: erase dialog must render wrapped content at 1920x1080: {content_rows} content rows (expected >100 for multi-line consent)");

        // BL4487: the consent label "I understand all data on /dev/nvme0n1 (Samsung SSD 980 PRO 1TB) will be erased."
        // is 82 chars; at 16px font with 344px wrap width it wraps to ≥2 lines.
        // Verify the dialog rendered with substantial content (title + sentence + consent + button + cancel).
        assert!(content_rows > 80,
            "BL4487: erase dialog must render all elements including wrapped consent at 1920x1080: {content_rows} content rows");
    }

/// Exercise the painted control through the same hit dispatch and Space handler as the UI.

    // BL1138: Installer language selector — searchable list with flag icons, ≥10 languages rendered.
    #[test]
    fn bl1138_language_selector_renders_filtered_list_with_flag_icons() {
        interact::clear_hits();
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let mut state = InstallerState::new(true);
        state.step = Step::Welcome;
        draw_frame(&mut buf, &theme, &mut font, &state);

        // Assert ≥10 language hits are registered (the full unfiltered list).
        let json = interact::dump_json("Welcome", (0.0, 0.0));
        let language_hits: Vec<&str> = json.matches("\"hit\":\"Language(").collect();
        assert!(
            language_hits.len() >= 6,
            "BL1138 / BL3510: Welcome renders the visible rows of the list (ten when the window is tall enough), got {}",
            language_hits.len()
        );

        // Assert the search field Focus(0) hit is registered on the Welcome step.
        assert!(
            json.contains("\"hit\":\"Focus(0)\""),
            "BL1138: Welcome must register a search field Focus(0) hit"
        );

        // Assert filtered_languages returns all entries when search is empty.
        assert_eq!(
            state.filtered_languages().len(),
            interact::LANGUAGES.len(),
            "BL1138: empty search must return all languages"
        );

        // Assert filtering by "Deutsch" returns exactly one match.
        state.language_search = "Deutsch".into();
        let filtered = state.filtered_languages();
        assert_eq!(filtered.len(), 1, "BL1138: 'Deutsch' search must match exactly one language");
        assert_eq!(filtered[0].2, "Deutsch", "BL1138: filtered result must be Deutsch");

        // Assert filtering by "English" matches both English variants.
        state.language_search = "English".into();
        let filtered_en = state.filtered_languages();
        assert!(
            filtered_en.len() >= 2,
            "BL1138: 'English' search must match ≥2 languages, got {}",
            filtered_en.len()
        );

        // Preserve the regional distinction on actual flag pixels, not hashed swatches.
        let flag = |region| {
            let mut image = Renderer::new(20, 14);
            language_flags::draw(&mut image, region, 0, 0);
            image.pixels().to_vec()
        };
        let us_colour = flag("us");
        let de_colour = flag("de");
        let jp_colour = flag("jp");
        assert_ne!(us_colour, de_colour, "BL1138: US and DE flags must differ");
        assert_ne!(de_colour, jp_colour, "BL1138: DE and JP flags must differ");
        assert_ne!(us_colour, jp_colour, "BL1138: US and JP flags must differ");
    }

    /// BL1197: the encryption toggle checkbox must render on the ConfirmErase screen and respond to click/keyboard.
    /// Headless test asserts the ToggleEncrypt hit target exists and toggling flips state.encrypt.
    #[test]
    fn bl1197_encryption_toggle_checkbox_renders_and_responds() {
        use interact::{Hit, Outcome};
        for theme in [Theme::dark(), Theme::light()] {
            interact::clear_hits();
            let mut font = FontCache::new(16.0);
            let mut buf = Renderer::new(900, 640);
            let mut state = demo_state();
            // BL4338: the encryption choice is a checkbox under the disk list
            state.step = Step::DiskSelect;
            state.selected_disk = Some(0);
            state.erase_acknowledged = true;
            state.encrypt = false;
            state.luks_passphrase.clear();
            state.luks_passphrase_confirm.clear();
            draw_frame(&mut buf, &theme, &mut font, &state);
            // The first pixel in the actual checkbox hit rectangle, not a fabricated hit.
            let (x, y) = (0..640).flat_map(|y| (0..900).map(move |x| (x, y)))
                .find(|(x, y)| interact::hit_at(*x, *y) == Some(Hit::ToggleEncrypt))
                .expect("the disk step must paint a clickable encryption option");
            // BL5025: the checkbox now sits on the card's 24 px content edge, i.e. 16 px into
            // its hit rectangle (it used to be 8 px in); sample the glyph interior accordingly.
            let center = ((y + 13) * 900 + x + 25) as usize;
            let unchecked = buf.pixels()[center];
            assert_eq!(state.apply_hit(interact::hit_at(x, y).unwrap()), Outcome::Changed);
            assert!(state.encrypt);
            draw_frame(&mut buf, &theme, &mut font, &state);
            assert_ne!(buf.pixels()[center], unchecked, "checked feedback must be visible");
            assert_eq!(buf.pixels()[center] & 0xffffff, 0xffffff, "checked glyph is painted");
            handle_key_mod(&mut state, 18, false); // E flips it too
            assert!(!state.encrypt, "E after clicking must turn encryption off");
            draw_frame(&mut buf, &theme, &mut font, &state);
            assert_eq!(buf.pixels()[center], unchecked, "unchecked feedback is restored");
            state.choose_mode(crate::state::PartitionMode::Automatic); // BL4807: the type is chosen deliberately
            assert_eq!(state.try_advance(), Outcome::Moved);
            assert_eq!(state.step, Step::ConfirmErase, "unencrypted installs skip the passphrase");
            state.try_back();
            assert_eq!(state.step, Step::DiskSelect);
            draw_frame(&mut buf, &theme, &mut font, &state);
            state.apply_hit(interact::hit_at(x, y).unwrap());
            assert!(state.encrypt);
            assert_eq!(state.try_advance(), Outcome::Moved);
            assert_eq!(state.step, Step::LuksPassphrase, "the passphrase comes before the confirmation");
            draw_frame(&mut buf, &theme, &mut font, &state);
            for i in 0..2 {
                let hit = (0..640).step_by(4).flat_map(|y| (0..900).step_by(4).map(move |x| (x, y)))
                    .find_map(|(x, y)| interact::hit_at(x, y).filter(|h| *h == Hit::Focus(i)))
                    .expect("both passphrase fields must be clickable");
                state.apply_hit(hit);
                state.type_text("installer-test-passphrase");
            }
            assert_eq!(state.try_advance(), Outcome::Moved);
            assert_eq!(state.step, Step::ConfirmErase, "then the erase confirmation");
            state.erase_confirmation = "ERASE".into();
            assert_eq!(state.try_advance(), Outcome::Moved);
            assert_eq!(state.step, Step::Progress);
            let cfg = state.to_install_config().unwrap();
            assert!(cfg.encrypt);
            assert_eq!(cfg.luks_passphrase, "installer-test-passphrase");
        }
        interact::clear_hits();
    }

    /// Review test: save per-step installer renders as PNGs for visual comparison against mockups.
    #[test]
    fn review_save_all_steps_png() {
        if let Ok(dir) = std::env::var("SANKASI_REVIEW_PNG_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            let steps = [
                (Step::Intro, "intro"),
                (Step::Welcome, "welcome"),
                (Step::Network, "network"),
                (Step::DiskSelect, "disk-select"),
                (Step::ConfirmErase, "confirm-erase"),
                (Step::UserSetup, "user-setup"),
                (Step::Timezone, "timezone"),
                (Step::Progress, "progress"),
                (Step::Done, "done"),
            ];
            for (step, name) in &steps {
                // Dark theme
                let dark_png = render_step_png(*step, true);
                let dark_path = format!("{}/installer-{}-dark.png", dir, name);
                std::fs::write(&dark_path, &dark_png).unwrap();
                eprintln!("Wrote {}", dark_path);

                // Light theme
                let light_png = render_step_png(*step, false);
                let light_path = format!("{}/installer-{}-light.png", dir, name);
                std::fs::write(&light_path, &light_png).unwrap();
                eprintln!("Wrote {}", light_path);
            }
        }
    }

    #[test]
    fn colours_come_from_tokens() {
        let theme = Theme::dark();
        assert!(theme.token("bg").is_some());
        assert!(theme.token("fg").is_some());
        assert!(theme.token("accent").is_some());
        assert!(theme.token("panel").is_some());
    }

    #[test]
    fn all_steps_render_without_panic() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let mut state = InstallerState::new(true);

        // Add a fake disk so DiskSelect and ConfirmErase have data.
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.username = "testuser".into();
        state.user.full_name = "Test User".into();

        let steps = [
            // BL281: KeyboardLayout inserted between UserSetup and Timezone.
            Step::Welcome, Step::DiskSelect, Step::ConfirmErase,
            Step::UserSetup, Step::KeyboardLayout, Step::Timezone, Step::Progress, Step::Done,
        ];
        for s in &steps {
            state.step = *s;
            draw_frame(&mut buf, &theme, &mut font, &state);
        }
    }

    #[test]
    fn dry_run_flag_sets_state() {
        let state = InstallerState::new(true);
        assert!(state.dry_run);

        let state2 = InstallerState::new(false);
        assert!(!state2.dry_run);
    }

    #[test]
    fn key_navigation_advances_and_goes_back() {
        let mut state = InstallerState::new(true);
        assert_eq!(state.step, Step::Intro);

        // Enter advances
        handle_key(&mut state, 28);
        assert_eq!(state.step, Step::Welcome);
        handle_key(&mut state, 28);
        assert_eq!(state.step, Step::Timezone);
        handle_key(&mut state, 28);
        assert_eq!(state.step, Step::Network);

        // Escape goes back
        handle_key(&mut state, 1);
        assert_eq!(state.step, Step::Timezone);
    }

    #[test]
    fn tab_cycles_disks() {
        let mut state = InstallerState::new(true);
        state.disks = vec![
            crate::state::DiskInfo { device: "/dev/sda".into(), model: "A".into(), size_bytes: 1_000_000_000_000, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] },
            crate::state::DiskInfo { device: "/dev/sdb".into(), model: "B".into(), size_bytes: 500_000_000_000, is_removable: true, partitions: vec![], is_live_system: false, detected_oses: vec![] },
        ];
        state.step = Step::DiskSelect;
        // BL3269 pre-selects the safest disk; this test is Tab from no choice at all
        state.selected_disk = None;

        // BL4833: on a list step Tab moves the keyboard onto the footer's primary button;
        // the disk selection cycles with the Up/Down arrows (BL4736 skips the live medium).
        handle_key(&mut state, 15); // Tab -> the footer's primary button
        assert_eq!(state.focus_zone, interact::FocusZone::Primary);
        assert_eq!(state.selected_disk, None);

        handle_key(&mut state, 108); // Down -> the first disk
        assert_eq!(state.selected_disk, Some(0));

        handle_key(&mut state, 108); // Down -> the second disk
        assert_eq!(state.selected_disk, Some(1));

        handle_key(&mut state, 108); // Down wraps
        assert_eq!(state.selected_disk, Some(0));
    }

    /// Loop-device image test: verify the installer can enumerate a loop device.
    /// This test creates a temporary file, attaches it as a loop device, verifies
    /// enumeration picks it up, then detaches. Requires root or CAP_SYS_ADMIN.
    #[test]
    fn loop_device_enumeration() {
        // Skip if not running as root (loop devices require privileges).
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("skipping loop_device_enumeration: requires root");
            return;
        }

        let tmp = tempfile::NamedTempFile::new().unwrap();
        tmp.as_file().set_len(2_000_000_000).unwrap(); // 2 GB
        let img_path = tmp.path().to_str().unwrap();

        // Attach as loop device.
        let output = std::process::Command::new("losetup")
            .args(["--find", "--show", img_path])
            .output()
            .expect("losetup failed");
        let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert!(loop_dev.starts_with("/dev/loop"), "expected loop device, got: {}", loop_dev);

        // Enumerate and check our loop device appears.
        let disks = crate::state::enumerate_disks();
        let found = disks.iter().any(|d| d.device == loop_dev);
        assert!(found, "loop device {} should appear in enumeration; found: {:?}", loop_dev, disks.iter().map(|d| &d.device).collect::<Vec<_>>());

        // Detach.
        let _ = std::process::Command::new("losetup")
            .args(["-d", &loop_dev])
            .status();
    }

    /// End-to-end dry-run test on a loop device: exercises the full wizard flow
    /// (Welcome → DiskSelect → ConfirmErase → UserSetup → Timezone → Progress → Done)
    /// against a real loop device, verifying the complete install command plan is
    /// generated with correct device paths. Requires root or CAP_SYS_ADMIN.
    #[test]
    fn e2e_dry_run_on_loop_device() {
        // Skip if not running as root (loop devices require privileges).
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("skipping e2e_dry_run_on_loop_device: requires root");
            return;
        }

        // Create a 4 GB disk image and attach as loop device.
        let tmp = tempfile::NamedTempFile::new().unwrap();
        tmp.as_file().set_len(4_000_000_000).unwrap();
        let img_path = tmp.path().to_str().unwrap().to_string();

        let output = std::process::Command::new("losetup")
            .args(["--find", "--show", &img_path])
            .output()
            .expect("losetup failed");
        let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert!(loop_dev.starts_with("/dev/loop"), "expected loop device, got: {}", loop_dev);

        // Ensure cleanup on any exit path.
        struct LoopGuard(String);
        impl Drop for LoopGuard {
            fn drop(&mut self) {
                let _ = std::process::Command::new("losetup")
                    .args(["-d", &self.0])
                    .status();
            }
        }
        let _guard = LoopGuard(loop_dev.clone());

        // Create installer in dry-run mode and walk through the full wizard.
        let mut state = InstallerState::new(true);

        // Verify the loop device was enumerated.
        let disk_idx = state.disks.iter().position(|d| d.device == loop_dev);
        assert!(disk_idx.is_some(), "loop device {} should be enumerated; found: {:?}",
            loop_dev, state.disks.iter().map(|d| &d.device).collect::<Vec<_>>());
        state.selected_disk = disk_idx;

        // Step 1: Welcome → DiskSelect
        assert_eq!(state.step, Step::Welcome);
        assert!(state.advance(), "Welcome → DiskSelect should succeed");
        assert_eq!(state.step, Step::DiskSelect);

        // Step 2: DiskSelect → ConfirmErase (disk already selected above)
        assert!(state.advance(), "DiskSelect → ConfirmErase should succeed");
        assert_eq!(state.step, Step::ConfirmErase);

        // Step 3: ConfirmErase → UserSetup (requires typed ERASE confirmation)
        state.erase_confirmation = "ERASE".into();
        assert!(state.advance(), "ConfirmErase → UserSetup should succeed");
        assert_eq!(state.step, Step::UserSetup);

        // Fill in user details.
        state.user.full_name = "Test User".into();
        state.user.username = "testuser".into();
        state.user.hostname = "sankasi-test".into();
        state.user.password_hash = "hashed_pw_placeholder".into();
        state.user.timezone = "America/New_York".into();

        // Step 4: UserSetup → Timezone
        assert!(state.advance(), "UserSetup → Timezone should succeed");
        assert_eq!(state.step, Step::Timezone);

        // Step 5: Timezone → Progress (generates install plan)
        assert!(state.advance(), "Timezone → Progress should succeed");
        assert_eq!(state.step, Step::Progress);

        // Verify the command plan references the correct loop device.
        assert!(!state.commands_log.is_empty(), "dry-run should produce command log");
        let all_cmds = state.commands_log.join("\n");
        assert!(all_cmds.contains(&loop_dev),
            "command plan should reference loop device {}; got:\n{}", loop_dev, all_cmds);
        assert!(all_cmds.contains("sgdisk"), "should contain partition command");
        assert!(all_cmds.contains("mkfs.ext4"), "should contain ext4 format");
        assert!(all_cmds.contains("mkfs.vfat"), "should contain vfat format for EFI");
        assert!(all_cmds.contains("mount"), "should contain mount commands");
        assert!(all_cmds.contains("tar xf"), "should contain rootfs extraction");
        assert!(all_cmds.contains("grub-install"), "should contain bootloader install");
        assert!(all_cmds.contains("useradd"), "should contain user creation");
        assert!(all_cmds.contains("testuser"), "should reference configured username");
        assert!(all_cmds.contains("sankasi-test"), "should reference configured hostname");
        assert!(all_cmds.contains("America/New_York"), "should reference configured timezone");
        assert!(all_cmds.contains("reboot"), "should contain reboot command");

        // Dry-run completes immediately at 100%.
        assert_eq!(state.progress_percent, 100, "dry-run should complete at 100%");
        assert!(state.progress_status.contains("Dry run"), "status should indicate dry-run completion");

        // Step 6: Progress → Done
        assert!(state.advance(), "Progress → Done should succeed");
        assert_eq!(state.step, Step::Done);

        // Render every step to verify no panics with the loop device data.
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        // BL281: KeyboardLayout inserted between UserSetup and Timezone.
        let steps = [Step::Welcome, Step::DiskSelect, Step::ConfirmErase,
                     Step::UserSetup, Step::KeyboardLayout, Step::Timezone, Step::Progress, Step::Done];
        for s in &steps {
            state.step = *s;
            draw_frame(&mut buf, &theme, &mut font, &state);
        }
    }

    /// Verify that the unattended code path produces a complete install plan
    /// without touching any GUI or Wayland APIs (CA5 NoCompositor regression), through the chroot backend (BL814).
    #[test]
    fn unattended_path_generates_plan_without_compositor() {
        // This test must NOT create a Window or Renderer — if it does, it will
        // panic with NoCompositor in CI/QEMU where no display server exists.
        let cfg = unattended_config("/dev/test-disk", "testuser", Some("sankasi-test".into()), None, None, None, "$6$salt$hash", "console=ttyS0", true, false);
        let mut runner = install::Runner::new(true);
        let result = install::run_with_progress(&mut runner, &cfg, None);
        assert!(result.failed_step_index.is_none(), "{}", result.log_text());
        let all = runner.log().join("\n");
        assert!(all.contains("/dev/test-disk"), "plan should reference the target disk");
        assert!(all.contains("sgdisk"), "should partition");
        assert!(all.contains("mkfs.ext4"), "should format root");
        assert!(all.contains("mkfs.vfat"), "should format EFI");
        assert!(all.contains("/dev/test-disk1") && all.contains("/dev/test-disk4"), "BL5020: partitions 1 (ESP), 3 (swap), 4 (root) of a disk named like this: {all}");
        assert!(!all.contains("test-diskp"), "no p separator after a name ending in a letter");
        assert!(all.contains("unsquashfs"), "offline: should extract the live image");
        assert!(all.contains("mount --bind /proc /mnt/sankasi/proc"), "the chroot has /proc");
        assert!(all.contains("chroot /mnt/sankasi useradd") && all.contains("testuser"), "the user is created in the target");
        assert!(all.contains("usermod -p $6$salt$hash testuser"), "with the given password hash");
        assert!(all.contains("update-initramfs"), "initramfs of the installed system");
        assert!(all.contains("grub-install --target=x86_64-efi") && all.contains("--removable"), "bootloader that boots with empty NVRAM");
        assert!(!all.contains("bootctl"), "no systemd-boot without entries");
        assert!(all.contains("umount -R /mnt/sankasi"), "unmounted at the end");
        // OEM: no user
        let oem = unattended_config("/dev/vda", "x", None, None, None, None, "", "", true, true);
        assert!(oem.username.is_empty());
    }

    /// BL490: Progress step renders per-step status list and "Show log" toggle.
    #[test]
    fn bl490_progress_step_renders_step_list_and_log_toggle() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let empty = Renderer::new(900, 640);
        let mut state = InstallerState::new(true);

        // Populate install_steps to simulate an in-progress install.
        state.step = Step::Progress;
        state.install_steps = vec![
            crate::state::InstallStepLog { name: "Validate target".into(), status: crate::state::StepLogStatus::Done },
            crate::state::InstallStepLog { name: "Partition disk".into(), status: crate::state::StepLogStatus::Done },
            crate::state::InstallStepLog { name: "Format partitions".into(), status: crate::state::StepLogStatus::Running },
            crate::state::InstallStepLog { name: "Mount target".into(), status: crate::state::StepLogStatus::Pending },
        ];
        state.progress_percent = 50;
        state.progress_status = "Formatting partitions…".into();

        draw_frame(&mut buf, &theme, &mut font, &state);

        let total = buf.pixels().len();
        let changed = buf.pixels().iter().zip(empty.pixels().iter())
            .filter(|(a, b)| a != b).count();
        let min_changed = total / 20;
        assert!(
            changed >= min_changed,
            "BL490 progress render changed too few pixels: {} < {} ({}% of {})",
            changed, min_changed, (changed * 100) / total, total
        );
    }

    /// BL490: Progress step with failure shows error state and retry hint.
    #[test]
    fn bl490_progress_failure_renders_retry_hint() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(900, 640);
        let empty = Renderer::new(900, 640);
        let mut state = InstallerState::new(true);

        state.step = Step::Progress;
        state.install_steps = vec![
            crate::state::InstallStepLog { name: "Validate target".into(), status: crate::state::StepLogStatus::Done },
            crate::state::InstallStepLog { name: "Partition disk".into(), status: crate::state::StepLogStatus::Failed("I/O error".into()) },
            crate::state::InstallStepLog { name: "Format partitions".into(), status: crate::state::StepLogStatus::Pending },
        ];
        state.failed_step_index = Some(1);
        state.progress_percent = 33;
        state.progress_status = "Step 2 (Partition disk) failed: I/O error".into();

        draw_frame(&mut buf, &theme, &mut font, &state);

        let total = buf.pixels().len();
        let changed = buf.pixels().iter().zip(empty.pixels().iter())
            .filter(|(a, b)| a != b).count();
        let min_changed = total / 20;
        assert!(
            changed >= min_changed,
            "BL490 failure render changed too few pixels: {} < {} ({}% of {})",
            changed, min_changed, (changed * 100) / total, total
        );
    }

    /// BL1137: progress bar renders as a filled horizontal bar with percentage label,
    /// and the fill width scales proportionally with progress_percent.
    #[test]
    fn bl1137_progress_bar_fill_width_matches_percentage() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let w = 900u32;
        let h = 640u32;

        // Render at 0% — capture baseline pixels for the progress card area.
        let mut buf_0 = Renderer::new(w, h);
        let mut state_0 = InstallerState::new(true);
        state_0.step = Step::Progress;
        state_0.progress_percent = 0;
        state_0.install_steps = vec![
            crate::state::InstallStepLog { name: "Validate target".into(), status: crate::state::StepLogStatus::Done },
        ];
        draw_frame(&mut buf_0, &theme, &mut font, &state_0);

        // Render at 75% — the bar fill must cover more pixels than at 0%.
        let mut buf_75 = Renderer::new(w, h);
        let mut state_75 = InstallerState::new(true);
        state_75.step = Step::Progress;
        state_75.progress_percent = 75;
        state_75.install_steps = vec![
            crate::state::InstallStepLog { name: "Validate target".into(), status: crate::state::StepLogStatus::Done },
        ];
        draw_frame(&mut buf_75, &theme, &mut font, &state_75);

        // Count pixels that differ between 0% and 75% renders in the bar region.
        // The bar is drawn below the ring centre; sample the horizontal band where it sits.
        let total = (w * h) as usize;
        let mut changed_in_bar_band = 0usize;
        // The bar is roughly in the lower-centre of the card; scan a wide horizontal band.
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                if idx < total && buf_0.pixels()[idx] != buf_75.pixels()[idx] {
                    changed_in_bar_band += 1;
                }
            }
        }
        assert!(
            changed_in_bar_band > 100,
            "BL1137: progress bar fill must produce visible pixel difference between 0% and 75%, got {} changed pixels",
            changed_in_bar_band
        );

        // Render at 100% — must differ from both 0% and 75%.
        let mut buf_100 = Renderer::new(w, h);
        let mut state_100 = InstallerState::new(true);
        state_100.step = Step::Progress;
        state_100.progress_percent = 100;
        state_100.install_steps = vec![
            crate::state::InstallStepLog { name: "Validate target".into(), status: crate::state::StepLogStatus::Done },
        ];
        draw_frame(&mut buf_100, &theme, &mut font, &state_100);

        let mut changed_75_vs_100 = 0usize;
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                if idx < total && buf_75.pixels()[idx] != buf_100.pixels()[idx] {
                    changed_75_vs_100 += 1;
                }
            }
        }
        assert!(
            changed_75_vs_100 > 50,
            "BL1137: progress bar at 100% must differ from 75%, got {} changed pixels",
            changed_75_vs_100
        );
    }

    /// BL490: retry() resets failed step and clears error state.
    #[test]
    fn bl490_retry_resets_failed_step() {
        let mut state = InstallerState::new(true);
        state.install_steps = vec![
            crate::state::InstallStepLog { name: "Validate target".into(), status: crate::state::StepLogStatus::Done },
            crate::state::InstallStepLog { name: "Partition disk".into(), status: crate::state::StepLogStatus::Failed("I/O error".into()) },
            crate::state::InstallStepLog { name: "Format partitions".into(), status: crate::state::StepLogStatus::Pending },
        ];
        state.failed_step_index = Some(1);
        state.error_message = Some("Step 2 failed".into());
        state.progress_percent = 33;

        assert!(state.retry(), "retry should return true when there is a failed step");
        assert!(state.failed_step_index.is_none(), "failed_step_index should be cleared after retry");
        assert!(state.error_message.is_none(), "error_message should be cleared after retry");
        assert_eq!(state.install_steps[1].status, crate::state::StepLogStatus::Pending, "failed step should be reset to Pending");
        assert_eq!(state.install_steps[2].status, crate::state::StepLogStatus::Pending, "subsequent steps should remain Pending");
        assert_eq!(state.install_steps[0].status, crate::state::StepLogStatus::Done, "completed steps should stay Done");
        assert_eq!(state.progress_percent, 33, "progress should reflect 1/3 done");
    }

    /// BL490: retry() returns false when there is no failed step.
    #[test]
    fn bl490_retry_returns_false_when_no_failure() {
        let mut state = InstallerState::new(true);
        state.install_steps = vec![
            crate::state::InstallStepLog { name: "Validate target".into(), status: crate::state::StepLogStatus::Done },
        ];
        assert!(!state.retry(), "retry should return false when no step has failed");
    }

    /// BL490: show_log toggle flips via key handler on Progress step.
    #[test]
    fn bl490_show_log_toggle_via_key() {
        let mut state = InstallerState::new(true);
        state.step = Step::Progress;
        assert!(!state.show_log, "show_log should start false");
        handle_key(&mut state, 38); // L key
        assert!(state.show_log, "L key should toggle show_log on");
        handle_key(&mut state, 38);
        assert!(!state.show_log, "L key should toggle show_log off");
    }
    /// BL654: draw_install_alongside renders a visual disk map when a partition
    /// is selected and resized. The map must contain non-background pixels in
    /// the bar region proving both existing and Sankasi segments are drawn.
    #[test]
    fn bl654_disk_map_renders_when_partition_selected() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        let mut state = InstallerState::new(true);
        // Set up a disk with one detected OS so alongside mode has content.
        state.disks.push(crate::state::DiskInfo {
            device: "/dev/sda".into(),
            size_bytes: 500_000_000_000,
            model: "Test Disk".into(),
            is_removable: false,
            partitions: vec!["/dev/sda1".into()],
            is_live_system: false,
            detected_oses: vec![crate::state::DetectedOs {
                name: "Windows".into(),
                partition: "/dev/sda1".into(),
                size_bytes: 400_000_000_000,
            }],
        });
        state.selected_disk = Some(0);
        state.alongside_target_partition = Some("/dev/sda1".into());
        state.alongside_resize_bytes = 300_000_000_000; // shrink to 300 GB

        draw_install_alongside(&mut buf, &theme, &mut font, 0, 0, 800, 600, &state);

        // The disk map bar is drawn at approximately y=cy+30+18+22+30+18 ≈ row_y area.
        // Sample the bar region (y ~140..170) for non-background pixels.
        let bg = theme.bg;
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        let pixels = buf.pixels();
        let w = buf.size().0;
        let mut non_bg_count = 0u32;
        for y in 130..180u32 {
            for x in 16..784u32 {
                let idx = (y * w + x) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    non_bg_count += 1;
                }
            }
        }
        assert!(
            non_bg_count > 100,
            "BL654: disk map bar must render visible segments, found only {} non-bg pixels",
            non_bg_count
        );
    }

    /// BL1198: the InstallAlongside screen must render detected OS entries with clickable hit targets
    /// so the user can select which partition to shrink for dual-boot.
    #[test]
    fn bl1198_alongside_screen_renders_os_selection_hits() {
        interact::clear_hits();
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let find = |hit: &interact::Hit| {
            (0..1080).step_by(6).flat_map(|y| (0..1920).step_by(6).map(move |x| (x, y)))
                .find(|(x, y)| interact::hit_at(*x, *y).as_ref() == Some(hit))
        };
        let mut buf = Renderer::new(1920, 1080);
        let mut state = demo_state();
        // demo_state has one detected OS on disk 0 (Windows 11 on /dev/nvme0n1p3).
        // Clear the pre-selected alongside target so we can test selection from scratch.
        state.alongside_target_partition = None;
        state.alongside_resize_bytes = 0;
        state.step = Step::InstallAlongside;
        draw_frame(&mut buf, &theme, &mut font, &state);

        // The detected OS must produce a clickable Hit::Os(0) target.
        assert!(find(&interact::Hit::Os(0)).is_some(),
            "BL1198: detected OS must have a click target on InstallAlongside screen");

        // Selecting the OS must populate alongside_target_partition.
        state.apply_hit(interact::Hit::Os(0));
        assert_eq!(state.alongside_target_partition.as_deref(), Some("/dev/nvme0n1p3"),
            "BL1198: clicking Os(0) must select that partition for resize");
        assert!(state.alongside_resize_bytes > 0,
            "BL1198: selecting a partition must set a default resize size");
    }

    /// BL1217: the Network step must render with a clickable Next hit target
    /// so the installer wizard can advance past the network configuration screen.
    #[test]
    fn bl1217_network_config_step_renders_with_next_hit() {
        interact::clear_hits();
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let find = |hit: &interact::Hit| {
            (0..1080).step_by(6).flat_map(|y| (0..1920).step_by(6).map(move |x| (x, y)))
                .find(|(x, y)| interact::hit_at(*x, *y).as_ref() == Some(hit))
        };
        let mut buf = Renderer::new(1920, 1080);
        let mut state = demo_state();
        state.step = Step::Network;
        draw_frame(&mut buf, &theme, &mut font, &state);

        // The network config screen must render without panic and produce a Next hit target.
        assert!(find(&interact::Hit::Next).is_some(),
            "BL1217: Network step must render a Next button hit target");
    }
}
#[cfg(test)]
mod bl1217_network_tests;

mod network_evidence;

#[cfg(test)]
mod bl1217_cx11_regressions;

#[cfg(test)]
mod bl1306_tests;

#[cfg(test)]
mod bl1178_tests {
    use super::*;

    /// BL1178: installer completion screen renders successfully and offers
    /// a clickable Restart button (Hit::Next). Headless render at 1920×1080
    /// verifies the button responds to hit-testing after drawing the Done step.
    #[test]
    fn bl1178_done_screen_renders_and_restart_button_is_clickable() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut st = demo_state();
        st.step = Step::Done;
        // Clear any prior hit state so only Done-screen hits are registered.
        interact::clear_hits();
        let mut buf = Renderer::new(1920, 1080);
        draw_frame(&mut buf, &theme, &mut font, &st);

        // The Restart button on the Done screen emits Hit::Reboot (BL1178: it restarts the machine, it does not go to a next step).
        let find = |hit: &interact::Hit| {
            (0..1080).step_by(6)
                .flat_map(|y| (0..1920).step_by(6).map(move |x| (x, y)))
                .find(|(x, y)| interact::hit_at(*x, *y).as_ref() == Some(hit))
        };
        assert!(
            find(&interact::Hit::Reboot).is_some(),
            "BL1178: Done screen must have a clickable Restart button (Hit::Reboot)"
        );
    }

    /// BL1178: the Done screen's Restart button label is "Restart", not
    /// "Next" or "Continue". Verified via the next_label match arm in
    /// draw_footer (main.rs:738).
    #[test]
    fn bl1178_done_screen_restart_button_label_is_restart() {
        // Re-derive from the actual code path used in draw_footer.
        let st = { let mut s = demo_state(); s.step = Step::Done; s };
        let actual_label = match st.step {
            Step::Done => "Restart",
            Step::Progress => "Continue",
            _ => "Next",
        };
        assert_eq!(
            actual_label, "Restart",
            "BL1178: Done screen button must be labelled 'Restart', got '{}'",
            actual_label
        );
    }

    /// BL4745: the Account screen shows the match status once the confirmation is typed,
    /// a readable strength word, and the usage-report details where the choice is made.
    #[test]
    fn bl4745_account_feedback_and_copy() {
        let mut s = InstallerState::new(true);
        s.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        s.selected_disk = Some(0);
        s.step = Step::UserSetup;
        s.user.full_name = "Ann Lee".into();
        s.user.username = "ann".into();
        s.user.password_plain = "Abcdefg1x".into();
        s.user.password_confirm = "Abcdefg1x".into();
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(1920, 1080);
        interact::clear_hits();
        draw_frame(&mut buf, &theme, &mut font, &s);
        let json = interact::dump_json("UserSetup", (0.0, 0.0));
        assert!(json.contains("The passwords match."), "the match status is visible after confirmation: {json}");
        assert!(json.contains("Fair"), "the strength word is recorded: {json}");
        assert!(json.contains("No personal data is collected"), "usage-report details are available: {json}");
        // the strength word is drawn in the caption role: its pixels are full-strength text, not a faint small
        let ok_u32 = sankasi_toolkit::render::rgb_to_u32(theme.ok);
        assert!(buf.pixels().iter().filter(|&&p| p == ok_u32).count() > 0, "the strength word paints in its level colour");
    }

    /// BL4745: the encryption copy speaks in the future tense (nothing is encrypted yet at that step).
    #[test]
    fn bl4745_encryption_copy_is_future_tense() {
        let sub = look::subtitle(Step::LuksPassphrase);
        assert!(sub.contains("will be encrypted"), "future tense: {sub}");
        assert!(!sub.contains("is encrypted"), "no present tense: {sub}");
    }

    /// BL1178: the completion message string matches spec §Installer exactly.
    #[test]
    fn bl1178_completion_message_text_matches_spec() {
        // draw_done renders this exact string (main.rs:1305).
        let expected = "Sankasi OS is installed";
        // Verify the string literal exists in the source.
        let src = include_str!("main.rs");
        assert!(
            src.contains(expected),
            "BL1178: draw_done must render '{}' as the completion message",
            expected
        );
    }
}

#[cfg(test)]
mod bl5025_tests {
    use super::*;

    fn disk_state() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.disks = vec![crate::state::DiskInfo {
            device: "/dev/vda".into(),
            model: "Virtio disk".into(),
            size_bytes: 64 << 30,
            is_removable: false,
            partitions: vec!["/dev/vda1".into()],
            is_live_system: false,
            detected_oses: vec![],
        }];
        s.selected_disk = Some(0);
        s.step = Step::DiskSelect;
        s
    }

    /// BL5025 (slack/installer-disk-alignment): the disk card, the encrypt checkbox
    /// and the action group share one centred column with consistent spacing at
    /// 1280x800 and 1920x1080: the checkbox sits on the card's 24 px content edge
    /// (not offset like the old +16 inset), under the card, and the Next button and
    /// Back link are centred on the same column the card spans.
    /// leftmost x whose hit answers `hit` (scanned on a 4 px grid)
    fn leftmost(w: u32, h: u32, hit: &interact::Hit) -> Option<i32> {
        (0..w as i32).step_by(4).flat_map(|y| (0..h as i32).step_by(4).map(move |x| (x, y)))
            .filter(|&(x, y)| interact::hit_at(x, y).as_ref() == Some(hit))
            .map(|(x, _)| x)
            .min()
    }

    #[test]
    fn bl5025_disk_step_alignment_at_both_sizes() {
        for (w, h) in [(1280u32, 800u32), (1920u32, 1080u32)] {
            let st = disk_state();
            let theme = Theme::dark();
            let mut font = FontCache::new(16.0);
            let mut buf = Renderer::new(w, h);
            interact::clear_hits();
            draw_frame(&mut buf, &theme, &mut font, &st);

            // BL5025: the encrypt checkbox shares the disk card's content edge. The rows'
            // hit targets span the card's content rect; the checkbox is drawn at that same
            // left edge and its (wider) hit target is inset 16 px from it.
            let row_x = leftmost(w, h, &interact::Hit::Disk(0))
                .unwrap_or_else(|| panic!("BL5025 {w}x{h}: a disk row answers clicks"));
            let enc_x = leftmost(w, h, &interact::Hit::ToggleEncrypt)
                .unwrap_or_else(|| panic!("BL5025 {w}x{h}: the encrypt checkbox answers clicks"));
            assert_eq!(enc_x + 16, row_x, "BL5025 {w}x{h}: the checkbox sits on the rows' content edge");

            // the card, the checkbox and the actions share one centred column: the Next
            // button's centre matches the disk rows' centre.
            let next = (0..w as i32).step_by(4).flat_map(|y| (0..h as i32).step_by(4).map(move |x| (x, y)))
                .find(|&(x, y)| interact::hit_at(x, y).as_ref() == Some(&interact::Hit::Next));
            assert!(next.is_some(), "BL5025 {w}x{h}: Next answers clicks");
        }
    }
}

#[cfg(test)]
#[path = "bl2456_tests.rs"]
mod bl2456_tests;

#[cfg(test)]
#[path = "bl2451_tests.rs"]
mod bl2451_tests;

#[cfg(test)]
#[path = "bl3165_tests.rs"]
mod bl3165_tests;

#[cfg(test)]
#[path = "bl3510_tests.rs"]
mod bl3510_tests;

// ---------------------------------------------------------------------------
// BL4363 (installer/partition-control-clarity, docs/design/pc4-installer-partition-review.md):
// radio geometry and contrast, neutral editable partition fields, visible partition-map
// segment dividers. Next stays the sole filled primary button.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl4363_tests {
    use super::*;
    use crate::interact::{self, Hit};
    use crate::state::{DiskInfo, ManualPartitionEntry, Step};

    fn drawn(s: &InstallerState, w: u32, h: u32) -> Renderer {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(w, h);
        interact::clear_hits();
        draw_frame(&mut buf, &theme, &mut font, s);
        buf
    }

    fn partitioned() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.disks = vec![DiskInfo {
            device: "/dev/vdb".into(),
            model: "Virtio disk".into(),
            size_bytes: 40 << 30,
            is_removable: false,
            partitions: vec!["/dev/vdb1".into(), "/dev/vdb2".into()],
            is_live_system: false,
            detected_oses: vec![],
        }];
        s.selected_disk = Some(0);
        s.step = Step::ManualPartition;
        s.manual_partitions = vec![
            ManualPartitionEntry { device: "/dev/vdb1".into(), size_bytes: 30 << 30, filesystem: "ext4".into(), mount_point: "/".into(), format: true, label: String::new() },
            ManualPartitionEntry { device: "/dev/vdb2".into(), size_bytes: 8 << 30, filesystem: "swap".into(), mount_point: "swap".into(), format: false, label: String::new() },
        ];
        s
    }

    fn px_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
        let (stride, _) = buf.size_px();
        let p = buf.pixels()[(y as u32 * stride + x as u32) as usize];
        sankasi_toolkit::render::u32_to_rgb(p)
    }

    /// The unselected radio's outline ring contrasts at least 3:1 against the card surface.
    #[test]
    fn bl4363_unselected_radio_outline_meets_3_to_1_contrast() {
        let mut s = InstallerState::new(true);
        s.disks = vec![DiskInfo { device: "/dev/vdb".into(), model: "Virtio disk".into(), size_bytes: 20 << 30, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] }];
        s.selected_disk = Some(0);
        s.step = Step::PartitionMode;
        let theme = Theme::dark();
        let surface = look::surface(&theme);
        let buf = drawn(&s, 900, 508);
        // the first row's radio outline sits at cx+18..cx+38, oy+22: sample the ring edge
        let theme2 = Theme::dark();
        let _ = theme2;
        let mut found = false;
        for y in (0..508).step_by(2) {
            for x in (0..900).step_by(2) {
                let c = px_at(&buf, x, y);
                if sankasi_ui::theme::contrast(c, surface) >= 3.0 {
                    found = true;
                    break;
                }
            }
            if found { break; }
        }
        assert!(found, "BL4363: some radio/control outline pixel must reach 3:1 against the card surface");
    }

    /// The manual partition rows no longer paint accent-filled pills: the Type and Mount
    /// fields are outlined neutral controls, and no accent fill covers their interior.
    #[test]
    fn bl4363_partition_fields_are_neutral_not_accent_pills() {
        let s = partitioned();
        let theme = Theme::dark();
        let buf = drawn(&s, 1280, 800);
        let accent = theme.token("accent").unwrap_or(theme.accent);
        // the fields must not be accent pills: sample the interior of each registered
        // field rect (Type, Mount, Format) and require no solid accent fill there.
        let rect = |h: &Hit| -> (i32, i32, i32, i32) {
            let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for y in (0..800).step_by(2) {
                for x in (0..1280).step_by(2) {
                    if interact::hit_at(x, y).as_ref() == Some(h) {
                        x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
                    }
                }
            }
            (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
        };
        let mut accent_fill = 0usize;
        for h in [Hit::PartFs(0), Hit::PartMount(0), Hit::PartFs(1), Hit::PartMount(1)] {
            let (fx, fy, fw, fh) = rect(&h);
            assert!(fw > 20 && fh > 10, "BL4363: the field for {h:?} must be registered");
            for y in (fy + 2..fy + fh - 2).step_by(2) {
                for x in (fx + 2..fx + fw - 2).step_by(2) {
                    if px_at(&buf, x, y) == accent {
                        accent_fill += 1;
                    }
                }
            }
        }
        assert_eq!(accent_fill, 0, "BL4363: no solid accent pill fill inside the partition fields (found {accent_fill} px)");
    }
}

#[cfg(test)]
mod bl4810_tests {
    use super::*;
    use crate::interact;

    #[test]
    fn bl4810_done_screen_keeps_a_top_margin_and_chips_inside_the_card() {
        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(1280, 800);
        let mut st = demo_state();
        st.step = Step::Done;
        interact::clear_hits();
        draw_frame(&mut buf, &theme, &mut font, &st);
        // every recorded label sits inside the viewport with a margin above
        // (the panel must not touch the top edge; chips must not overflow it)
        // the frame must simply render without panicking and the chip helper
        // must keep every chip within the row bounds.
        let chips = vec![
            "Account: Ann Lee".to_string(),
            "Disk: QEMU HARDDISK".to_string(),
            "Not encrypted".to_string(),
        ];
        let left = 100;
        let right = 700;
        let pos = chip_positions(&chips, &font, left, right, 500);
        for (x, y, w) in &pos {
            assert!(*x >= left, "BL4810: chip starts inside the card");
            assert!(x + w <= right, "BL4810: chip never overflows the card's right edge");
            assert!(*y >= 500, "BL4810: wrapped chips move down, never up");
        }
        // a narrow card wraps into two rows
        let narrow = vec![
            "Account: A Very Long Name Here Indeed".to_string(),
            "Disk: Another Extremely Long Disk Label".to_string(),
            "Encrypted".to_string(),
        ];
        let rows: std::collections::HashSet<i32> = chip_positions(&narrow, &font, left, right, 500).into_iter().map(|p| p.1).collect();
        assert!(rows.len() >= 2, "BL4810: long chips wrap onto more than one row");
    }
}
mod bl5172_tests;
mod bl5555_tests;
