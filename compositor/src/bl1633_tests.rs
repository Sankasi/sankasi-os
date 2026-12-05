//! BL1633 (fluid.md Appendix D): FramePresented, FrameMissed, SurfaceCreated and SurfaceLost reach a client connected to the
//! inspect socket's telemetry stream as newline-delimited JSON, from the real frame recorder and the real surface pool.
use crate::inspect_socket::InspectSocket;
use crate::state::{CompositorState, OutputConfig};
use crate::telemetry::{drain_surface_events, Event, Telemetry, RING_EVENTS};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

fn state() -> CompositorState {
    CompositorState::new(OutputConfig { name: "HEADLESS-1".into(), physical_size: (640, 360), scale: 1.0, refresh_hz: 60, ..Default::default() })
}

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

fn sorted(fields: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = fields.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

#[test]
fn bl1633_a_subscriber_reads_frames_a_forced_miss_and_surface_events_as_ndjson() {
    let dir = std::env::temp_dir().join(format!("sk-bl1633-{}", std::process::id()));
    let mut sock = InspectSocket::bind_in(&dir).expect("the inspect socket binds");
    let mut st = state();
    st.telemetry.set_gated(true);
    // nobody is connected: nothing is recorded
    let t0 = Instant::now();
    st.telemetry.frame("HEADLESS-1", Duration::from_micros(16_667), t0, Duration::from_millis(2), t0 + Duration::from_millis(15));
    assert_eq!(st.telemetry.total(), 0, "no subscriber, no events");

    let stream = UnixStream::connect(dir.join("telemetry.sock")).expect("the telemetry stream accepts");
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    sock.pump_telemetry(&mut st.telemetry);
    assert!(st.telemetry.enabled(), "a subscriber turns the ring on");

    // surfaces created and lost through the real pool
    let h = st.surface_handles.create(300, 200, 0);
    let notice = st.surface_handles.lose(h.id).expect("the surface was live");
    drain_surface_events(&mut st);
    // 100 frames at 60 Hz, the 50th composed far over budget
    let start = Instant::now();
    for n in 0..100u32 {
        let began = start + Duration::from_micros(16_667 * n as u64);
        let took = if n == 49 { Duration::from_millis(40) } else { Duration::from_millis(3) };
        st.telemetry.frame("HEADLESS-1", Duration::from_micros(16_667), began, took, began + Duration::from_micros(16_000) + if n == 49 { Duration::from_millis(40) } else { Duration::ZERO });
    }
    sock.pump_telemetry(&mut st.telemetry);

    let mut lines = BufReader::new(stream);
    let mut events: Vec<Value> = Vec::new();
    for _ in 0..(2 + 100 + 1) {
        let mut line = String::new();
        lines.read_line(&mut line).expect("an event line arrives");
        assert!(line.ends_with('\n'), "one JSON object per line");
        events.push(serde_json::from_str(line.trim_end()).expect("each line is JSON"));
    }
    let names: Vec<&str> = events.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(&names[..2], ["SurfaceCreated", "SurfaceLost"], "surface events first, in the order they happened");
    assert_eq!(names.iter().filter(|n| **n == "FramePresented").count(), 100);
    assert_eq!(names.iter().filter(|n| **n == "FrameMissed").count(), 1);
    // the miss comes before the presentation it belongs to, and it is the 50th frame's
    let miss = names.iter().position(|n| *n == "FrameMissed").unwrap();
    assert_eq!(names[miss + 1], "FramePresented");
    assert_eq!(events[miss]["seq"], events[miss + 1]["seq"]);
    assert_eq!(events[miss + 1]["seq"], 50);

    assert_eq!(keys(&events[0]), sorted(&["type", "handle", "generation", "width", "height"]));
    assert_eq!((events[0]["handle"].as_u64(), events[0]["generation"].as_u64(), events[0]["width"].as_u64(), events[0]["height"].as_u64()), (Some(h.id), Some(0), Some(300), Some(200)));
    assert_eq!(keys(&events[1]), sorted(&["type", "handle", "generation", "width", "height"]));
    assert_eq!(events[1]["generation"], 0, "the lost generation");
    assert_eq!(notice.generation, 1);
    let presented = events.iter().find(|e| e["type"] == "FramePresented").unwrap();
    assert_eq!(keys(presented), sorted(&["type", "seq", "display", "start_ms", "target_ms", "actual_ms", "latency_ms", "client_ms", "server_ms", "present_ms"]));
    assert_eq!(presented["display"], "HEADLESS-1");
    assert_eq!(keys(&events[miss]), sorted(&["type", "seq", "display", "client", "deadline_ms", "actual_ms", "stage", "cause"]));
    assert_eq!(events[miss]["stage"], "server_composition");
    // seq is strictly increasing across the presented frames
    let seqs: Vec<u64> = events.iter().filter(|e| e["type"] == "FramePresented").map(|e| e["seq"].as_u64().unwrap()).collect();
    assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1), "frames are numbered in order");

    // a subscriber that leaves turns the ring off again
    drop(lines);
    for _ in 0..3 {
        st.telemetry.frame("HEADLESS-1", Duration::from_micros(16_667), start, Duration::from_millis(3), start + Duration::from_millis(15));
        sock.pump_telemetry(&mut st.telemetry);
    }
    sock.pump_telemetry(&mut st.telemetry);
    assert!(!st.telemetry.enabled(), "no subscriber left: recording stops");
    drop(sock);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl1633_the_ring_holds_4096_events_and_drops_the_oldest() {
    assert_eq!(RING_EVENTS, 4096);
    let mut t = Telemetry::default();
    for i in 0..(RING_EVENTS + 100) {
        t.motion_sample("p", Instant::now(), i as f64, 0.0);
    }
    assert_eq!(t.events().count(), 4096);
    match t.events().next().unwrap() {
        Event::MotionSample { value, .. } => assert_eq!(*value, 100.0, "the oldest 100 were dropped"),
        e => panic!("{e:?}"),
    }
    let (late, total) = t.since(0);
    assert_eq!(late.count(), 4096, "a subscriber that fell behind resumes at the oldest kept");
    assert_eq!(total, (RING_EVENTS + 100) as u64);
}

#[test]
fn bl1633_a_gated_ring_with_no_subscriber_builds_and_stores_nothing() {
    let mut t = Telemetry::default();
    t.set_gated(true);
    let at = Instant::now();
    t.frame("D", Duration::from_micros(16_667), at, Duration::from_millis(50), at + Duration::from_millis(60));
    t.motion_sample("p", at, 0.0, 0.0);
    t.retargeted("p", 1.0, 1.0, at);
    t.material_degraded("1", "class 4", "opaque", "thermal_pressure");
    assert_eq!((t.events().count(), t.total()), (0, 0));
    t.set_subscribers(1);
    t.motion_sample("p", at, 0.0, 0.0);
    assert_eq!(t.total(), 1);
}
