//! BL10045: what the picture chooser offers besides the initials and the person's own photos: twelve Sankasi pictures and the colour emoji.

/// The Sankasi pictures: animals, flowers and places, drawn to the edge of a square (whoever shows one cuts the disc). Name and SVG.
pub const PICTURES: [(&str, &str); 12] = [
    ("Fox", include_str!("../pictures/fox.svg")),
    ("Panda", include_str!("../pictures/panda.svg")),
    ("Owl", include_str!("../pictures/owl.svg")),
    ("Penguin", include_str!("../pictures/penguin.svg")),
    ("Sunflower", include_str!("../pictures/sunflower.svg")),
    ("Tulips", include_str!("../pictures/tulip.svg")),
    ("Lotus", include_str!("../pictures/lotus.svg")),
    ("Cherry blossom", include_str!("../pictures/blossom.svg")),
    ("Mountain lake", include_str!("../pictures/mountain.svg")),
    ("Northern lights", include_str!("../pictures/aurora.svg")),
    ("Beach", include_str!("../pictures/beach.svg")),
    ("Forest", include_str!("../pictures/forest.svg")),
];

/// design review 17 Dec 4:10 PM: the 12 Suggestions by name, in the chooser's order. A new account starts with one of them at random (the
/// installer, Settings > Users), and an account with no picture of its own shows one (the greeter, Settings) instead of initials.
pub const SUGGESTIONS: [&str; 12] = {
    let mut names = [""; 12];
    let mut i = 0;
    while i < 12 {
        names[i] = PICTURES[i].0;
        i += 1;
    }
    names
};

/// The Suggestion shown for an account with no picture of its own: random across accounts, but the same one for `key` (the username)
/// on every screen and every boot, since the greeter cannot write a choice down.
pub fn suggestion_for(key: &str) -> usize {
    // FNV-1a: stable across builds (std's hasher is seeded per process)
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (h % PICTURES.len() as u64) as usize
}

/// The index of Suggestion `name`.
pub fn suggestion_index(name: &str) -> Option<usize> {
    SUGGESTIONS.iter().position(|n| *n == name.trim())
}

/// Picture `i` at `px` x `px`, straight RGBA.
pub fn picture_rgba(i: usize, px: u32) -> Option<Vec<u8>> {
    Some(crate::straight(&crate::render_pixmap(PICTURES.get(i)?.1, px)?))
}

/// The emoji on offer, with their names.
pub const EMOJI: [(char, &str); 24] = [
    ('\u{1F600}', "Grinning face"),
    ('\u{1F60E}', "Cool face"),
    ('\u{1F60D}', "Heart eyes"),
    ('\u{1F913}', "Nerd"),
    ('\u{1F973}', "Party"),
    ('\u{1F634}', "Sleeping"),
    ('\u{1F916}', "Robot"),
    ('\u{1F47D}', "Alien"),
    ('\u{1F984}', "Unicorn"),
    ('\u{1F436}', "Dog"),
    ('\u{1F431}', "Cat"),
    ('\u{1F43B}', "Bear"),
    ('\u{1F428}', "Koala"),
    ('\u{1F981}', "Lion"),
    ('\u{1F42F}', "Tiger"),
    ('\u{1F435}', "Monkey"),
    ('\u{1F438}', "Frog"),
    ('\u{1F419}', "Octopus"),
    ('\u{1F98B}', "Butterfly"),
    ('\u{1F335}', "Cactus"),
    ('\u{1F355}', "Pizza"),
    ('\u{1F3A8}', "Palette"),
    ('\u{1F3B8}', "Guitar"),
    ('\u{1F680}', "Rocket"),
];

const EMOJI_FONT: &str = "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf";

/// The colour picture of `c` at `px` x `px` from the Noto font, straight RGBA. None where the font is not installed.
pub fn emoji_rgba(c: char, px: u32) -> Option<Vec<u8>> {
    static FONT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let data = FONT.get_or_init(|| std::fs::read(EMOJI_FONT).unwrap_or_default());
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    let glyph = face.glyph_raster_image(face.glyph_index(c)?, u16::MAX)?;
    let from = tiny_skia::Pixmap::decode_png(glyph.data).ok()?;
    let mut to = tiny_skia::Pixmap::new(px, px)?;
    let k = px as f32 / from.width().max(from.height()) as f32;
    let (dx, dy) = ((px as f32 - from.width() as f32 * k) / 2.0, (px as f32 - from.height() as f32 * k) / 2.0);
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    to.draw_pixmap(0, 0, from.as_ref(), &paint, tiny_skia::Transform::from_row(k, 0.0, 0.0, k, dx, dy), None);
    Some(crate::straight(&to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_fills_its_square() {
        for (i, (name, _)) in PICTURES.iter().enumerate() {
            let px = picture_rgba(i, 64).unwrap_or_else(|| panic!("{name} does not parse"));
            assert!(px.chunks(4).all(|p| p[3] == 255), "{name} has a hole");
            let first = &px[..3];
            assert!(px.chunks(4).filter(|p| &p[..3] != first).count() > 1000, "{name} is a picture");
        }
    }

    #[test]
    fn every_emoji_has_its_picture_where_the_font_is() {
        if !std::path::Path::new(EMOJI_FONT).exists() {
            return;
        }
        for (c, name) in EMOJI {
            let px = emoji_rgba(c, 64).unwrap_or_else(|| panic!("no picture for {name}"));
            assert!(px.chunks(4).any(|p| p[3] == 255) && px[3] == 0, "{name}");
        }
    }
}

#[cfg(test)]
mod suggestion_tests {
    use super::*;

    /// design review 17 Dec: the fallback is one of the 12 Suggestions, stable per account and spread across accounts.
    #[test]
    fn the_fallback_suggestion_is_stable_per_account_and_varies_between_accounts() {
        assert_eq!(suggestion_for("ada"), suggestion_for("ada"));
        let seen: std::collections::HashSet<usize> = ["ada", "bob", "carol", "dave", "erin", "frank", "grace", "heidi", "ivan", "judy"].iter().map(|u| suggestion_for(u)).collect();
        assert!(seen.len() >= 5, "ten accounts get varied pictures: {seen:?}");
        assert!(seen.iter().all(|&i| i < 12 && picture_rgba(i, 8).is_some()));
        assert_eq!(SUGGESTIONS.len(), 12);
        assert_eq!(suggestion_index("Fox"), Some(0));
    }

    /// A new account's random pick is a Suggestion, none repeated until all twelve are given out.
    #[test]
    fn random_suggestions_do_not_repeat_until_all_are_used() {
        let dir = std::env::temp_dir().join(format!("sk-sugg-{}", std::process::id()));
        let record = dir.join("assigned");
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("XDG_STATE_HOME", dir.join("state"));
        let mut got = Vec::new();
        for seed in 0..12u64 {
            got.push(crate::assign_random_in(&record, seed * 7 + 3, &SUGGESTIONS).unwrap());
        }
        let unique: std::collections::HashSet<_> = got.iter().collect();
        assert_eq!(unique.len(), 12, "all twelve before any repeats: {got:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
