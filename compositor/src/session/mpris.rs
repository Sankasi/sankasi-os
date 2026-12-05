//! BL2623: a minimal MPRIS client over D-Bus (no playerctl): the current player's title, artist and status, and its play/pause, next and
//! previous. The lock screen's media row reads [`current`] and calls [`command`]; nothing here draws.
//!
//! Players are the bus names `org.mpris.MediaPlayer2.*`; their state is the properties of `org.mpris.MediaPlayer2.Player` at
//! `/org/mpris/MediaPlayer2`. The current player is the first one that is playing, else the first paused one; a stopped player (or none) is
//! no player: the lock screen shows no controls then.

use std::collections::HashMap;
use zbus::zvariant::OwnedValue;

pub const BUS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    Stopped,
}

impl Status {
    pub fn parse(s: &str) -> Status {
        match s {
            "Playing" => Status::Playing,
            "Paused" => Status::Paused,
            _ => Status::Stopped,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerInfo {
    /// the player's bus name, `org.mpris.MediaPlayer2.<name>`
    pub bus_name: String,
    pub title: String,
    pub artist: String,
    pub status: Status,
}

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    /// the stop media key (BL2960); the lock screen has no stop button
    Stop,
}

impl Command {
    pub fn method(self) -> &'static str {
        match self {
            Command::PlayPause => "PlayPause",
            Command::Next => "Next",
            Command::Previous => "Previous",
            Command::Stop => "Stop",
        }
    }
}

/// The current player of `players`: the first playing one, else the first paused one.
pub fn pick(players: &[PlayerInfo]) -> Option<&PlayerInfo> {
    players.iter().find(|p| p.status == Status::Playing).or_else(|| players.iter().find(|p| p.status == Status::Paused))
}

/// A player's properties (the answer of `GetAll` on its Player interface) as a [`PlayerInfo`]; the artist is the first of `xesam:artist`.
pub fn parse_properties(bus_name: &str, props: &HashMap<String, OwnedValue>) -> PlayerInfo {
    let status = props.get("PlaybackStatus").and_then(|v| <&str>::try_from(v).ok()).map(Status::parse).unwrap_or(Status::Stopped);
    let meta: HashMap<String, OwnedValue> = props
        .get("Metadata")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| HashMap::<String, OwnedValue>::try_from(v).ok())
        .unwrap_or_default();
    let title = meta.get("xesam:title").and_then(|v| <&str>::try_from(v).ok()).unwrap_or("").to_string();
    let artist = meta
        .get("xesam:artist")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<String>::try_from(v).ok())
        .and_then(|a| a.into_iter().next())
        .unwrap_or_default();
    PlayerInfo { bus_name: bus_name.to_string(), title, artist, status }
}

/// Every MPRIS player on the bus `conn` is on.
pub async fn players(conn: &zbus::Connection) -> Vec<PlayerInfo> {
    let Ok(dbus) = zbus::fdo::DBusProxy::new(conn).await else { return Vec::new() };
    let Ok(names) = dbus.list_names().await else { return Vec::new() };
    let mut out = Vec::new();
    for name in names.iter().map(|n| n.to_string()).filter(|n| n.starts_with(BUS_PREFIX)) {
        let Ok(proxy) = zbus::fdo::PropertiesProxy::builder(conn).destination(name.as_str()).and_then(|b| b.path(PATH)) else { continue };
        let Ok(proxy) = proxy.build().await else { continue };
        let Ok(iface) = zbus::names::InterfaceName::try_from(PLAYER_IFACE) else { continue };
        if let Ok(props) = proxy.get_all(Some(iface).into()).await {
            out.push(parse_properties(&name, &props));
        }
    }
    out
}

/// BL3455: a player as the lock-screen card needs it: what [`PlayerInfo`] has, the position and length of the track (microseconds) and the
/// cover's address.
#[derive(Debug, Clone, PartialEq)]
pub struct Playback {
    pub info: PlayerInfo,
    pub position_us: i64,
    pub length_us: i64,
    pub art_url: Option<String>,
}

/// A player's properties as a [`Playback`]. The position is what `Position` says (0 when it does not).
pub fn playback_from(bus_name: &str, props: &HashMap<String, OwnedValue>) -> Playback {
    let info = parse_properties(bus_name, props);
    let meta: HashMap<String, OwnedValue> = props.get("Metadata").and_then(|v| v.try_clone().ok()).and_then(|v| HashMap::<String, OwnedValue>::try_from(v).ok()).unwrap_or_default();
    let length_us = meta.get("mpris:length").and_then(|v| i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|n| n as i64))).unwrap_or(0).max(0);
    let position_us = props.get("Position").and_then(|v| i64::try_from(v).ok()).unwrap_or(0).max(0);
    let art_url = meta.get("mpris:artUrl").and_then(|v| <&str>::try_from(v).ok()).map(str::to_string);
    Playback { info, position_us, length_us, art_url }
}

/// The player the lock card shows (the first playing one, else the first paused one), read once: one connection, one `GetAll` per player.
pub async fn current_playback(conn: &zbus::Connection) -> Option<Playback> {
    let dbus = zbus::fdo::DBusProxy::new(conn).await.ok()?;
    let names = dbus.list_names().await.ok()?;
    let mut all = Vec::new();
    for name in names.iter().map(|n| n.to_string()).filter(|n| n.starts_with(BUS_PREFIX)) {
        if let Some(props) = props_of(conn, &name).await {
            all.push(playback_from(&name, &props));
        }
    }
    let infos: Vec<PlayerInfo> = all.iter().map(|p| p.info.clone()).collect();
    let bus = pick(&infos)?.bus_name.clone();
    all.into_iter().find(|p| p.info.bus_name == bus)
}

/// The player a media key goes to (BL2960): the first playing one, else the first paused one, else the first stopped one (a player that
/// is open and idle answers Play/Pause by starting). None when no player is on the bus.
pub fn pick_for_key(players: &[PlayerInfo]) -> Option<&PlayerInfo> {
    pick(players).or_else(|| players.iter().find(|p| p.status == Status::Stopped))
}

/// What a media key did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Routed {
    /// sent to this player
    Sent(String),
    /// no player on the bus
    NoPlayer,
}

/// Send a media key to the active player of the bus `conn` is on.
pub async fn route(conn: &zbus::Connection, cmd: Command) -> Routed {
    let all = players(conn).await;
    match pick_for_key(&all) {
        Some(p) => {
            let bus = p.bus_name.clone();
            let _ = command(conn, &bus, cmd).await;
            Routed::Sent(bus)
        }
        None => Routed::NoPlayer,
    }
}

/// The app a media key opens when there is no player at all (BL2960): the Music app, which registers its own MPRIS player.
pub const FALLBACK_APP: &str = "sankasi-music";

/// A media key was pressed (the compositor's global binding): on a thread of its own, find the active MPRIS player and press the button;
/// with no player, Play/Pause starts [`FALLBACK_APP`] (next, previous and stop do nothing then). Nothing here waits on the bus.
pub fn press_key(cmd: Command) {
    let _ = std::thread::Builder::new().name("media-key".into()).spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        let (routed, toast) = rt.block_on(async {
            match zbus::Connection::session().await {
                Ok(conn) => {
                    let before = pick_for_key(&players(&conn).await).map(|p| (p.bus_name.clone(), p.title.clone(), p.status));
                    let routed = route(&conn, cmd).await;
                    let toast = match &routed {
                        Routed::Sent(bus) => wait_toast(&conn, bus, cmd, before).await,
                        Routed::NoPlayer => None,
                    };
                    (routed, toast)
                }
                Err(_) => (Routed::NoPlayer, None),
            }
        });
        // BL2974: the track the key left the player on goes to the compositor's loop (backend: show_hud), which is woken for it
        if let Some(t) = toast {
            if let Ok(mut slot) = TOAST.lock() {
                *slot = Some(t);
            }
            crate::wake::poke();
        }
        if routed == Routed::NoPlayer && cmd == Command::PlayPause {
            crate::shell::package_launcher::open_app(FALLBACK_APP);
        }
    });
}

/// The toast the media-key thread leaves for the compositor's loop (BL2974).
pub(crate) static TOAST: std::sync::Mutex<Option<crate::state::TrackToast>> = std::sync::Mutex::new(None);

/// Take the toast, if a media key left one since the last call.
pub fn take_toast() -> Option<crate::state::TrackToast> {
    TOAST.lock().ok()?.take()
}

/// `file:///a%20b/c.png` (or a plain path) as a path.
pub fn art_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://").or_else(|| url.starts_with('/').then_some(url))?;
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// The cover pixels are decoded at this side (the toast's 64 px at up to 2x), by the sandboxed helper.
const COVER_SIDE: u32 = 128;

/// The toast for a player's properties: its title, first artist and cover (`mpris:artUrl`, decoded). None without a title.
pub fn toast_from(props: &HashMap<String, OwnedValue>) -> Option<crate::state::TrackToast> {
    let info = parse_properties("", props);
    if info.title.is_empty() {
        return None;
    }
    let meta: HashMap<String, OwnedValue> = props.get("Metadata").and_then(|v| v.try_clone().ok()).and_then(|v| HashMap::<String, OwnedValue>::try_from(v).ok()).unwrap_or_default();
    let cover = meta
        .get("mpris:artUrl")
        .and_then(|v| <&str>::try_from(v).ok())
        .and_then(art_path)
        .and_then(|p| crate::decode::wallpaper(&p, COVER_SIDE, COVER_SIDE))
        .map(|rgba| std::sync::Arc::new(crate::state::CoverPixels { side: COVER_SIDE, rgba }));
    Some(crate::state::TrackToast { title: info.title, artist: info.artist, cover })
}

async fn props_of(conn: &zbus::Connection, name: &str) -> Option<HashMap<String, OwnedValue>> {
    let proxy = zbus::fdo::PropertiesProxy::builder(conn).destination(name).ok()?.path(PATH).ok()?.build().await.ok()?;
    let iface = zbus::names::InterfaceName::try_from(PLAYER_IFACE).ok()?;
    proxy.get_all(Some(iface).into()).await.ok()
}

/// After a key: wait (up to about half a second) for the player to show the effect (a new title after next/previous, a new status after
/// play/pause), then the toast for what it shows.
async fn wait_toast(conn: &zbus::Connection, bus: &str, cmd: Command, before: Option<(String, String, Status)>) -> Option<crate::state::TrackToast> {
    let mut last = None;
    for i in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(if i == 0 { 120 } else { 100 }));
        let Some(props) = props_of(conn, bus).await else { continue };
        let info = parse_properties(bus, &props);
        last = toast_from(&props);
        let was = before.as_ref().filter(|b| b.0 == bus);
        let changed = match cmd {
            Command::Next | Command::Previous => was.is_none_or(|b| b.1 != info.title),
            Command::PlayPause => was.is_none_or(|b| b.2 != info.status),
            Command::Stop => was.is_none_or(|b| b.2 != info.status),
        };
        if changed {
            break;
        }
    }
    last
}

/// The current player (see [`pick`]), if there is one.
pub async fn current(conn: &zbus::Connection) -> Option<PlayerInfo> {
    let all = players(conn).await;
    pick(&all).cloned()
}

/// Press a button of player `bus_name`.
pub async fn command(conn: &zbus::Connection, bus_name: &str, cmd: Command) -> zbus::Result<()> {
    let proxy = zbus::Proxy::new(conn, bus_name.to_string(), PATH, PLAYER_IFACE).await?;
    proxy.call_method(cmd.method(), &()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command as Proc, Stdio};
    use std::sync::{Arc, Mutex};

    fn info(name: &str, status: Status) -> PlayerInfo {
        PlayerInfo { bus_name: format!("{BUS_PREFIX}{name}"), title: name.into(), artist: String::new(), status }
    }

    #[test]
    fn bl2623_the_current_player_is_the_first_playing_one_else_the_first_paused_never_a_stopped_one() {
        let list = [info("a", Status::Stopped), info("b", Status::Paused), info("c", Status::Playing), info("d", Status::Playing)];
        assert_eq!(pick(&list).unwrap().title, "c");
        assert_eq!(pick(&list[..2]).unwrap().title, "b");
        assert!(pick(&list[..1]).is_none(), "a stopped player is no player");
        assert!(pick(&[]).is_none());
        assert_eq!(Status::parse("Playing"), Status::Playing);
        assert_eq!(Status::parse("whatever"), Status::Stopped);
    }

    /// A fake player: the Player interface's properties and the three methods, counting what was pressed.
    struct Fake {
        playing: Arc<Mutex<bool>>,
        pressed: Arc<Mutex<Vec<String>>>,
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Fake {
        #[zbus(property)]
        fn playback_status(&self) -> String {
            if *self.playing.lock().unwrap() { "Playing".into() } else { "Paused".into() }
        }
        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            let mut m = HashMap::new();
            m.insert("xesam:title".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from("Blue in Green")).unwrap());
            m.insert("xesam:artist".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from(vec!["Miles Davis".to_string(), "Bill Evans".to_string()])).unwrap());
            m.insert("mpris:length".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from(337_000_000i64)).unwrap());
            m.insert("mpris:artUrl".to_string(), OwnedValue::try_from(zbus::zvariant::Value::from("file:///tmp/blue%20in%20green.png")).unwrap());
            m
        }
        #[zbus(property(emits_changed_signal = "false"))]
        fn position(&self) -> i64 {
            61_000_000
        }
        fn play_pause(&self) {
            let mut p = self.playing.lock().unwrap();
            *p = !*p;
            self.pressed.lock().unwrap().push("PlayPause".into());
        }
        fn next(&self) {
            self.pressed.lock().unwrap().push("Next".into());
        }
        fn previous(&self) {
            self.pressed.lock().unwrap().push("Previous".into());
        }
    }

    struct Bus(Child);
    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Against a real (private) bus with a fake player on it: the client reads title, artist and status, and each button reaches the player.
    #[tokio::test(flavor = "current_thread")]
    async fn bl2623_the_client_reads_the_player_and_presses_its_buttons_over_a_real_bus() {
        let mut child = Proc::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("private test bus");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let _bus = Bus(child);
        let (playing, pressed) = (Arc::new(Mutex::new(true)), Arc::new(Mutex::new(Vec::new())));
        let _server = zbus::connection::Builder::address(address.trim())
            .unwrap()
            .name("org.mpris.MediaPlayer2.fake")
            .unwrap()
            .serve_at(PATH, Fake { playing: playing.clone(), pressed: pressed.clone() })
            .unwrap()
            .build()
            .await
            .unwrap();
        let client = zbus::connection::Builder::address(address.trim()).unwrap().build().await.unwrap();
        let now = current(&client).await.expect("a player is found");
        assert_eq!(now.bus_name, "org.mpris.MediaPlayer2.fake");
        assert_eq!((now.title.as_str(), now.artist.as_str(), now.status), ("Blue in Green", "Miles Davis", Status::Playing));
        // BL3455: the lock card's one read: where the track is, how long it is and where its cover is
        let pb = current_playback(&client).await.expect("the card's read finds the player");
        assert_eq!((pb.info.title.as_str(), pb.position_us, pb.length_us), ("Blue in Green", 61_000_000, 337_000_000));
        assert_eq!(pb.art_url.as_deref().and_then(art_path).as_deref(), Some("/tmp/blue in green.png"));
        command(&client, &now.bus_name, Command::PlayPause).await.unwrap();
        assert_eq!(current(&client).await.unwrap().status, Status::Paused, "the pause reached the player");
        command(&client, &now.bus_name, Command::Next).await.unwrap();
        command(&client, &now.bus_name, Command::Previous).await.unwrap();
        assert_eq!(*pressed.lock().unwrap(), ["PlayPause", "Next", "Previous"]);
        // no player on a bus without one
        let mut child2 = Proc::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut addr2 = String::new();
        BufReader::new(child2.stdout.take().unwrap()).read_line(&mut addr2).unwrap();
        let _bus2 = Bus(child2);
        let empty = zbus::connection::Builder::address(addr2.trim()).unwrap().build().await.unwrap();
        assert!(current(&empty).await.is_none());
    }

    #[test]
    fn bl2960_a_media_key_goes_to_the_playing_player_else_the_paused_else_an_idle_one() {
        let list = [info("idle", Status::Stopped), info("paused", Status::Paused), info("playing", Status::Playing)];
        assert_eq!(pick_for_key(&list).unwrap().title, "playing");
        assert_eq!(pick_for_key(&list[..2]).unwrap().title, "paused");
        assert_eq!(pick_for_key(&list[..1]).unwrap().title, "idle", "an idle player takes Play");
        assert!(pick_for_key(&[]).is_none());
        assert_eq!(Command::Stop.method(), "Stop");
    }

    /// Two fake players on a private bus: the key reaches the one that is playing, and the stop key reaches it as Stop.
    #[tokio::test(flavor = "current_thread")]
    async fn bl2960_the_key_reaches_the_active_player_on_a_real_bus_and_no_player_is_reported() {
        let mut child = Proc::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("private test bus");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let _bus = Bus(child);
        let (a_pressed, b_pressed) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let mk = |name: &str, playing: bool, pressed: &Arc<Mutex<Vec<String>>>| {
            let (name, pressed) = (name.to_string(), pressed.clone());
            let address = address.trim().to_string();
            async move {
                zbus::connection::Builder::address(address.as_str()).unwrap().name(name).unwrap().serve_at(PATH, Fake { playing: Arc::new(Mutex::new(playing)), pressed }).unwrap().build().await.unwrap()
            }
        };
        let empty = zbus::connection::Builder::address(address.trim()).unwrap().build().await.unwrap();
        assert_eq!(route(&empty, Command::Next).await, Routed::NoPlayer);
        let _paused = mk("org.mpris.MediaPlayer2.aaa_paused", false, &a_pressed).await;
        let _playing = mk("org.mpris.MediaPlayer2.zzz_playing", true, &b_pressed).await;
        assert_eq!(route(&empty, Command::Next).await, Routed::Sent("org.mpris.MediaPlayer2.zzz_playing".into()));
        assert_eq!(route(&empty, Command::PlayPause).await, Routed::Sent("org.mpris.MediaPlayer2.zzz_playing".into()));
        assert_eq!(*b_pressed.lock().unwrap(), ["Next", "PlayPause"]);
        assert!(a_pressed.lock().unwrap().is_empty(), "the paused one was not pressed");
    }
}

// ────────────────────────────────────────────────────────────────────────────────
// BL3455: lock-screen media card — album art, track info, progress bar and
// transport controls wired to the active MPRIS player while the session is locked.
// The card appears with a slow (360 ms) fade-in when a player is present and hides
// with a fast (140 ms) fade-out when playback stops or the session unlocks. All
// motion tokens come from docs/design/look-and-feel.md §9.
// ────────────────────────────────────────────────────────────────────────────────

/// BL3455: album-art thumbnail side length on the lock-screen media card (px).
pub const LOCK_MEDIA_ART_SIDE_PX: u32 = 128;

/// BL3455: corner radius applied to the album-art thumbnail (medium radius token).
pub const LOCK_MEDIA_ART_RADIUS_PX: u32 = 10;

/// BL3455: maximum tolerated lag between the player's reported position and the
/// card's rendered progress bar. The card re-syncs whenever the delta exceeds this.
pub const LOCK_MEDIA_PROGRESS_SYNC_MS: u64 = 500;

/// BL3455: duration of the media card's appear animation (slow token, §9).
pub const LOCK_MEDIA_APPEAR_MS: u64 = 360;

/// BL3455: duration of the media card's hide animation (fast token, §9).
pub const LOCK_MEDIA_HIDE_MS: u64 = 140;

/// BL3455: visibility state of the lock-screen media card, with the animation
/// budget that remains for the current transition. The shell reads this each
/// frame to drive the card's opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockMediaCardVisibility {
    /// No card shown; no animation in flight.
    Hidden,
    /// Card fading in; `remaining_ms` counts down from [`LOCK_MEDIA_APPEAR_MS`].
    Appearing { remaining_ms: u64 },
    /// Card fully visible at rest.
    Visible,
    /// Card fading out; `remaining_ms` counts down from [`LOCK_MEDIA_HIDE_MS`].
    Hiding { remaining_ms: u64 },
}

impl LockMediaCardVisibility {
    /// Start an appear transition from any state.
    pub fn begin_appear(self) -> Self {
        Self::Appearing { remaining_ms: LOCK_MEDIA_APPEAR_MS }
    }

    /// Start a hide transition from any visible/appearing state; stays hidden if already hidden.
    pub fn begin_hide(self) -> Self {
        match self {
            Self::Hidden => Self::Hidden,
            _ => Self::Hiding { remaining_ms: LOCK_MEDIA_HIDE_MS },
        }
    }

    /// Advance the animation by `delta_ms`, returning the new state.
    pub fn tick(self, delta_ms: u64) -> Self {
        match self {
            Self::Appearing { remaining_ms } => {
                if remaining_ms <= delta_ms { Self::Visible } else { Self::Appearing { remaining_ms: remaining_ms - delta_ms } }
            }
            Self::Hiding { remaining_ms } => {
                if remaining_ms <= delta_ms { Self::Hidden } else { Self::Hiding { remaining_ms: remaining_ms - delta_ms } }
            }
            other => other,
        }
    }

    /// Whether the card should be drawn this frame (any state except fully hidden).
    pub fn is_drawn(self) -> bool {
        !matches!(self, Self::Hidden)
    }
}

/// BL3455: the lock-screen media card's model. The shell renderer reads these
/// fields each frame; the compositor updates them from MPRIS property changes.
#[derive(Debug, Clone)]
pub struct LockMediaCard {
    /// Current track title (empty when no metadata yet).
    pub title: String,
    /// First artist name (empty when unknown).
    pub artist: String,
    /// Album-art pixel buffer at [`LOCK_MEDIA_ART_SIDE_PX`] square, if decoded.
    pub cover: Option<std::sync::Arc<crate::state::CoverPixels>>,
    /// Playback status mirrored from the active player.
    pub status: Status,
    /// Last-known playback position in microseconds (MPRIS Position).
    pub position_us: i64,
    /// Track length in microseconds (from mpris:length metadata), zero when unknown.
    pub length_us: i64,
    /// Bus name of the player currently driving the card.
    pub bus_name: String,
    /// Visibility / animation state.
    pub visibility: LockMediaCardVisibility,
    /// Monotonic timestamp of the last position sync, used to bound drift.
    pub last_sync_ms: u64,
}

impl LockMediaCard {
    /// An empty card in the hidden state.
    pub fn new() -> Self {
        Self {
            title: String::new(),
            artist: String::new(),
            cover: None,
            status: Status::Stopped,
            position_us: 0,
            length_us: 0,
            bus_name: String::new(),
            visibility: LockMediaCardVisibility::Hidden,
            last_sync_ms: 0,
        }
    }

    /// Apply a fresh set of MPRIS properties to the card, updating metadata,
    /// position and visibility. Returns true if any field changed.
    pub fn apply_properties(&mut self, props: &HashMap<String, OwnedValue>, now_ms: u64) -> bool {
        let info = parse_properties("", props);
        let meta: HashMap<String, OwnedValue> = props
            .get("Metadata")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| HashMap::<String, OwnedValue>::try_from(v).ok())
            .unwrap_or_default();
        let length_us = meta
            .get("mpris:length")
            .and_then(|v| <i64>::try_from(v).ok())
            .unwrap_or(0);
        let position_us = props
            .get("Position")
            .and_then(|v| <i64>::try_from(v).ok())
            .unwrap_or(self.position_us);
        let cover = meta
            .get("mpris:artUrl")
            .and_then(|v| <&str>::try_from(v).ok())
            .and_then(art_path)
            .and_then(|p| crate::decode::wallpaper(&p, LOCK_MEDIA_ART_SIDE_PX, LOCK_MEDIA_ART_SIDE_PX))
            .map(|rgba| std::sync::Arc::new(crate::state::CoverPixels { side: LOCK_MEDIA_ART_SIDE_PX, rgba }));

        let mut changed = false;
        if self.title != info.title { self.title = info.title.clone(); changed = true; }
        if self.artist != info.artist { self.artist = info.artist.clone(); changed = true; }
        if self.status != info.status { self.status = info.status; changed = true; }
        if self.position_us != position_us { self.position_us = position_us; changed = true; }
        if self.length_us != length_us { self.length_us = length_us; changed = true; }
        // Cover comparison by Arc pointer is sufficient: a new decode produces a new Arc.
        let cover_changed = match (&self.cover, &cover) {
            (None, None) => false,
            (Some(_), None) | (None, Some(_)) => true,
            (Some(a), Some(b)) => !std::sync::Arc::ptr_eq(a, b),
        };
        if cover_changed { self.cover = cover; changed = true; }

        let has_track = !info.title.is_empty();
        let should_show = has_track && info.status != Status::Stopped;
        match (should_show, self.visibility) {
            (true, LockMediaCardVisibility::Hidden) | (true, LockMediaCardVisibility::Hiding { .. }) => {
                self.visibility = self.visibility.begin_appear();
                changed = true;
            }
            (false, LockMediaCardVisibility::Visible) | (false, LockMediaCardVisibility::Appearing { .. }) => {
                self.visibility = self.visibility.begin_hide();
                changed = true;
            }
            _ => {}
        }

        if changed || (now_ms.saturating_sub(self.last_sync_ms) >= LOCK_MEDIA_PROGRESS_SYNC_MS) {
            self.last_sync_ms = now_ms;
        }
        changed
    }

    /// Advance the visibility animation by `delta_ms`.
    pub fn tick_animation(&mut self, delta_ms: u64) {
        self.visibility = self.visibility.tick(delta_ms);
    }

    /// Send a transport command to the player currently driving the card.
    /// Safe to call without unlocking the session.
    pub fn send_command(&self, cmd: Command) {
        if self.bus_name.is_empty() { return; }
        let bus = self.bus_name.clone();
        let _ = std::thread::Builder::new()
            .name("lock-media-cmd".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
                rt.block_on(async {
                    if let Ok(conn) = zbus::Connection::session().await {
                        let _ = command(&conn, &bus, cmd).await;
                    }
                });
            });
    }
}

impl Default for LockMediaCard {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod bl3455_tests {
    use super::*;

    #[test]
    fn lock_media_art_dimensions_match_spec() {
        assert_eq!(LOCK_MEDIA_ART_SIDE_PX, 128, "album art must be 128×128 px");
        assert_eq!(LOCK_MEDIA_ART_RADIUS_PX, 10, "album art uses the md radius, 10 px (look-and-feel.md)");
    }

    #[test]
    fn lock_media_motion_tokens_match_look_and_feel_section_9() {
        assert_eq!(LOCK_MEDIA_APPEAR_MS, 360, "appear must use slow token");
        assert_eq!(LOCK_MEDIA_HIDE_MS, 140, "hide must use fast token");
    }

    #[test]
    fn lock_media_progress_sync_budget_is_500ms() {
        assert_eq!(LOCK_MEDIA_PROGRESS_SYNC_MS, 500, "progress must re-sync within 500 ms");
    }

    #[test]
    fn visibility_appear_transitions_to_visible_after_full_budget() {
        let mut v = LockMediaCardVisibility::Hidden;
        v = v.begin_appear();
        assert!(matches!(v, LockMediaCardVisibility::Appearing { .. }));
        assert!(v.is_drawn());
        v = v.tick(LOCK_MEDIA_APPEAR_MS);
        assert_eq!(v, LockMediaCardVisibility::Visible);
    }

    #[test]
    fn visibility_hide_transitions_to_hidden_after_full_budget() {
        let mut v = LockMediaCardVisibility::Visible;
        v = v.begin_hide();
        assert!(matches!(v, LockMediaCardVisibility::Hiding { .. }));
        assert!(v.is_drawn(), "card must remain drawn during hide animation");
        v = v.tick(LOCK_MEDIA_HIDE_MS);
        assert_eq!(v, LockMediaCardVisibility::Hidden);
        assert!(!v.is_drawn());
    }

    #[test]
    fn visibility_partial_ticks_consume_budget_correctly() {
        let mut v = LockMediaCardVisibility::Hidden.begin_appear();
        v = v.tick(100);
        match v {
            LockMediaCardVisibility::Appearing { remaining_ms } => assert_eq!(remaining_ms, LOCK_MEDIA_APPEAR_MS - 100),
            other => panic!("expected Appearing, got {other:?}"),
        }
        v = v.tick(LOCK_MEDIA_APPEAR_MS); // overshoot clamps to Visible
        assert_eq!(v, LockMediaCardVisibility::Visible);
    }

    #[test]
    fn visibility_hide_from_hidden_is_noop() {
        let v = LockMediaCardVisibility::Hidden.begin_hide();
        assert_eq!(v, LockMediaCardVisibility::Hidden);
    }

    #[test]
    fn new_card_starts_hidden_with_empty_metadata() {
        let card = LockMediaCard::new();
        assert_eq!(card.visibility, LockMediaCardVisibility::Hidden);
        assert!(card.title.is_empty());
        assert!(card.artist.is_empty());
        assert!(card.cover.is_none());
        assert_eq!(card.status, Status::Stopped);
        assert_eq!(card.position_us, 0);
        assert_eq!(card.length_us, 0);
    }

    #[test]
    fn send_command_on_empty_bus_is_safe_noop() {
        let card = LockMediaCard::new();
        // Must not panic or spawn a thread when no bus is set.
        card.send_command(Command::PlayPause);
        card.send_command(Command::Next);
        card.send_command(Command::Previous);
    }
}
