//! Compositor side of the desktop sheaf: drives the desktop-actions sheaf runtime and paints the
//! gathered tablet from it. The runtime holds the state; `sheaf_tablet` holds the pixels.

use super::sheaf_tablet::{paint_tablet, Canvas, PtRect, TabletGeometry, TabletPaint};
pub use sankasi_desktop_actions::sheaf::runtime::{SheafRuntime, UnfurlAction};
use sankasi_desktop_actions::sheaf::{failure::TileKind, state::SheafState};

/// Paint `folder`'s tablet in `tile` if it is a gathered sheaf; an ordinary tile or an open arc
/// (the tablet then contracts, drawn by the caller) paints nothing here.
pub fn paint_gathered(
    rt: &SheafRuntime,
    folder: &str,
    canvas: &mut Canvas,
    tile: PtRect,
    paint: &TabletPaint,
) -> Option<TabletGeometry> {
    let e = rt.entry(folder)?;
    if e.model.tile != TileKind::Sheaf || e.model.machine.state() != SheafState::Gathered {
        return None;
    }
    Some(paint_tablet(canvas, tile, e.model.count, paint))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_desktop_actions::sheaf::{failure::FolderEvent, persist::SheafConfig};

    fn rt() -> SheafRuntime {
        let cfg = SheafConfig { gathered: vec!["/a".into(), "/b".into()], ..Default::default() };
        SheafRuntime::login(cfg, |f| if f == "/a" { 12 } else { 1 })
    }

    #[test]
    fn sheaf_runtime_paints_tablet_for_a_gathered_sheaf_only() {
        let r = rt();
        let tile = PtRect::new(10.0, 6.0, 96.0, 96.0);
        let p = TabletPaint { dominant: [200, 60, 40], face_fill: [250, 250, 250], chip_fill: [20, 20, 20] };
        let mut c = Canvas::transparent(120, 112, 1);
        let g = paint_gathered(&r, "/a", &mut c, tile, &p).expect("12-item folder is a sheaf");
        assert_eq!(g.bounds, PtRect::new(12.0, 8.0, 92.0, 92.0));
        assert!(c.alpha_at(60, 50) > 0);
        // A one-item folder is an ordinary tile: nothing painted.
        let mut c2 = Canvas::transparent(120, 112, 1);
        assert!(paint_gathered(&r, "/b", &mut c2, tile, &p).is_none());
    }

    #[test]
    fn emptied_folder_stops_painting_a_tablet() {
        let mut r = rt();
        r.event("/a", FolderEvent::Emptied);
        let tile = PtRect::new(10.0, 6.0, 96.0, 96.0);
        let p = TabletPaint { dominant: [1, 2, 3], face_fill: [9, 9, 9], chip_fill: [0, 0, 0] };
        let mut c = Canvas::transparent(120, 112, 1);
        assert!(paint_gathered(&r, "/a", &mut c, tile, &p).is_none());
    }
}
