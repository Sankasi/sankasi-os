//! BL10045: `sankasi-installer --render-all DIR [--theme light|dark] [--size WxH[@SCALE]]`: the pages as 01-welcome.png ... 08-done.png, with
//! sample data. No window is opened and no disk is read.
use super::Page;
use crate::state::{DetectedOs, DiskInfo, InstallStepLog, InstallerState, PartitionMode, Step, StepLogStatus};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub dir: PathBuf,
    pub dark: bool,
    pub size: (u32, u32),
    pub scale: f32,
}

/// None when `--render-all` is not given; an error says what is wrong with the rest.
pub fn parse(args: &[String]) -> Option<Result<Options, String>> {
    let at = args.iter().position(|a| a == "--render-all")?;
    let value = |name: &str| args.iter().position(|a| a == name).map(|i| args.get(i + 1).cloned().unwrap_or_default());
    Some((|| {
        let dir = args.get(at + 1).filter(|d| !d.starts_with("--")).ok_or("--render-all needs a folder")?;
        let dark = match value("--theme").as_deref() {
            None | Some("dark") => true,
            Some("light") => false,
            Some(other) => return Err(format!("--theme is light or dark, not '{other}'")),
        };
        let text = value("--size").unwrap_or_else(|| "1920x1080".into());
        let (size, scale) = text.split_once('@').unwrap_or((&text, "1"));
        let bad = || format!("--size is WIDTHxHEIGHT, or WIDTHxHEIGHT@SCALE, not '{text}'");
        let (w, h) = size.split_once('x').ok_or_else(bad)?;
        let (w, h): (u32, u32) = (w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?);
        let scale: f32 = scale.parse().map_err(|_| bad())?;
        if !(640..=7680).contains(&w) || !(480..=4320).contains(&h) || !(1.0..=3.0).contains(&scale) {
            return Err(bad());
        }
        Ok(Options { dir: dir.into(), dark, size: (w, h), scale })
    })())
}

/// The sample computer: a 512 GB NVMe disk with Windows 11 and an empty 1 TB SSD.
pub fn sample(page: Page) -> InstallerState {
    let mut s = crate::demo_state();
    s.dry_run = false;
    s.disks = vec![
        DiskInfo {
            device: "/dev/nvme0n1".into(),
            model: "Samsung SSD 980 PRO".into(),
            size_bytes: 512_110_190_592,
            is_removable: false,
            partitions: (1..=3).map(|n| format!("/dev/nvme0n1p{n}")).collect(),
            is_live_system: false,
            detected_oses: vec![DetectedOs { name: "Windows 11".into(), partition: "/dev/nvme0n1p3".into(), size_bytes: 476 << 30 }],
        },
        DiskInfo { device: "/dev/sda".into(), model: "Crucial MX500".into(), size_bytes: 1_000_204_886_016, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] },
    ];
    s.selected_disk = Some(0);
    s.encrypt = false;
    s.choose_mode(PartitionMode::Automatic);
    s.user.timezone = "America/New_York".into();
    s.user.password_confirm = s.user.password_plain.clone();
    s.user.avatar_index = 4;
    // the same picture in every render (a new account's is random)
    s.avatar = crate::setup::AvatarChoice::suggested(4);
    s.step = match page {
        Page::Welcome => Step::Welcome,
        Page::Region => Step::KeyboardLayout,
        Page::Network => Step::Network,
        Page::Disk => Step::DiskSelect,
        Page::Look => Step::Look,
        Page::Review => Step::Summary,
        Page::Account => Step::UserSetup,
        Page::Installing => Step::Progress,
        Page::Done => Step::Done,
    };
    match page {
        Page::Disk => {
            s.os_used.insert("/dev/nvme0n1p3".into(), 148_000_000_000);
            s.set_mode(PartitionMode::Alongside);
        }
        Page::Network => {
            use crate::network_setup::{AccessPoint, Security};
            s.offline = false;
            s.network.snapshot = crate::network_setup::Snapshot::preview();
            s.network.snapshot.devices.retain(|d| d.wifi);
            let ap = |ssid: &str, signal, security| AccessPoint { interface: "wlan0".into(), ssid: ssid.into(), signal, security, active: false };
            s.network.snapshot.access_points = vec![
                ap("Maple Street", 91, Security::Personal),
                ap("Maple Street Guest", 84, Security::Open),
                ap("Lee Family", 62, Security::Personal),
                ap("Corner Cafe", 45, Security::Open),
                ap("Studio 4", 28, Security::Personal),
            ];
            s.network.select(0);
            s.network.password = "sample password".into();
            s.wifi_sheet = true;
        }
        Page::Installing => {
            s.clock_override = Some(0);
            s.install_steps = crate::install::step_names()
                .into_iter()
                .enumerate()
                .map(|(i, name)| InstallStepLog { name, status: if i < 4 { StepLogStatus::Done } else if i == 4 { StepLogStatus::Running } else { StepLogStatus::Pending } })
                .collect();
            s.progress_percent = 42;
            s.progress_status = "Copying the system to your disk".into();
            s.progress_eta_secs = Some(372);
        }
        _ => {}
    }
    s
}

/// The other pictures: a sheet or a screen that a page opens, by file name.
pub const EXTRA: [(&str, Page); 3] = [("06c-avatar-picker", Page::Account), ("04b-manual-partition", Page::Disk), ("04c-partition-edit", Page::Disk)];

/// The sample computer with the sheet or screen of `EXTRA` open.
pub fn sample_extra(name: &str, page: Page) -> InstallerState {
    use crate::partplan::{from_lsblk, Use};
    let mut s = sample(page);
    if name.starts_with("06c") {
        s.setup_hit(super::Hit::AvatarToggle);
        s.setup_hit(super::Hit::AvatarTab(3));
        s.setup_hit(super::Hit::AvatarPick(0));
        s.focus_zone = crate::interact::FocusZone::Primary;
    }
    if name.starts_with("04") {
        // Windows was made smaller in Windows itself; the space after it is free
        const JSON: &str = r#"{"blockdevices":[{"pttype":"gpt","children":[
            {"name":"nvme0n1p1","type":"part","start":2048,"size":209715200,"fstype":"vfat","label":null,"parttypename":"EFI System"},
            {"name":"nvme0n1p2","type":"part","start":411648,"size":16777216,"fstype":null,"label":null,"parttypename":"Microsoft reserved"},
            {"name":"nvme0n1p3","type":"part","start":444416,"size":250059350016,"fstype":"ntfs","label":null,"parttypename":"Microsoft basic data"},
            {"name":"nvme0n1p4","type":"part","start":488841216,"size":734003200,"fstype":"ntfs","label":null,"parttypename":"Windows recovery environment"}]}]}"#;
        s.choose_mode(PartitionMode::Manual);
        s.step = Step::ManualPartition;
        let mut p = from_lsblk("/dev/nvme0n1", s.disks[0].size_bytes, JSON, &s.disks[0].detected_oses);
        if let Some(p) = p.as_mut() {
            p.open_edit();
            p.sheet_use(Use::Efi);
            p.accept();
            p.open_add();
            p.sheet_fraction(0.6);
            if !name.starts_with("04c") {
                p.accept();
            }
        }
        s.plan = p;
    }
    s
}

pub fn file_name(page: Page) -> String {
    format!("{}.png", page.slug())
}

pub fn render(page: Page, o: &Options) -> Renderer {
    render_state(&sample(page), o)
}

pub fn render_state(s: &InstallerState, o: &Options) -> Renderer {
    let (w, h) = ((o.size.0 as f32 / o.scale).round() as u32, (o.size.1 as f32 / o.scale).round() as u32);
    let mut theme = if o.dark { Theme::dark() } else { Theme::light() };
    theme.reduce_motion = true;
    let mut buf = Renderer::new_scaled_f(w, h, o.scale);
    super::draw(&mut buf, &theme, s);
    buf
}

pub fn run(o: &Options) -> std::io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(&o.dir)?;
    let mut shots: Vec<(String, InstallerState)> = Page::ALL.iter().map(|p| (file_name(*p), sample(*p))).collect();
    shots.extend(EXTRA.iter().map(|(n, p)| (format!("{n}.png"), sample_extra(n, *p))));
    shots.sort_by(|a, b| a.0.cmp(&b.0));
    shots
        .into_iter()
        .map(|(name, s)| {
            let path = o.dir.join(name);
            write_png(&path, &render_state(&s, o))?;
            Ok(path)
        })
        .collect()
}

fn write_png(path: &Path, buf: &Renderer) -> std::io::Result<()> {
    let (w, h) = buf.size_px();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = buf.pixels().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut wr = enc.write_header().map_err(std::io::Error::other)?;
    wr.write_image_data(&rgb).map_err(std::io::Error::other)
}
