//! Embedded region flags for the locale selector, rendered sharply at buffer scale.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_toolkit::{
    icons::{blit_icon, IconBitmap},
    render::Renderer,
};
use std::{cell::RefCell, collections::HashMap};

thread_local! {
    static CACHE: RefCell<HashMap<(&'static str, u32), IconBitmap>> = RefCell::new(HashMap::new());
}

fn svg(region: &str) -> Option<&'static str> {
    macro_rules! flag {
        ($code:literal) => {
            include_str!(concat!("../assets/flags/", $code, ".svg"))
        };
    }
    Some(match region {
        "us" => flag!("us"),
        "gb" => flag!("gb"),
        "de" => flag!("de"),
        "es" => flag!("es"),
        "fr" => flag!("fr"),
        "br" => flag!("br"),
        "it" => flag!("it"),
        "nl" => flag!("nl"),
        "pl" => flag!("pl"),
        "ru" => flag!("ru"),
        "jp" => flag!("jp"),
        "cn" => flag!("cn"),
        "kr" => flag!("kr"),
        "eg" => flag!("eg"),
        _ => return None,
    })
}

pub fn draw(buf: &mut Renderer, region: &str, x: i32, y: i32) {
    let Some(source) = svg(region) else { return };
    let scale = buf.scale_f().ceil().max(1.0) as u32;
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let icon = cache.entry((source, scale)).or_insert_with(|| {
            let tree =
                usvg::Tree::from_str(source, &usvg::Options::default()).expect("bundled flag SVG");
            let mut bitmap = tiny_skia::Pixmap::new(20 * scale, 14 * scale).unwrap();
            let fit = (20.0 / tree.size().width()).min(14.0 / tree.size().height());
            let dx = (20.0 - tree.size().width() * fit) / 2.0;
            let dy = (14.0 - tree.size().height() * fit) / 2.0;
            let transform =
                tiny_skia::Transform::from_scale(fit * scale as f32, fit * scale as f32)
                    .post_translate(dx * scale as f32, dy * scale as f32);
            resvg::render(&tree, transform, &mut bitmap.as_mut());
            IconBitmap {
                width: 20,
                height: 14,
                scale,
                pixels: bitmap.take(),
            }
        });
        blit_icon(buf, icon, x, y);
    });
}
