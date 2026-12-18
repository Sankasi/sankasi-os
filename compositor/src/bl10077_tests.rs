//! BL10077 (owner/remove-xwayland-entirely, PREPARE): the Xwayland/XWM code path is behind the
//! `xwayland` cargo feature, which is ON in the default (shipped) build until the coordinator flips it
//! after BL10076 is verified on the test machine. These tests run in BOTH feature configurations:
//!
//!   cargo test -p sankasi-compositor --lib bl10077                                  (feature ON)
//!   cargo test -p sankasi-compositor --lib --no-default-features \
//!       --features wayland,session-dbus bl10077                                     (feature OFF)
//!
//! and they exercise the same functions the shipped paths call: `xwayland_wanted` (the session startup
//! decision), `xwayland_spawn_allowed` / `xwayland_feature_enabled` (the gate inside
//! `WaylandDisplay::start_xwayland`, its `dispatch_clients` retry and
//! `xwayland::XWaylandManager::spawn_for_client`).

/// The shipped default build carries X11 support: the gate is open, and the session decision is
/// unchanged from BL4326 (desktop wants Xwayland, kiosk and `SANKASI_NO_XWAYLAND` do not).
#[cfg(feature = "xwayland")]
#[test]
fn bl10077_the_default_build_starts_xwayland_exactly_as_before() {
    assert!(
        crate::wayland_socket::xwayland_feature_enabled(),
        "the shipped default build must keep the xwayland feature ON until the coordinator flips it"
    );
    assert!(
        crate::wayland_socket::xwayland_spawn_allowed().is_ok(),
        "the shipped spawn gate must be open"
    );
    assert!(crate::wayland_socket::xwayland_wanted(false, false), "a desktop session still starts Xwayland");
    assert!(!crate::wayland_socket::xwayland_wanted(true, false), "SANKASI_NO_XWAYLAND still switches it off");
    assert!(!crate::wayland_socket::xwayland_wanted(false, true), "the kiosk session still never starts it");
}

/// The shipped spawn paths consult the gate: `start_xwayland` refuses on it before the smithay spawn,
/// the `dispatch_clients` retry is wrapped in it, and the manager's `spawn_for_client` refuses on it.
/// Read off the shipped sources, because a unit test must not start a real X server.
#[test]
fn bl10077_every_x_server_spawn_path_consults_the_gate() {
    let socket_src = include_str!("wayland_socket.rs");
    let manager_src = include_str!("xwayland.rs");

    // the session's on-demand Xwayland + XWM start
    let start = socket_src
        .find("pub fn start_xwayland(&mut self) -> Result<u32> {")
        .expect("start_xwayland must exist");
    let spawn = socket_src[start..]
        .find("XWayland::spawn(")
        .expect("start_xwayland must spawn XWayland");
    let head = &socket_src[start..start + spawn];
    assert!(
        head.contains("xwayland_spawn_allowed()"),
        "start_xwayland must consult the gate before XWayland::spawn"
    );

    // the dispatch_clients retry (the respawn after a server exits) is behind the same feature
    let retry = socket_src
        .find("if super::xwayland_feature_enabled()")
        .expect("the dispatch_clients retry must consult the feature gate");
    let block = &socket_src[retry..retry + 400];
    assert!(block.contains("self.start_xwayland()"), "the gated retry block must be the respawn block");

    // the window decision the startup makes (xwayland_wanted) folds the feature in
    let wanted = socket_src
        .find("pub fn xwayland_wanted(no_xwayland_env: bool, kiosk: bool) -> bool {")
        .expect("xwayland_wanted must exist");
    let body = &socket_src[wanted..wanted + 400];
    assert!(
        body.contains("xwayland_feature_enabled()"),
        "xwayland_wanted must fold the feature gate in"
    );

    // the manager's own spawn path
    assert!(
        manager_src.contains("crate::wayland_socket::xwayland_spawn_allowed()"),
        "XWaylandManager::spawn_for_client must consult the same gate"
    );
}

/// A build with the feature OFF (the flip the coordinator will make) starts no X server: the gate is
/// closed, the spawn paths refuse on it, and the session decision says "not wanted" whatever the
/// environment asks.
#[cfg(not(feature = "xwayland"))]
#[test]
fn bl10077_an_off_build_starts_no_x_server_whatever_the_environment_asks() {
    assert!(
        !crate::wayland_socket::xwayland_feature_enabled(),
        "a build without the xwayland feature must report X11 support as compiled out"
    );
    let why = crate::wayland_socket::xwayland_spawn_allowed()
        .expect_err("a build without the xwayland feature must refuse every spawn");
    assert!(why.contains("xwayland"), "the refusal names the feature: {why}");
    assert!(
        !crate::wayland_socket::xwayland_wanted(false, false),
        "even a desktop session that asks for Xwayland gets none"
    );
    assert!(!crate::wayland_socket::xwayland_wanted(true, false));
    assert!(!crate::wayland_socket::xwayland_wanted(false, true));
}

/// The inventory the coordinator asked for: every place that depends on X11, so the flip (and the
/// follow-up removal the row describes) has a checklist. The doc must exist and name the entry points
/// this gate covers.
#[test]
fn bl10077_the_x11_dependency_inventory_names_every_entry_point() {
    let doc = include_str!("../../docs/bl10077-x11-dependencies.md");
    for needle in [
        "start_xwayland",
        "dispatch_clients",
        "spawn_for_client",
        "xwayland_wanted",
        "xwayland.rs",
        "x11_fullscreen.rs",
        "x11_output.rs",
        "start-session.sh",
        "build-deb.sh",
        "build-unified-deb.sh",
        "check-xwayland-build.sh",
        "apps/store",
    ] {
        assert!(doc.contains(needle), "the X11 inventory must name {needle}");
    }
}