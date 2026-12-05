//! BL1966: per-client shared-memory accounting (docs/design/fluid.md sections 19 and 20): the server counts the shared-memory
//! bytes each client's surfaces hold, shows them in diagnostics, and refuses a client's buffer beyond its cap with a named error
//! without touching any other client.
use super::bl1553_wl_tests::{fixture, pump_stage, pump_until, settle, spawn_app, Cmd};

const MAPPED_BYTES: usize = 128 * 96 * 4; // the app's own window
const SIDE: u32 = 256;
const BUF: usize = (SIDE * SIDE * 4) as usize;

#[test]
fn bl1966_a_client_at_its_cap_is_refused_by_name_and_another_client_is_unaffected() {
    let (mut server, mut state) = fixture();
    server.state.client_shm_cap = 1 << 20; // 1 MiB each
    let (cmd_a, stages_a, _a) = spawn_app(&mut server);
    pump_stage(&mut server, &mut state, &stages_a, "mapped");
    let (cmd_b, stages_b, _b) = spawn_app(&mut server);
    pump_stage(&mut server, &mut state, &stages_b, "mapped");
    settle(&mut state);

    // A allocates three 256 x 256 surfaces: under the cap
    cmd_a.send(Cmd::Buffers(3, SIDE)).unwrap();
    pump_stage(&mut server, &mut state, &stages_a, "buffers");
    let rows = server.state.client_shm_rows();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let (a, b) = (&rows[0], &rows[1]);
    assert_eq!((a.1, a.2), (MAPPED_BYTES + 3 * BUF, 4), "client A: its window and three surfaces");
    assert_eq!((b.1, b.2), (MAPPED_BYTES, 1), "client B holds only its window");
    // the diagnostics carry the same numbers
    server.drain_pending_buffers(&mut state);
    let json = crate::inspect_fluid::fluid_json(&state);
    let diag: Vec<(u64, u64)> = json["client_shm"].as_array().unwrap().iter().map(|r| (r["bytes"].as_u64().unwrap(), r["surfaces"].as_u64().unwrap())).collect();
    assert!(diag.contains(&((MAPPED_BYTES + 3 * BUF) as u64, 4)) && diag.contains(&(MAPPED_BYTES as u64, 1)), "{diag:?}");

    // the next surface would pass the cap: refused, naming it, and A's connection ends with the error
    cmd_a.send(Cmd::Buffers(1, SIDE)).unwrap();
    pump_stage(&mut server, &mut state, &stages_a, "refused");
    let refused = server.state.client_shm_refused.clone();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!((refused[0].cap, refused[0].wanted, refused[0].held), (1 << 20, BUF, MAPPED_BYTES + 3 * BUF));
    assert_eq!(refused[0].label, a.0);

    // B is unaffected: it allocates and commits frames as before
    cmd_b.send(Cmd::Buffers(2, SIDE)).unwrap();
    pump_stage(&mut server, &mut state, &stages_b, "buffers");
    cmd_b.send(Cmd::Remap).unwrap();
    pump_stage(&mut server, &mut state, &stages_b, "remapped");
    pump_until(&mut server, &mut state, |_| true);
    let b_row = server.state.client_shm_rows().into_iter().find(|r| r.0 == b.0).expect("B is still counted");
    assert_eq!((b_row.1, b_row.2), (MAPPED_BYTES + 2 * BUF, 3));
    assert_eq!(server.state.client_shm_refused.len(), 1, "B was never refused");
}
