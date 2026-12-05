//! BL1762: a real client creates surfaces past the limit; the 257th is a protocol error naming it.
use super::bl1553_wl_tests::{fixture, pump_stage, settle, spawn_app, Cmd};

#[test]
fn bl1762_a_client_creating_300_surfaces_is_refused_at_the_257th() {
    let (mut server, mut state) = fixture();
    let (cmd, stages, _app) = spawn_app(&mut server);
    pump_stage(&mut server, &mut state, &stages, "mapped");
    settle(&mut state);
    // the app's own surface is number 1: 299 more is 300 in all
    cmd.send(Cmd::Surfaces(299)).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while server.state.surface_limit_error_at.is_none() {
        server.dispatch_clients().unwrap();
        assert!(std::time::Instant::now() < deadline, "no protocol error after 300 surfaces");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(server.state.surface_limit_error_at, Some(257), "the first refused surface is the 257th");
    assert_eq!(stages.recv_timeout(std::time::Duration::from_secs(10)).unwrap(), "refused", "the client's connection was ended with the error");
}
