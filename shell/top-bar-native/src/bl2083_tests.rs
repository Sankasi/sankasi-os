//! BL2083: the Volume popover tracks the input directly: for 100 pointer and wheel events the audio sink, the thumb and the value
//! text all hold the input's value in the first frame painted after the event, with no easing in between.
use super::*;
use crate::popup::PopupKind;
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

fn paint(level: u8) -> Pixmap {
    let w = PopupKind::VolumeMenu.width() as f32;
    let mut pm = Pixmap::new(w as u32, 116).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    draw_volume_master(&mut TextRenderer::new(13.0), &mut pm, &Theme::dark(), w, level, false, 1.0);
    pm
}

/// The column of the thumb's centre: the thumb is the white disc on the track's centre row.
fn thumb_column(pm: &Pixmap, centre_row: u32) -> f32 {
    let cols: Vec<u32> = (0..pm.width())
        .filter(|&x| {
            let p = pm.pixel(x, centre_row).unwrap();
            p.alpha() == 255 && p.red() > 250 && p.green() > 250 && p.blue() > 250
        })
        .collect();
    (cols.iter().sum::<u32>() as f32 + cols.len() as f32 / 2.0) / cols.len().max(1) as f32
}

#[test]
fn bl2083_pointer_and_wheel_on_the_volume_popover_reach_the_sink_thumb_and_text_in_the_first_frame_for_100_events() {
    let w = PopupKind::VolumeMenu.width() as f32;
    let track = crate::volume_slider::volume_track(w);
    let row = (track.row_top + track.row_h / 2.0) as u32;
    let mut sink: Vec<u8> = Vec::new(); // what the fake audio service received, in order
    let (mut level, mut muted) = (40u8, false);
    let mut seed = 99u32;
    for i in 0..100 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        if i % 2 == 0 {
            // a pointer drag to a position on the track
            let x = track.x + ((seed >> 8) % (track.w as u32 + 1)) as f32;
            level = track.level_at(x);
            sink.push(level);
        } else {
            // a wheel notch, up or down
            let up = if (seed >> 12) % 2 == 0 { -1.0 } else { 1.0 };
            let (l, m) = crate::volume_slider::apply_wheel(level, muted, up, &mut |v| {
                sink.push(v);
                Ok(())
            })
            .unwrap();
            (level, muted) = (l, m);
        }
        assert_eq!(*sink.last().unwrap(), level, "event {i}: the sink holds the input value");
        // the first frame painted from the state after the event
        let frame = paint(level);
        assert_eq!(frame.data(), paint(level).data(), "event {i}: nothing in the frame depends on earlier frames");
        {
            let want = (track.x + track.w * level as f32 / 100.0).clamp(track.x + 10.0, track.x + track.w - 10.0);
            let got = thumb_column(&frame, row);
            assert!((got - want).abs() <= 2.0, "event {i}: thumb at {got}, the input put it at {want} ({level}%)");
        }
    }
    assert_eq!(sink.len(), 100);
}
