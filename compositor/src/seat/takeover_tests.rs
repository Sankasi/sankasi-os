//! BL3192: the take-over's rules: HTML is sanitised, 1 MB is the cap, sensitive selections are skipped, the copy is served only after the
//! source client has gone, and a lock clears it.
use super::*;
use std::io::Write;
use std::os::unix::net::UnixStream;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// a Takeover that has read `html` and/or `plain` from a source offering `mimes`
fn held(mimes: &[&str], html: Option<&[u8]>, plain: Option<&[u8]>) -> Takeover {
    let mut t = Takeover::new();
    let want = t.new_source(&s(mimes), false, false);
    let g = t.generation();
    for m in want {
        let data = if m == MIME_TEXT_HTML { html } else { plain };
        if let Some(d) = data {
            assert!(t.deliver(g, m, d.to_vec(), false).kept, "{m} kept");
        }
    }
    t
}

#[test]
fn only_text_is_planned_never_images_files_or_uris() {
    assert_eq!(plan(&s(&["text/plain;charset=utf-8", "text/plain", "text/html"]), false, false), ["text/plain;charset=utf-8", "text/html"]);
    assert_eq!(plan(&s(&["UTF8_STRING", "STRING"]), false, false), ["UTF8_STRING"], "the plain alias");
    assert_eq!(plan(&s(&["text/plain"]), false, false), ["text/plain"]);
    assert!(plan(&s(&["image/png", "image/jpeg"]), false, false).is_empty(), "images are never taken");
    assert!(plan(&s(&["text/uri-list", "x-special/gnome-copied-files"]), false, false).is_empty(), "files and URIs are never taken");
    assert_eq!(plan(&s(&["text/plain", "image/png", "text/uri-list"]), false, false), ["text/plain"], "only the text of a mixed offer");
    let mut t = Takeover::new();
    assert!(t.new_source(&s(&["image/png"]), false, false).is_empty());
    assert_eq!(t.phase(), Phase::Idle, "nothing to read, nothing held");
}

#[test]
fn sensitive_selections_are_skipped_and_never_served() {
    for secret in [
        &["text/plain", "x-kde-passwordManagerHint"][..],
        &["text/plain", "application/x-sankasi-sensitive"][..],
        &["text/plain", "application/x-sankasi-secret"][..],
        &["text/plain", "x-gtk/password"][..],
        &["text/plain", "X-KDE-PasswordManagerHint"][..],
    ] {
        let mut t = Takeover::new();
        assert!(t.new_source(&s(secret), false, false).is_empty(), "{secret:?}");
        assert_eq!(t.phase(), Phase::Idle);
        t.selection_cleared(Instant::now());
        assert_eq!(t.poll_source(true, Instant::now()), None, "nothing to offer for {secret:?}");
    }
    // a password field (BL2787's detection by the caller) and a focused secret field's provenance (BL3194) too
    assert!(Takeover::new().new_source(&s(&["text/plain"]), true, false).is_empty());
    assert!(Takeover::new().new_source(&s(&["text/plain"]), false, true).is_empty());
    assert!(Takeover::new().new_source(&s(&["text/plain"]), false, false).len() == 1, "and an ordinary one is taken");
}

#[test]
fn html_is_sanitised_before_it_is_stored() {
    let raw = br#"<p onclick="steal()">Hello <b>bold</b> <a href="javascript:evil()">x</a> <a href="https://example.test/">link</a><script>alert(1)</script><iframe src="https://evil.test"></iframe></p>"#;
    let mut t = held(&["text/plain", "text/html"], Some(raw), Some(b"Hello bold link"));
    t.selection_cleared(Instant::now());
    assert!(t.poll_source(true, Instant::now()).is_some());
    let html = String::from_utf8(t.serve("text/html").unwrap().to_vec()).unwrap();
    assert!(!html.contains("<script") && !html.contains("alert(1)") && !html.contains("onclick") && !html.contains("javascript:") && !html.contains("<iframe"), "{html}");
    assert!(html.contains("<b>bold</b>") && html.contains("https://example.test/"), "formatting and the plain link stay: {html}");
    assert_eq!(&**t.serve("text/plain").unwrap(), b"Hello bold link");
}

#[test]
fn a_copy_of_two_megabytes_is_cut_to_one_and_says_so_once() {
    let big_html = vec![b'a'; 2 * 1024 * 1024];
    let mut t = Takeover::new();
    t.new_source(&s(&["text/html", "text/plain"]), false, false);
    let g = t.generation();
    let d = t.deliver(g, "text/html", big_html.clone(), false);
    assert!(d.kept && d.truncated);
    let d = t.deliver(g, "text/plain", big_html, false);
    assert!(d.kept && d.truncated);
    t.selection_cleared(Instant::now());
    t.poll_source(true, Instant::now());
    assert_eq!(t.serve("text/html").unwrap().len(), MAX_HTML_BYTES, "HTML is cut to 1 MB");
    assert_eq!(t.serve("text/plain").unwrap().len(), MAX_HTML_BYTES, "and so is plain text");
    assert!(t.take_truncated(), "the toast is asked for");
    assert!(!t.take_truncated(), "once");
    // exactly 1 MB is not truncated
    let mut t = Takeover::new();
    t.new_source(&s(&["text/html"]), false, false);
    let g = t.generation();
    assert!(!t.deliver(g, "text/html", vec![b'a'; MAX_HTML_BYTES], false).truncated);
}

#[test]
fn the_bounded_reader_stops_at_the_cap_and_at_the_time() {
    // more than the cap: it stops reading soon after it, without waiting for the writer to end
    let (mut rd, mut wr) = UnixStream::pair().unwrap();
    let writer = std::thread::spawn(move || {
        let chunk = vec![b'x'; 65536];
        for _ in 0..64 {
            if wr.write_all(&chunk).is_err() {
                break;
            }
        }
    });
    let t0 = Instant::now();
    let (bytes, timed_out) = read_bounded(&mut rd, MAX_HTML_BYTES, READ_TIMEOUT);
    assert!(!timed_out && bytes.len() > MAX_HTML_BYTES && bytes.len() <= MAX_HTML_BYTES + 2 * 65536, "{} bytes", bytes.len());
    assert!(t0.elapsed() < READ_TIMEOUT, "it did not wait for the end of 4 MB");
    drop(rd);
    let _ = writer.join();
    // a source that says nothing: 500 ms in all, and the read is reported as timed out
    let (mut rd, _wr) = UnixStream::pair().unwrap();
    let t0 = Instant::now();
    let (bytes, timed_out) = read_bounded(&mut rd, MAX_HTML_BYTES, Duration::from_millis(120));
    assert!(timed_out && bytes.is_empty());
    assert!(t0.elapsed() >= Duration::from_millis(100) && t0.elapsed() < Duration::from_millis(600), "{:?}", t0.elapsed());
    assert_eq!(READ_TIMEOUT, Duration::from_millis(500));
    // a source that sends a little and then stalls: timed out, so the caller throws it away
    let (mut rd, mut wr) = UnixStream::pair().unwrap();
    wr.write_all(b"half").unwrap();
    let (bytes, timed_out) = read_bounded(&mut rd, MAX_HTML_BYTES, Duration::from_millis(120));
    assert_eq!((bytes.as_slice(), timed_out), (&b"half"[..], true));
    // a source that ends: everything, not timed out
    let (mut rd, mut wr) = UnixStream::pair().unwrap();
    wr.write_all(b"whole").unwrap();
    drop(wr);
    assert_eq!(read_bounded(&mut rd, MAX_HTML_BYTES, READ_TIMEOUT), (b"whole".to_vec(), false));
}

#[test]
fn a_read_that_timed_out_or_is_stale_or_unplanned_is_not_kept() {
    let mut t = Takeover::new();
    t.new_source(&s(&["text/plain"]), false, false);
    let g = t.generation();
    assert!(!t.deliver(g, "text/plain", b"half".to_vec(), true).kept, "timed out: thrown away");
    assert!(!t.deliver(g, "image/png", vec![1, 2, 3], false).kept, "an image is not kept");
    assert!(!t.deliver(g, "text/plain", vec![], false).kept, "nothing read");
    assert!(!t.deliver(g + 7, "text/plain", b"stale".to_vec(), false).kept, "a read of another selection");
    t.selection_cleared(Instant::now());
    assert_eq!(t.poll_source(true, Instant::now()), None, "nothing kept, nothing offered");
}

#[test]
fn the_copy_is_offered_only_once_the_source_client_has_gone() {
    let mut t = held(&["text/plain;charset=utf-8", "text/html"], Some(b"<b>x</b>"), Some(b"x"));
    let t0 = Instant::now();
    // while the source lives: nothing is served, whatever is asked
    assert_eq!(t.phase(), Phase::Reading);
    assert!(t.serve("text/plain").is_none() && t.serve("text/html").is_none(), "pass-through while the source is live");
    t.selection_cleared(t0);
    assert_eq!(t.poll_source(false, t0 + Duration::from_millis(10)), None, "the client is still there: not yet");
    assert!(t.serve("text/plain").is_none());
    // the client is gone: now it is offered, in the types the source offered
    let offered = t.poll_source(true, t0 + Duration::from_millis(20)).expect("offered");
    assert_eq!(offered, ["text/html", "text/plain;charset=utf-8"]);
    assert!(t.is_serving());
    assert_eq!(&**t.serve("text/html").unwrap(), b"<b>x</b>");
    assert_eq!(&**t.serve("text/plain;charset=utf-8").unwrap(), b"x");
    assert_eq!(&**t.serve("UTF8_STRING").unwrap(), b"x", "a plain alias is the same copy");
    assert!(t.serve("image/png").is_none() && t.serve("text/uri-list").is_none(), "nothing else is served");
}

#[test]
fn a_client_that_only_unset_its_selection_is_not_resurrected() {
    let mut t = held(&["text/plain"], None, Some(b"private"));
    let t0 = Instant::now();
    t.selection_cleared(t0);
    assert_eq!(t.poll_source(false, t0 + GONE_GRACE + Duration::from_millis(1)), None);
    assert_eq!(t.phase(), Phase::Idle, "past the grace with the client alive: dropped");
    assert!(!t.holds_anything() && t.serve("text/plain").is_none());
}

#[test]
fn a_new_selection_replaces_the_copy_and_the_serving_ends() {
    let mut t = held(&["text/plain"], None, Some(b"old"));
    t.selection_cleared(Instant::now());
    t.poll_source(true, Instant::now());
    assert!(t.serve("text/plain").is_some());
    t.new_source(&s(&["text/plain"]), false, false); // an app copied something else
    assert!(t.serve("text/plain").is_none() && !t.is_serving(), "the old copy is gone");
}

#[test]
fn locking_clears_the_copy_and_says_whether_it_was_the_clipboard() {
    let mut t = held(&["text/plain"], None, Some(b"secret-ish"));
    // locked while the source is still live: dropped, nothing for the compositor to take back
    assert!(!t.clear());
    assert!(!t.holds_anything() && t.phase() == Phase::Idle);
    // locked while the copy is the clipboard's content: dropped, and the compositor is told to take the selection back
    let mut t = held(&["text/plain"], None, Some(b"secret-ish"));
    t.selection_cleared(Instant::now());
    t.poll_source(true, Instant::now());
    assert!(t.clear(), "it was being served");
    assert!(t.serve("text/plain").is_none());
    // a read that comes back after the lock is not kept
    let mut t = Takeover::new();
    t.new_source(&s(&["text/plain"]), false, false);
    let g = t.generation();
    t.clear();
    assert!(!t.deliver(g, "text/plain", b"late".to_vec(), false).kept);
}

#[test]
fn html_only_gets_a_plain_fallback_and_plain_only_gets_no_html() {
    let mut t = held(&["text/html"], Some(b"<p>Hello <b>there</b></p>"), None);
    t.selection_cleared(Instant::now());
    let offered = t.poll_source(true, Instant::now()).unwrap();
    assert!(offered.contains(&"text/html".to_string()) && offered.contains(&"text/plain".to_string()), "{offered:?}");
    let plain = String::from_utf8(t.serve("text/plain").unwrap().to_vec()).unwrap();
    assert!(plain.contains("Hello") && plain.contains("there") && !plain.contains('<'), "{plain:?}");
    let mut t = held(&["text/plain"], None, Some(b"just text"));
    t.selection_cleared(Instant::now());
    assert_eq!(t.poll_source(true, Instant::now()).unwrap(), ["text/plain", "text/plain;charset=utf-8"].map(String::from).iter().filter(|x| t.offered_types().contains(x)).cloned().collect::<Vec<_>>());
    assert!(t.serve("text/html").is_none(), "no HTML is made up");
}

#[test]
fn the_glue_in_the_compositor_uses_every_helper() {
    let w = include_str!("../wayland_socket.rs");
    for needle in ["takeover.new_source(", "takeover.deliver(", "takeover.selection_cleared(", "takeover.poll_source(", "takeover.serve(", "takeover.clear()", "read_bounded(", "set_clipboard_takeover"] {
        assert!(w.contains(needle), "wayland_socket.rs calls {needle}");
    }
    let c = include_str!("clipboard.rs");
    assert!(include_str!("takeover.rs").contains("sanitise_html(") && include_str!("takeover.rs").contains("truncate_html(") && include_str!("takeover.rs").contains("negotiate_rich_mime(") && include_str!("takeover.rs").contains("html_to_plain_text("));
    assert!(c.contains("pub fn sanitise_html"));
}

#[test]
fn an_owner_that_died_without_clearing_is_found_by_asking_for_its_client() {
    // smithay tells the handler nothing when a client dies: the selection is still "live" for the take-over, and the client's absence is what counts
    let mut t = held(&["text/plain"], None, Some(b"left behind"));
    let t0 = Instant::now();
    assert_eq!(t.poll_source(false, t0), None, "the owner is there: pass-through");
    assert!(!t.is_serving());
    let offered = t.poll_source(true, t0 + Duration::from_millis(5)).expect("the owner is gone");
    assert!(offered.iter().any(|m| m.starts_with("text/plain")));
    assert_eq!(&**t.serve("text/plain").unwrap(), b"left behind");
    // and an owner that died before anything was read leaves nothing to offer
    let mut t = Takeover::new();
    t.new_source(&s(&["text/plain"]), false, false);
    assert_eq!(t.poll_source(true, t0), None);
    assert!(!t.holds_anything());
}
