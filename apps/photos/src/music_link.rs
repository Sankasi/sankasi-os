//! BL3451: the Photos slideshow and the music that plays beside it. Photos does not know the Music app: it speaks MPRIS
//! (`org.mpris.MediaPlayer2.Player` on the session bus) to whichever player is playing when the slideshow starts. Pausing the slideshow
//! pauses that player, resuming resumes it (only if the slideshow was what paused it), and ending the slideshow gives the music back as it
//! was. A transition never touches the music: it keeps playing across the pictures. The bus is worked from a thread of its own, so the
//! window never waits on D-Bus; a call is queued the moment the control is used (well inside the 50 ms the row asks for).
use std::sync::mpsc;

/// What the link needs of the bus: which player is playing, whether one still is, and the two commands.
pub trait Bus: Send + 'static {
    /// The name of a player that is playing now (the first one, when several are).
    fn playing(&mut self) -> Option<String>;
    fn is_playing(&mut self, who: &str) -> bool;
    fn pause(&mut self, who: &str);
    fn play(&mut self, who: &str);
}

/// The coupling's own state: the player the slideshow found playing, and whether the slideshow is what paused it.
#[derive(Debug, Default)]
pub struct Coupling {
    player: Option<String>,
    paused_by_us: bool,
}

impl Coupling {
    /// The slideshow began: remember the player that is playing, if any.
    pub fn start(&mut self, bus: &mut dyn Bus) {
        self.player = bus.playing();
        self.paused_by_us = false;
    }

    /// The slideshow was paused: the music pauses with it, if it is still playing (a person who paused it already is left alone).
    pub fn pause(&mut self, bus: &mut dyn Bus) {
        let Some(p) = self.player.clone() else { return };
        if !self.paused_by_us && bus.is_playing(&p) {
            bus.pause(&p);
            self.paused_by_us = true;
        }
    }

    /// The slideshow goes on: the music goes on, if the slideshow paused it.
    pub fn resume(&mut self, bus: &mut dyn Bus) {
        if self.paused_by_us {
            if let Some(p) = self.player.clone() {
                bus.play(&p);
            }
            self.paused_by_us = false;
        }
    }

    /// The slideshow ended: the music is as it was before (resumed if the slideshow paused it).
    pub fn end(&mut self, bus: &mut dyn Bus) {
        self.resume(bus);
        self.player = None;
    }
}

enum Cmd {
    Start,
    Pause,
    Resume,
    End,
    /// answers when everything before it has been done (tests, and the exit of the app)
    Sync(mpsc::Sender<()>),
}

/// The link the window holds: commands go to the thread that owns the bus.
pub struct MusicLink {
    tx: mpsc::Sender<Cmd>,
}

impl MusicLink {
    pub fn with_bus(mut bus: impl Bus) -> MusicLink {
        let (tx, rx) = mpsc::channel::<Cmd>();
        std::thread::Builder::new()
            .name("photos-music-link".into())
            .spawn(move || {
                let mut c = Coupling::default();
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        Cmd::Start => c.start(&mut bus),
                        Cmd::Pause => c.pause(&mut bus),
                        Cmd::Resume => c.resume(&mut bus),
                        Cmd::End => c.end(&mut bus),
                        Cmd::Sync(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            })
            .ok();
        MusicLink { tx }
    }

    /// The link to the session bus; None when there is no session bus (the slideshow then has no music to keep in step).
    pub fn session() -> Option<MusicLink> {
        Some(MusicLink::with_bus(ZBus::connect(None).ok()?))
    }

    pub fn slideshow_started(&self) {
        let _ = self.tx.send(Cmd::Start);
    }
    pub fn slideshow_paused(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }
    pub fn slideshow_resumed(&self) {
        let _ = self.tx.send(Cmd::Resume);
    }
    pub fn slideshow_ended(&self) {
        let _ = self.tx.send(Cmd::End);
    }

    /// Wait until the commands sent so far have been carried out.
    pub fn sync(&self) {
        let (done, wait) = mpsc::channel();
        if self.tx.send(Cmd::Sync(done)).is_ok() {
            let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
        }
    }
}

const PLAYER_PREFIX: &str = "org.mpris.MediaPlayer2.";
const OBJECT: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

impl Drop for MusicLink {
    /// The window closes in the middle of a show: the music it paused is given back.
    fn drop(&mut self) {
        self.slideshow_ended();
        self.sync();
    }
}

/// The real bus: zbus on a runtime of this thread's own.
pub struct ZBus {
    rt: tokio::runtime::Runtime,
    conn: zbus::Connection,
}

impl ZBus {
    /// Connect to the session bus (`None`) or to the bus at `address`.
    pub fn connect(address: Option<&str>) -> Result<ZBus, String> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        let conn = rt
            .block_on(async {
                match address {
                    Some(a) => zbus::connection::Builder::address(a)?.build().await,
                    None => zbus::Connection::session().await,
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ZBus { rt, conn })
    }

    fn proxy(&self, who: &str) -> zbus::Result<zbus::Proxy<'static>> {
        self.rt.block_on(
            zbus::proxy::Builder::<zbus::Proxy>::new(&self.conn)
                .destination(who.to_string())?
                .path(OBJECT)?
                .interface(PLAYER_IFACE)?
                .cache_properties(zbus::proxy::CacheProperties::No)
                .build(),
        )
    }

    fn status(&self, who: &str) -> Option<String> {
        let p = self.proxy(who).ok()?;
        self.rt.block_on(p.get_property::<String>("PlaybackStatus")).ok()
    }
}

impl Bus for ZBus {
    fn playing(&mut self) -> Option<String> {
        let names = self.rt.block_on(async { zbus::fdo::DBusProxy::new(&self.conn).await?.list_names().await }).ok()?;
        names.into_iter().map(|n| n.to_string()).filter(|n| n.starts_with(PLAYER_PREFIX)).find(|n| self.status(n).as_deref() == Some("Playing"))
    }

    fn is_playing(&mut self, who: &str) -> bool {
        self.status(who).as_deref() == Some("Playing")
    }

    fn pause(&mut self, who: &str) {
        if let Ok(p) = self.proxy(who) {
            let _ = self.rt.block_on(p.call_method("Pause", &()));
        }
    }

    fn play(&mut self, who: &str) {
        if let Ok(p) = self.proxy(who) {
            let _ = self.rt.block_on(p.call_method("Play", &()));
        }
    }
}

#[cfg(test)]
#[path = "music_link_tests.rs"]
mod music_link_tests;
