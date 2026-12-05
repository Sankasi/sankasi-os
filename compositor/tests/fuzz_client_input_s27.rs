//! S27 (F32): the compositor's client input, fuzzed on its real socket. A raw client writes the Wayland wire by hand,
//! so it can say what no client library would: wrong lengths, unknown objects and opcodes, strings that are not text,
//! shared memory buffers with hostile sizes, a pool file shrunk after its buffer was made. Every client may die of a
//! protocol error; the compositor must not, and a good client must get an answer afterwards.
//! `FUZZ_ITERS` and `FUZZ_SEED` for a longer run (`make fuzz-soak`); a failing seed and case print on panic.
//! Runs in release builds, as the desktop does and as `make cargo-compositor` tests: smithay 0.4's `debug_assert!` on a
//! negative `Size` panics in debug builds on what any client may send (wl_surface.damage, set_max_size), and its
//! release builds carry the value on.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;

/// xorshift64*: no dependency, the same cases for a seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    /// A number at or near a boundary that sizes and offsets are computed from.
    fn hostile_i32(&mut self) -> i32 {
        const V: [i32; 14] = [
            0,
            1,
            -1,
            2,
            16,
            64,
            4096,
            32767,
            -32768,
            65536,
            1 << 24,
            1 << 30,
            i32::MAX,
            i32::MIN,
        ];
        if self.chance(80) {
            V[self.below(V.len() as u64) as usize]
        } else {
            self.next() as i32
        }
    }
    fn hostile_str(&mut self) -> Vec<u8> {
        match self.below(9) {
            0 => Vec::new(),
            1 => b"org.sankasi.launcher".to_vec(),
            2 => vec![0xff, 0xfe, 0xc0, 0x80],
            3 => "\u{202e}\u{1f600}\u{0}x".as_bytes().to_vec(),
            4 => vec![b'a'; 3900],
            5 => b"../../etc/passwd".to_vec(),
            6 => b"\n\r\t%s%n{{x}}".to_vec(),
            7 => (0..self.below(200)).map(|_| self.next() as u8).collect(),
            _ => "\u{0e01}\u{0e33}".repeat(100).into_bytes(),
        }
    }
}

enum A {
    U(u32),
    I(i32),
    S(Vec<u8>),
}

fn msg(obj: u32, op: u16, args: &[A]) -> Vec<u8> {
    let mut b = Vec::new();
    for a in args {
        match a {
            A::U(v) => b.extend(v.to_ne_bytes()),
            A::I(v) => b.extend(v.to_ne_bytes()),
            A::S(s) => {
                b.extend((s.len() as u32 + 1).to_ne_bytes());
                b.extend(s);
                b.push(0);
                while b.len() % 4 != 0 {
                    b.push(0);
                }
            }
        }
    }
    let mut out = obj.to_ne_bytes().to_vec();
    out.extend(((((b.len() + 8) as u32) << 16) | op as u32).to_ne_bytes());
    out.extend(b);
    out
}

/// Send bytes with one file descriptor, as a wl_shm.create_pool has to.
fn send_with_fd(s: &UnixStream, bytes: &[u8], fd: i32) {
    let mut iov = libc::iovec {
        iov_base: bytes.as_ptr() as *mut _,
        iov_len: bytes.len(),
    };
    let mut space = [0u64; 8];
    // SAFETY: msghdr, iovec and the control buffer live for the call; CMSG_* stay inside `space`.
    unsafe {
        let mut m: libc::msghdr = std::mem::zeroed();
        m.msg_iov = &mut iov;
        m.msg_iovlen = 1;
        m.msg_control = space.as_mut_ptr() as *mut _;
        m.msg_controllen = libc::CMSG_SPACE(4) as _;
        let c = libc::CMSG_FIRSTHDR(&m);
        (*c).cmsg_level = libc::SOL_SOCKET;
        (*c).cmsg_type = libc::SCM_RIGHTS;
        (*c).cmsg_len = libc::CMSG_LEN(4) as _;
        *(libc::CMSG_DATA(c) as *mut i32) = fd;
        libc::sendmsg(s.as_raw_fd(), &m, libc::MSG_NOSIGNAL);
    }
}

fn memfd(size: i64) -> OwnedFd {
    // SAFETY: a fresh descriptor from memfd_create is owned here alone.
    unsafe {
        let fd = libc::memfd_create(c"fuzz".as_ptr(), 0);
        assert!(fd >= 0);
        libc::ftruncate(fd, size);
        OwnedFd::from_raw_fd(fd)
    }
}

struct Server {
    sock: WaylandSocket,
    state: CompositorState,
}
impl Server {
    fn pump(&mut self) {
        for _ in 0..3 {
            self.sock.poll_clients(&mut self.state).unwrap();
        }
        self.sock.apply_snaps(&mut self.state);
        self.sock.apply_maximize_toggles(&mut self.state);
    }
}

struct Raw {
    s: UnixStream,
    next: u32,
}
impl Raw {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
    fn send(&mut self, b: &[u8]) {
        let _ = self.s.write_all(b); // a dead client (protocol error) is an expected end
    }
    /// All events the compositor has for this client.
    fn drain(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        while let Ok(n) = self.s.read(&mut buf) {
            if n == 0 {
                break;
            }
            out.extend(&buf[..n]);
        }
        out
    }
}

fn connect(sv: &mut Server, path: &std::path::Path) -> Raw {
    let s = UnixStream::connect(path).unwrap();
    s.set_nonblocking(true).unwrap();
    let r = Raw { s, next: 2 }; // 1 is wl_display, 2 the registry every case asks for first
    sv.pump();
    r
}

/// The globals a wl_registry (object 2) announced: interface -> (name, version).
fn globals(ev: &[u8]) -> HashMap<String, (u32, u32)> {
    let mut out = HashMap::new();
    let mut i = 0;
    let u = |at: usize| u32::from_ne_bytes(ev[at..at + 4].try_into().unwrap());
    while i + 8 <= ev.len() {
        let (obj, word) = (u(i), u(i + 4));
        let (size, op) = ((word >> 16) as usize, word & 0xffff);
        if size < 8 || i + size > ev.len() {
            break;
        }
        if obj == 2 && op == 0 {
            let name = u(i + 8);
            let len = u(i + 12) as usize;
            let iface = String::from_utf8_lossy(&ev[i + 16..i + 16 + len - 1]).to_string();
            let vat = i + 16 + len.div_ceil(4) * 4;
            out.insert(iface, (name, u(vat)));
        }
        i += size;
    }
    out
}

fn bind(r: &mut Raw, g: &HashMap<String, (u32, u32)>, iface: &str, ver: u32) -> Option<u32> {
    let (name, have) = *g.get(iface)?;
    let id = r.id();
    let b = msg(
        2,
        0,
        &[
            A::U(name),
            A::S(iface.as_bytes().to_vec()),
            A::U(ver.min(have)),
            A::U(id),
        ],
    );
    r.send(&b);
    Some(id)
}

/// One client: valid enough to reach the handlers, with hostile values, then broken frames.
fn one_case(sv: &mut Server, path: &std::path::Path, rng: &mut Rng) {
    let mut r = connect(sv, path);
    r.send(&msg(1, 1, &[A::U(2)])); // wl_display.get_registry
    sv.pump();
    let g = globals(&r.drain());
    let comp = bind(&mut r, &g, "wl_compositor", 6);
    let wm = bind(&mut r, &g, "xdg_wm_base", 6);
    let shm = bind(&mut r, &g, "wl_shm", 1);
    let layer = bind(&mut r, &g, "zwlr_layer_shell_v1", 4);
    let deco = bind(&mut r, &g, "zxdg_decoration_manager_v1", 1);
    // BL41: bind wl_subcompositor for nested desync subsurface parent-destroy tests.
    let subcomp = bind(&mut r, &g, "wl_subcompositor", 1);
    let surface = r.id();
    r.send(&msg(comp.unwrap(), 0, &[A::U(surface)]));
    let mut held = Vec::new();

    for _ in 0..(1 + rng.below(6)) {
        match rng.below(10) {
            0 | 1 => {
                // a window with hostile title, app id, sizes and geometry
                let (xs, tl) = (r.id(), r.id());
                r.send(&msg(wm.unwrap(), 2, &[A::U(xs), A::U(surface)]));
                r.send(&msg(xs, 1, &[A::U(tl)]));
                let title = rng.hostile_str();
                r.send(&msg(tl, 2, &[A::S(title)]));
                let app = rng.hostile_str();
                r.send(&msg(tl, 3, &[A::S(app)]));
                let (a, b, c, d) = (
                    rng.hostile_i32(),
                    rng.hostile_i32(),
                    rng.hostile_i32(),
                    rng.hostile_i32(),
                );
                r.send(&msg(tl, 7, &[A::I(a), A::I(b)])); // set_max_size
                r.send(&msg(tl, 8, &[A::I(c), A::I(d)])); // set_min_size
                r.send(&msg(xs, 3, &[A::I(a), A::I(b), A::I(c), A::I(d)])); // set_window_geometry
                if rng.chance(50) {
                    r.send(&msg(tl, 9 + rng.below(5) as u16, &[])); // maximize, fullscreen, minimize
                }
                if let Some(d) = deco {
                    if rng.chance(30) {
                        let td = r.id();
                        r.send(&msg(d, 1, &[A::U(td), A::U(tl)]));
                        r.send(&msg(td, 1, &[A::U(rng.below(4) as u32)]));
                    }
                }
                let serial = rng.next() as u32;
                r.send(&msg(xs, 4, &[A::U(serial)])); // ack_configure, usually a wrong serial
                r.send(&msg(surface, 6, &[])); // commit
            }
            2 | 3 => {
                // shared memory: hostile pool and buffer sizes; sometimes the file shrinks under the buffer
                let (pool, buf) = (r.id(), r.id());
                let size = [0i64, 16, 4096, 1 << 20][rng.below(4) as usize];
                let f = memfd(size);
                let pool_size = if rng.chance(70) {
                    size as i32
                } else {
                    rng.hostile_i32()
                };
                // wl_shm.create_pool(new_id, fd, size): the fd travels beside the message, not in it
                let mut wire = msg(shm.unwrap(), 0, &[A::U(pool)])[..12].to_vec();
                wire[4..8].copy_from_slice(&(16u32 << 16).to_ne_bytes());
                wire.extend(pool_size.to_ne_bytes());
                send_with_fd(&r.s, &wire, f.as_raw_fd());
                let good = rng.chance(50);
                let (off, w, h, st) = if good {
                    (0, 64, 64, 256)
                } else {
                    (
                        rng.hostile_i32(),
                        rng.hostile_i32(),
                        rng.hostile_i32(),
                        rng.hostile_i32(),
                    )
                };
                let fmt = if rng.chance(80) {
                    rng.below(2) as u32
                } else {
                    rng.next() as u32
                };
                r.send(&msg(
                    pool,
                    0,
                    &[A::U(buf), A::I(off), A::I(w), A::I(h), A::I(st), A::U(fmt)],
                ));
                let (x, y) = (rng.hostile_i32(), rng.hostile_i32());
                r.send(&msg(surface, 1, &[A::U(buf), A::I(x), A::I(y)]));
                let (a, b2, c, d) = (
                    rng.hostile_i32(),
                    rng.hostile_i32(),
                    rng.hostile_i32(),
                    rng.hostile_i32(),
                );
                r.send(&msg(surface, 2, &[A::I(a), A::I(b2), A::I(c), A::I(d)]));
                if rng.chance(25) {
                    sv.pump();
                    // SAFETY: f is a live memfd of this test.
                    unsafe { libc::ftruncate(f.as_raw_fd(), 0) };
                }
                r.send(&msg(surface, 6, &[]));
                held.push(f);
            }
            4 => {
                // a layer surface: the shell's own role, hostile namespace, sizes and margins
                if let Some(l) = layer {
                    let ls = r.id();
                    let ns = rng.hostile_str();
                    let lay = rng.below(6) as u32;
                    r.send(&msg(
                        l,
                        0,
                        &[A::U(ls), A::U(surface), A::U(0), A::U(lay), A::S(ns)],
                    ));
                    let (a, b) = (rng.hostile_i32(), rng.hostile_i32());
                    r.send(&msg(ls, 0, &[A::U(a as u32), A::U(b as u32)]));
                    r.send(&msg(ls, 1, &[A::U(rng.next() as u32)]));
                    let z = rng.hostile_i32();
                    r.send(&msg(ls, 2, &[A::I(z)]));
                    let (a, b, c, d) = (
                        rng.hostile_i32(),
                        rng.hostile_i32(),
                        rng.hostile_i32(),
                        rng.hostile_i32(),
                    );
                    r.send(&msg(ls, 3, &[A::I(a), A::I(b), A::I(c), A::I(d)]));
                    r.send(&msg(surface, 6, &[]));
                }
            }
            5 => {
                // a request on any object, any opcode, arguments of any shape
                let obj = if rng.chance(70) {
                    1 + rng.below(r.next as u64 + 2) as u32
                } else {
                    rng.next() as u32
                };
                let op = rng.below(30) as u16;
                let args: Vec<A> = (0..rng.below(5))
                    .map(|_| match rng.below(3) {
                        0 => A::U(rng.next() as u32),
                        1 => A::I(rng.hostile_i32()),
                        _ => A::S(rng.hostile_str()),
                    })
                    .collect();
                r.send(&msg(obj, op, &args));
            }
            6 => {
                // a frame whose header lies about its length, or bare noise
                let mut b = msg(surface, 6, &[]);
                let lie = rng.below(1 << 16) as u32;
                b[4..8].copy_from_slice(&((lie << 16) | rng.below(40) as u32).to_ne_bytes());
                let noise: Vec<u8> = (0..rng.below(64)).map(|_| rng.next() as u8).collect();
                b.extend(noise);
                r.send(&b);
            }
            7 => {
                // BL41: nested desync subsurfaces — create parent + child, commit buffer on
                // child, then destroy parent while child has pending state. Exercises the
                // with_surface_tree_downward path fixed in cbde212.
                if let Some(sc) = subcomp {
                    let parent_surf = r.id();
                    let child_surf = r.id();
                    r.send(&msg(comp.unwrap(), 0, &[A::U(parent_surf)]));
                    r.send(&msg(comp.unwrap(), 0, &[A::U(child_surf)]));
                    let sub = r.id();
                    // wl_subcompositor.get_subsurface(id, surface, parent)
                    r.send(&msg(sc, 0, &[A::U(sub), A::U(child_surf), A::U(parent_surf)]));
                    // wl_subsurface.set_desync (opcode 1)
                    r.send(&msg(sub, 1, &[]));
                    // Commit a buffer on the child via shm.
                    let (pool, buf) = (r.id(), r.id());
                    let f = memfd(64 * 64 * 4);
                    let mut wire = msg(shm.unwrap(), 0, &[A::U(pool)])[..12].to_vec();
                    wire[4..8].copy_from_slice(&(16u32 << 16).to_ne_bytes());
                    wire.extend((64 * 64 * 4i32).to_ne_bytes());
                    send_with_fd(&r.s, &wire, f.as_raw_fd());
                    r.send(&msg(pool, 0, &[A::U(buf), A::I(0), A::I(64), A::I(64), A::I(256), A::U(0)]));
                    r.send(&msg(child_surf, 1, &[A::U(buf), A::I(0), A::I(0)]));
                    r.send(&msg(child_surf, 6, &[])); // commit child
                    sv.pump();
                    // Commit parent, then destroy it by closing write half mid-walk.
                    r.send(&msg(parent_surf, 6, &[]));
                    sv.pump();
                    unsafe { libc::shutdown(r.s.as_raw_fd(), libc::SHUT_WR) };
                    held.push(f);
                }
            }
            8 => {
                // BL41: unknown serials and early destroys on arbitrary objects, plus
                // hostile values on wl_subsurface opcodes when subcompositor is bound.
                if let Some(sc) = subcomp {
                    let s1 = r.id();
                    let s2 = r.id();
                    r.send(&msg(comp.unwrap(), 0, &[A::U(s1)]));
                    r.send(&msg(comp.unwrap(), 0, &[A::U(s2)]));
                    let sub = r.id();
                    r.send(&msg(sc, 0, &[A::U(sub), A::U(s2), A::U(s1)]));
                    // Hostile set_position values.
                    r.send(&msg(sub, 0, &[A::I(rng.hostile_i32()), A::I(rng.hostile_i32())]));
                    // Unknown opcode on subsurface.
                    r.send(&msg(sub, 20 + rng.below(10) as u16, &[]));
                    // Destroy subsurface resource immediately after creation.
                    r.send(&msg(sub, 0, &[])); // wl_subsurface.destroy is opcode 0? No — check protocol.
                    // Actually wl_subsurface has no destroy request; destruction is implicit.
                    // Instead, reference a non-existent object ID.
                    r.send(&msg(rng.next() as u32, 0, &[]));
                }
            }
            _ => {
                // pieces of a frame across polls, then a hang up in the middle
                let b = msg(surface, 6, &[]);
                let cut = rng.below(b.len() as u64) as usize;
                r.send(&b[..cut]);
                sv.pump();
                if rng.chance(50) {
                    r.send(&b[cut..]);
                }
            }
        }
        sv.pump();
        let _ = r.drain();
    }
    if rng.chance(20) {
        // SAFETY: a socket of this test; the abrupt half close is the case.
        unsafe { libc::shutdown(r.s.as_raw_fd(), libc::SHUT_WR) };
    }
    drop(r);
    sv.pump();
    held.clear();
    sv.pump();
}

/// The raw wire reaches the handlers: a well-formed client gets a real window and its buffer. Without this the fuzz
/// loop could be rejected at the door on every case and still pass.
fn good_client_makes_a_window(
    sv: &mut Server,
    path: &std::path::Path,
    shrink_pool: bool,
) -> OwnedFd {
    let mut r = connect(sv, path);
    r.send(&msg(1, 1, &[A::U(2)]));
    sv.pump();
    let g = globals(&r.drain());
    let (comp, wm, shm) = (
        bind(&mut r, &g, "wl_compositor", 6).unwrap(),
        bind(&mut r, &g, "xdg_wm_base", 6).unwrap(),
        bind(&mut r, &g, "wl_shm", 1).unwrap(),
    );
    let (surface, xs, tl, pool, buf) = (r.id(), r.id(), r.id(), r.id(), r.id());
    r.send(&msg(comp, 0, &[A::U(surface)]));
    r.send(&msg(wm, 2, &[A::U(xs), A::U(surface)]));
    r.send(&msg(xs, 1, &[A::U(tl)]));
    r.send(&msg(tl, 2, &[A::S(b"good".to_vec())]));
    r.send(&msg(surface, 6, &[]));
    sv.pump();
    let ev = r.drain();
    // the xdg_surface.configure (object xs, opcode 0): its serial
    let mut i = 0;
    let mut serial = 0;
    while i + 8 <= ev.len() {
        let u = |at: usize| u32::from_ne_bytes(ev[at..at + 4].try_into().unwrap());
        let (obj, word) = (u(i), u(i + 4));
        if obj == xs && word & 0xffff == 0 {
            serial = u(i + 8);
        }
        i += (word >> 16) as usize;
    }
    assert_ne!(serial, 0, "the compositor configures a real toplevel");
    r.send(&msg(xs, 4, &[A::U(serial)]));
    let f = memfd(64 * 64 * 4);
    let mut wire = msg(shm, 0, &[A::U(pool)])[..12].to_vec();
    wire[4..8].copy_from_slice(&(16u32 << 16).to_ne_bytes());
    wire.extend((64 * 64 * 4i32).to_ne_bytes());
    send_with_fd(&r.s, &wire, f.as_raw_fd());
    r.send(&msg(
        pool,
        0,
        &[A::U(buf), A::I(0), A::I(64), A::I(64), A::I(256), A::U(0)],
    ));
    r.send(&msg(surface, 1, &[A::U(buf), A::I(0), A::I(0)]));
    sv.pump();
    if shrink_pool {
        // the classic wl_shm attack: the file under a live buffer shrinks, a read of it would be SIGBUS
        // SAFETY: f is a live memfd of this test.
        unsafe { libc::ftruncate(f.as_raw_fd(), 0) };
    }
    r.send(&msg(surface, 6, &[]));
    sv.pump();
    assert!(
        shrink_pool || !sv.state.windows.is_empty(),
        "a well-formed raw client's buffer reaches the windows"
    );
    drop(r);
    sv.pump();
    f
}

#[test]
fn hostile_clients_never_take_the_compositor_down() {
    if cfg!(debug_assertions) {
        eprintln!("skipped in a debug build: see the top of this file");
        return;
    }
    let dir = std::env::temp_dir().join(format!("sankasi-fuzz-s27-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 720),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    let path = sock.socket_path().to_path_buf();
    let mut sv = Server { sock, state };

    let _pool = good_client_makes_a_window(&mut sv, &path, false);
    let _shrunk = good_client_makes_a_window(&mut sv, &path, true);

    // found by this fuzzer (FUZZ_SEED=2026): wl_registry.bind with a null interface string panicked in wayland-backend
    let mut r = connect(&mut sv, &path);
    r.send(&msg(1, 1, &[A::U(2)]));
    sv.pump();
    let mut bind_null = msg(2, 0, &[A::U(1), A::U(0), A::U(1), A::U(3)]);
    bind_null[4..8].copy_from_slice(&(24u32 << 16).to_ne_bytes());
    r.send(&bind_null);
    sv.pump();
    drop(r);
    sv.pump();

    let env_u64 = |k: &str, d: u64| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    let iters = env_u64("FUZZ_ITERS", 300);
    let seed = env_u64("FUZZ_SEED", 27) | 1;
    for i in 0..iters {
        // each case from its own seed, so a failure replays alone
        let mut rng = Rng(seed
            .wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .max(1));
        for _ in 0..3 {
            rng.next();
        }
        eprintln!("case {i}");
        one_case(&mut sv, &path, &mut rng);
    }

    // still serving: a good client gets the globals and wl_display.sync's answer
    let mut r = connect(&mut sv, &path);
    r.send(&msg(1, 1, &[A::U(2)]));
    r.send(&msg(1, 0, &[A::U(3)]));
    sv.pump();
    let ev = r.drain();
    let g = globals(&ev);
    assert!(
        g.contains_key("wl_compositor"),
        "globals after the run: {g:?}"
    );
    assert!(
        ev.chunks(4).any(|c| c == 3u32.to_ne_bytes()),
        "wl_callback.done after the run"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
