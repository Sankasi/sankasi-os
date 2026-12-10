//! B10 on the screen: a refusal's bar sits below the top bar, so the top bar (its clock, its privacy dots) stays in view;
//! a screenshot's question keeps the very top (owner PC, 7 Nov: "Ask Sankasi was stopped from doing this, 20 times" hid
//! the top bar). Drawn on a CPU frame at 1x and at 2x (4K). Fails if the note is drawn at the top again.
use sankasi_compositor::capture::Bar;
use sankasi_compositor::shell::{capture_bar_top, draw_capture_bar};
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::windows::TOP_BAR_HEIGHT;
use std::time::Instant;

fn screen(w: u32, h: u32, scale: f64) -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (w, h),
        scale,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// The rows that something was drawn on, anywhere on the row. BL4913 made a
/// note a compact pill centred near the top, so the left edge is no longer the
/// column the bar covers.
fn drawn_rows(px: &[u8], w: u32, h: u32) -> Vec<u32> {
    (0..h)
        .filter(|y| {
            let row = &px[(*y * w * 4) as usize..((y * w + w) * 4) as usize];
            row.chunks_exact(4).any(|p| p[0..3] != [0, 0, 0])
        })
        .collect()
}

#[test]
fn a_refusal_is_said_below_the_top_bar_and_a_question_at_the_top() {
    for (w, h, scale) in [(1280u32, 800u32, 1u32), (3840, 2160, 2)] {
        let mut st = screen(w, h, scale as f64);
        st.capture.bar = Some(Bar::Note {
            text: "Ask Sankasi was stopped from doing this, 5 times: use your microphone.".into(),
            until: None,
        });
        let top = TOP_BAR_HEIGHT * scale;
        assert_eq!(capture_bar_top(&st, w, h, scale), top);
        let mut px = vec![0u8; (w * h * 4) as usize];
        draw_capture_bar(&mut px, w, h, scale, &st);
        // BL4913 (VMware tester, 7 Dec): a note is one compact pill sized to its
        // text and centred near the top, never a full-width bar whose text runs
        // past a small display. It must still start at or below the top bar's
        // reserve so the top bar's rows are left alone.
        let rows = drawn_rows(&px, w, h);
        assert!(
            rows.first().unwrap_or(&0) >= &top,
            "at {w}x{h}: the top bar's rows are left alone"
        );
        assert_eq!(
            rows.len() as u32,
            44 * scale,
            "the whole pill, just below it"
        );

        st.capture.bar = Some(Bar::Ask {
            delay: 0,
            at: Instant::now(),
            record: None,
        });
        assert_eq!(capture_bar_top(&st, w, h, scale), 0);
        let mut px = vec![0u8; (w * h * 4) as usize];
        draw_capture_bar(&mut px, w, h, scale, &st);
        assert_eq!(
            drawn_rows(&px, w, h).first(),
            Some(&0),
            "a question keeps the top"
        );
    }
}
