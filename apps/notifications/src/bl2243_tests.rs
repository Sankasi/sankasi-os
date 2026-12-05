//! BL2243 on the notification cards (docs/design/depth-text-glass.md section 3): the `edge_definition` line is one uniform 1 px ring just
//! inside each card's rounded edge, the same on all four sides and at the corners, at the material's alpha (0.10 dark, 0.14 light).
use crate::layer_ui::{draw_card_edges, edge_alpha, glass_alpha, to_argb_premultiplied};

#[test]
fn bl2243_the_card_edge_is_uniform_at_the_notification_alpha() {
    for dark in [true, false] {
        assert_eq!(edge_alpha(dark), if dark { 0.10 } else { 0.14 });
        let (w, h) = (380u32, 120u32);
        let card = (10i32, 10i32, 360u32, 100u32);
        let bg = if dark { 0x0020262Eu32 } else { 0x00F1F2F5 };
        let fg = if dark { [245u8, 246, 249] } else { [20u8, 24, 30] };
        let px = vec![bg; (w * h) as usize];
        let mut out = to_argb_premultiplied(&px, w, h, &[card], glass_alpha(dark));
        draw_card_edges(&mut out, w, h, &[card], fg, edge_alpha(dark));
        // straight luma of a pixel of the (premultiplied B, G, R, A) image
        let luma = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            let a = out[i + 3] as f64 / 255.0;
            (0.2126 * out[i + 2] as f64 + 0.7152 * out[i + 1] as f64 + 0.0722 * out[i] as f64) / a
        };
        let inner = luma(190, 60);
        let e = |x: u32, y: u32| luma(x, y) - inner;
        let (cx0, cy0, cw, ch) = (card.0 as u32, card.1 as u32, card.2, card.3);
        let mids = [e(cx0 + cw / 2, cy0), e(cx0 + cw / 2, cy0 + ch - 1), e(cx0, cy0 + ch / 2), e(cx0 + cw - 1, cy0 + ch / 2)];
        // the ring is one pixel wide at the card edge; the four midpoints agree to a level
        let want = edge_alpha(dark) as f64 * (0.2126 * fg[0] as f64 + 0.7152 * fg[1] as f64 + 0.0722 * fg[2] as f64 - inner) * 0.5;
        let (lo, hi) = (mids.iter().cloned().fold(f64::MAX, f64::min), mids.iter().cloned().fold(f64::MIN, f64::max));
        eprintln!("BL2243 notification dark={dark}: midpoints {mids:?} (half-covered ring about {want:.1})");
        assert!(hi - lo <= 1.5, "dark={dark}: the ring differs between sides: {mids:?}");
        assert!(mids.iter().all(|v| v.abs() > 0.5), "dark={dark}: the ring is there: {mids:?}");
        // never brighter at the top than at the sides
        assert!(mids[0] <= mids[2] + 1.0 && mids[0] <= mids[3] + 1.0);
    }
}
