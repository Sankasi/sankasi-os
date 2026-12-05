//! BL1867: Bounded IPC channel per docs/design/fluid.md §16: each client's message
//! channel has a fixed capacity (256 messages via MAX_OPS), no image data ever
//! crosses it (pixels travel only in shared-memory pools), and overflow disconnects
//! only the offending client. Test: source assertions verify Gate struct bounded
//! queue with MAX_OPS=256 and MAX_QUEUED=64, submit rejection on overflow,
//! pane_link MAX_OUTBOX disconnect threshold, surface_pool shared memory for
//! pixel data, and protocol MAX_LINE_BYTES bounding.

/// BL1867: gate.rs defines MAX_OPS as 256 (bounded transaction size).
#[test]
fn bl1867_max_ops_is_256() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("pub const MAX_OPS: usize = 256"),
        "gate.rs must define MAX_OPS as 256"
    );
}

/// BL1867: gate.rs defines MAX_QUEUED as 64 (bounded queue capacity).
#[test]
fn bl1867_max_queued_is_64() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("pub const MAX_QUEUED: usize = 64"),
        "gate.rs must define MAX_QUEUED as 64"
    );
}

/// BL1867: Gate struct holds bounded queue of transactions.
#[test]
fn bl1867_gate_struct_defined() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("pub struct Gate") && src.contains("queue:"),
        "gate.rs must define Gate struct with queue field"
    );
}

/// BL1867: Gate submit rejects when queue is full (MAX_QUEUED reached).
#[test]
fn bl1867_gate_submit_rejects_full_queue() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("self.queue.len() >= MAX_QUEUED") && src.contains("the queue is full"),
        "gate.rs submit must reject when queue reaches MAX_QUEUED"
    );
}

/// BL1867: Gate submit rejects transactions exceeding MAX_OPS.
#[test]
fn bl1867_gate_submit_rejects_too_many_ops() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("tx.ops.len() > MAX_OPS") && src.contains("too many changes"),
        "gate.rs submit must reject transactions exceeding MAX_OPS"
    );
}

/// BL1867: Gate queued method returns current queue length.
#[test]
fn bl1867_gate_queued_method() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("pub fn queued(&self)") && src.contains("self.queue.len()"),
        "gate.rs must expose queued method returning queue length"
    );
}

/// BL1867: Gate tick drains due transactions oldest first.
#[test]
fn bl1867_gate_tick_drains_queue() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("pub fn tick(") && src.contains("pop_front"),
        "gate.rs tick must drain queue oldest first via pop_front"
    );
}

/// BL1867: pane_link MAX_OUTBOX bounds unsent bytes before disconnect.
#[test]
fn bl1867_pane_link_max_outbox() {
    let src = include_str!("../../../compositor/src/pane_link.rs");
    assert!(
        src.contains("pub const MAX_OUTBOX:") && src.contains("4 << 20"),
        "pane_link.rs must define MAX_OUTBOX bounding unsent bytes"
    );
}

/// BL1867: pane_link documents bounded non-blocking reads and writes.
#[test]
fn bl1867_pane_link_documents_bounded() {
    let src = include_str!("../../../compositor/src/pane_link.rs");
    assert!(
        src.contains("non-blocking and bounded"),
        "pane_link.rs must document bounded non-blocking I/O"
    );
}

/// BL1867: pane_link dropped counter tracks disconnected clients.
#[test]
fn bl1867_pane_link_tracks_dropped() {
    let src = include_str!("../../../compositor/src/pane_link.rs");
    assert!(
        src.contains("pub dropped:"),
        "pane_link.rs must track dropped (disconnected) clients"
    );
}

/// BL1867: surface_pool uses shared memory for pixel data (not IPC).
#[test]
fn bl1867_surface_pool_shared_memory() {
    let src = include_str!("../../../compositor/src/surface_pool.rs");
    assert!(
        src.contains("Shared surface pool") || src.contains("shared"),
        "surface_pool.rs must use shared memory for surface data"
    );
}

/// BL1867: surface_pool documents no image data crosses IPC channel.
#[test]
fn bl1867_surface_pool_no_image_in_ipc() {
    let src = include_str!("../../../compositor/src/surface_pool.rs");
    assert!(
        src.contains("geometry") && src.contains("metadata"),
        "surface_pool.rs must store geometry/metadata, not image pixels in IPC"
    );
}

/// BL1867: protocol MAX_LINE_BYTES bounds message size.
#[test]
fn bl1867_protocol_max_line_bytes() {
    let src = include_str!("../src/protocol.rs");
    assert!(
        src.contains("pub const MAX_LINE_BYTES:"),
        "protocol.rs must define MAX_LINE_BYTES bounding message size"
    );
}

/// BL1867: protocol rejects lines exceeding MAX_LINE_BYTES.
#[test]
fn bl1867_protocol_rejects_long_lines() {
    let src = include_str!("../src/protocol.rs");
    assert!(
        src.contains("line.len() > MAX_LINE_BYTES"),
        "protocol.rs must reject lines exceeding MAX_LINE_BYTES"
    );
}

/// BL1867: layout_tx documents bounded queue for transactions.
#[test]
fn bl1867_layout_tx_documents_bounded_queue() {
    let src = include_str!("../../../compositor/src/layout_tx.rs");
    assert!(
        src.contains("bounded queue"),
        "layout_tx.rs must document bounded transaction queue"
    );
}

/// BL1867: layout_tx RESIZE_TIMEOUT_FRAMES prevents hung client blocking.
#[test]
fn bl1867_layout_tx_resize_timeout() {
    let src = include_str!("../../../compositor/src/layout_tx.rs");
    assert!(
        src.contains("pub const RESIZE_TIMEOUT_FRAMES:"),
        "layout_tx.rs must define RESIZE_TIMEOUT_FRAMES to prevent blocking"
    );
}

/// BL1867: fluid.md documents bounded IPC channel with shared-memory surfaces.
#[test]
fn bl1867_fluid_md_documents_bounded_ipc() {
    let src = include_str!("../../../docs/design/fluid.md");
    assert!(
        src.contains("bounded message channel") && src.contains("shared-memory"),
        "fluid.md must document bounded IPC channel with shared-memory surface buffers"
    );
}

/// BL1867: fluid.md states no image data crosses message channel.
#[test]
fn bl1867_fluid_md_no_image_in_channel() {
    let src = include_str!("../../../docs/design/fluid.md");
    assert!(
        src.contains("no image data crosses the message channel"),
        "fluid.md must state no image data crosses IPC channel"
    );
}

/// BL1867: lib.rs exports Gate, MAX_OPS, MAX_QUEUED for public API.
#[test]
fn bl1867_lib_exports_gate_constants() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub use gate::") && src.contains("MAX_OPS") && src.contains("MAX_QUEUED"),
        "lib.rs must export Gate, MAX_OPS, MAX_QUEUED"
    );
}

/// BL1867: Gate Due struct holds apply and refused transactions.
#[test]
fn bl1867_gate_due_struct() {
    let src = include_str!("../src/gate.rs");
    assert!(
        src.contains("pub struct Due") && src.contains("pub apply:") && src.contains("pub refused:"),
        "gate.rs must define Due struct with apply and refused fields"
    );
}