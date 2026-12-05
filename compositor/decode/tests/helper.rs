//! CG6: the helper binary itself, through the client the compositor uses: sandboxed, answering, refusing, stopped
//! when slow, rested when it keeps dying, and never holding a descriptor of the process that started it.
use sankasi_decode::client::{DecodeError, Decoder};
use sankasi_decode::{decoders, Op};
use std::path::PathBuf;
use std::time::Duration;

fn helper() -> Decoder {
    Decoder::new(PathBuf::from(env!("CARGO_BIN_EXE_sankasi-decode")))
}

const T: Duration = Duration::from_secs(30);
const RED: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;

#[test]
fn inside_its_sandbox_it_can_open_no_file_make_no_socket_and_start_no_process() {
    let d = helper();
    let r = d.request(Op::Selftest, 0, 0, &[], T).unwrap();
    let s = String::from_utf8(r.data).unwrap();
    for want in [
        "open=denied",
        "socket=denied",
        "fork=denied",
        "seccomp=true",
        "no_new_privs=true",
        "fds_closed=true",
        "rlimits=true",
    ] {
        assert!(s.contains(want), "{want}: {s}");
    }
    // this kernel has landlock (the owner PC runs 6.12): no path opens even without seccomp
    assert!(!s.contains("landlock=0"), "{s}");
    // only its pipes: nothing of the process that started it
    let pid = d.pid().unwrap();
    let mut fds: Vec<String> = std::fs::read_dir(format!("/proc/{pid}/fd"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    fds.sort();
    assert_eq!(fds, ["0", "1", "2"]);
}

/// WP: fit, centre and tile of a JPEG wallpaper are the helper's (the compositor links no JPEG decoder).
#[test]
fn it_fits_centres_and_tiles_a_jpeg_wallpaper() {
    let d = helper();
    let jpg = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/wallpapers/fjord.jpg")).unwrap();
    // an output taller than the picture's aspect: fit leaves black bars above and below, the middle is the picture
    let r = d.request(Op::ImageFit, 400, 400, &jpg, T).unwrap();
    assert_eq!((r.w, r.h), (400, 400));
    assert_eq!(&r.data[..4], &[0u8, 0, 0, 255], "top row is a black bar");
    let mid = (200 * 400 + 200) * 4;
    assert!(r.data[mid..mid + 3].iter().any(|&v| v > 0), "the middle shows the picture");
    // centre of an image far larger than the canvas: no black anywhere, alpha opaque
    let r = d.request(Op::ImageCenter, 64, 64, &jpg, T).unwrap();
    assert_eq!(r.data.len(), 64 * 64 * 4);
    assert!(r.data.chunks_exact(4).all(|p| p[3] == 255));
    let r = d.request(Op::ImageTile, 64, 64, &jpg, T).unwrap();
    assert_eq!((r.w, r.h), (64, 64));
    assert!(d.request(Op::ImageFit, 64, 64, b"not an image", T).is_err());
    assert_eq!(decoders::image_fit(&jpg, 400, 400, sankasi_decode::FitMode::Fit).unwrap(), decoders::image_fit(&jpg, 400, 400, sankasi_decode::FitMode::Fit).unwrap());
}

#[test]
fn it_decodes_the_shipped_4k_wallpaper_and_an_icon_as_the_compositor_did() {
    let d = helper();
    let jpg = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../assets/wallpapers/fjord.jpg"
    ))
    .unwrap();
    let r = d.request(Op::ImageCover, 1920, 1080, &jpg, T).unwrap();
    assert_eq!((r.w, r.h), (1920, 1080));
    assert_eq!(
        r.data,
        decoders::image_cover(&jpg, 1920, 1080).unwrap(),
        "the same pixels as in process"
    );
    let r = d.request(Op::Svg, 32, 0, RED, T).unwrap();
    assert_eq!((r.w, r.h, &r.data[..4]), (32, 32, &[255u8, 0, 0, 255][..]));
    assert_eq!(d.starts(), 1, "one helper for every request");
}

#[test]
fn garbage_is_refused_and_the_helper_lives_on() {
    let d = helper();
    assert_eq!(
        d.request(Op::ImageCover, 64, 64, b"not a jpeg", T),
        Err(DecodeError::Refused(1))
    );
    assert_eq!(
        d.request(Op::Svg, 64, 0, b"<svg", T),
        Err(DecodeError::Refused(1))
    );
    assert!(d.request(Op::Svg, 64, 0, RED, T).is_ok());
    assert_eq!(d.starts(), 1);
}

#[test]
fn a_slow_request_stops_the_helper_and_the_next_one_starts_a_new_one() {
    let d = helper();
    let slow = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><filter id="b"><feGaussianBlur stdDeviation="3"/></filter><rect width="10" height="10" fill="#00f" filter="url(#b)"/></svg>"##;
    assert_eq!(
        d.request(Op::Svg, 4096, 0, slow, Duration::from_millis(1)),
        Err(DecodeError::Timeout)
    );
    assert!(d.pid().is_none(), "stopped");
    assert!(d.request(Op::Svg, 16, 0, RED, T).is_ok());
    assert_eq!(d.starts(), 2);
}

#[test]
fn a_helper_that_keeps_dying_is_rested_not_restarted_in_a_loop() {
    let d = helper();
    for _ in 0..3 {
        assert!(d.request(Op::Svg, 16, 0, RED, T).is_ok());
        // SAFETY: kill our own child
        unsafe { libc::kill(d.pid().unwrap() as i32, libc::SIGKILL) };
        std::thread::sleep(Duration::from_millis(50));
        assert!(matches!(
            d.request(Op::Svg, 16, 0, RED, T),
            Err(DecodeError::Failed(_))
        ));
    }
    let starts = d.starts();
    assert_eq!(d.request(Op::Svg, 16, 0, RED, T), Err(DecodeError::Resting));
    assert_eq!(d.starts(), starts, "not started again while resting");
}

#[test]
fn a_missing_helper_fails_at_once_and_is_not_tried_at_every_icon() {
    let d = Decoder::new(PathBuf::from("/nonexistent/sankasi-decode"));
    assert!(matches!(
        d.request(Op::Svg, 16, 0, RED, T),
        Err(DecodeError::Unavailable(_))
    ));
    assert_eq!(d.request(Op::Svg, 16, 0, RED, T), Err(DecodeError::Resting));
}

#[test]
fn json_comes_back_as_the_same_value_and_hostile_json_is_refused_with_the_helper_alive() {
    let d = helper();
    let text = br#"{"schema": 1, "colors": {"surface": "rgb(30,30,36)"}, "n": [1, -2, 3.5, true, null], "s": "\u00e9"}"#;
    let r = d.request(Op::Json, 0, 0, text, T).unwrap();
    let v = sankasi_decode::json::decode(&r.data).unwrap();
    assert_eq!(
        v,
        serde_json::from_slice::<serde_json::Value>(text).unwrap()
    );
    let pid = d.pid();
    // not JSON; 10,000 levels deep (serde_json stops at 128, no stack overflow); a lone surrogate
    let deep = "[".repeat(10_000) + &"]".repeat(10_000);
    for bad in [&b"{not json"[..], deep.as_bytes(), br#""\ud800""#] {
        assert!(matches!(
            d.request(Op::Json, 0, 0, bad, T),
            Err(DecodeError::Refused(_))
        ));
    }
    assert_eq!(d.pid(), pid, "the same helper answered, nothing crashed");
    // a large document: 200,000 numbers
    let big = format!(
        "[{}]",
        (0..200_000)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let t = std::time::Instant::now();
    let r = d.request(Op::Json, 0, 0, big.as_bytes(), T).unwrap();
    let v = sankasi_decode::json::decode(&r.data).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 200_000);
    eprintln!("200,000-number JSON through the helper: {:?}", t.elapsed());
}
