//! BL1827: the emoji and character picker (Super+period). Search by name and keyword, categories, a Recent row (the last 24
//! used, kept on disk) and the skin-tone choice. Picking inserts the emoji into the focused text field through
//! zwp_text_input_v3 `commit_string`; with no text field focused it is placed on the clipboard and "Copied" is shown.
//! This is the model and the key handling; the picker's look is design spec (pending).

use super::emoji_data::{EMOJI, GROUPS};

/// How many recently used emoji are kept (BL2579: 16).
pub const RECENT_MAX: usize = 16;
/// BL2579: long-press threshold in milliseconds before the skin tone submenu appears.
pub const LONG_PRESS_MS: u64 = 300;
/// Skin tones, index 1..=5 (0 is none), as the Unicode names spell them.
pub const TONES: [&str; 5] = ["light", "medium-light", "medium", "medium-dark", "dark"];
/// Extra words a name does not contain but people type.
const ALIASES: &[(&str, &str)] = &[
    ("smile", "grinning smiling happy"),
    ("happy", "grinning smiling"),
    ("sad", "crying frowning disappointed"),
    ("love", "heart kiss"),
    ("lol", "face with tears of joy laughing"),
    ("yes", "thumbs up check"),
    ("no", "thumbs down cross"),
    ("ok", "ok hand check"),
    ("cat", "cat face"),
    ("dog", "dog face"),
];

/// A name without its skin-tone suffix is a base emoji.
fn is_base(name: &str) -> bool {
    !TONES.iter().any(|t| name.ends_with(&format!(": {t} skin tone")))
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

/// Whether `token` (what was typed) matches `word` of a name: a prefix of it, or a near stem of it ("smile" ~ "smiling").
fn word_matches(token: &str, word: &str) -> bool {
    if word.starts_with(token) {
        return true;
    }
    let cp = common_prefix(token, word);
    token.chars().count() >= 4 && cp >= 4 && cp + 1 >= token.chars().count()
}

/// Score of `query` against an emoji name and its group: 0 for no match, higher for a better one.
fn score(query: &str, name: &str, group: &str) -> u32 {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return 1;
    }
    let name_l = name.to_lowercase();
    if name_l == q {
        return 100;
    }
    let words: Vec<&str> = name_l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut total = 0;
    for token in q.split_whitespace() {
        let mut best = 0;
        if words.iter().any(|w| w == &token) {
            best = best.max(20);
        }
        if words.iter().any(|w| word_matches(token, w)) {
            best = best.max(10);
        }
        if name_l.contains(token) {
            best = best.max(5);
        }
        if group.to_lowercase().contains(token) {
            best = best.max(2);
        }
        for (key, extra) in ALIASES {
            if *key == token && extra.split_whitespace().any(|w| name_l.contains(w)) {
                best = best.max(4);
            }
        }
        if best == 0 {
            return 0;
        }
        total += best;
    }
    total
}

#[derive(Debug, Clone, Default)]
pub struct Recents {
    items: Vec<String>,
    path: Option<std::path::PathBuf>,
}

impl Recents {
    fn file() -> Option<std::path::PathBuf> {
        let base = crate::clip_env::var("XDG_STATE_HOME").ok().filter(|v| !v.is_empty()).map(std::path::PathBuf::from).or_else(|| {
            crate::clip_env::var("HOME").ok().filter(|v| !v.is_empty()).map(|h| std::path::PathBuf::from(h).join(".local/state"))
        })?;
        Some(base.join("sankasi").join("emoji-recent.json"))
    }

    pub fn load() -> Recents {
        let path = Self::file();
        let items = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .unwrap_or_default();
        Recents { items: items.into_iter().take(RECENT_MAX).collect(), path }
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    /// `glyph` was used: it goes to the front (once), the row keeps 24, and the file is rewritten.
    pub fn push(&mut self, glyph: &str) {
        self.items.retain(|g| g != glyph);
        self.items.insert(0, glyph.to_string());
        self.items.truncate(RECENT_MAX);
        if let Some(p) = &self.path {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if let Ok(b) = serde_json::to_vec(&self.items) {
                let _ = std::fs::write(p, b);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct EmojiPicker {
    pub open: bool,
    pub query: String,
    /// None: every category.
    pub category: Option<usize>,
    /// 0: none, 1..=5 the skin tones.
    pub tone: u8,
    pub selected: usize,
    pub recents: Recents,
    /// BL2579: index of the emoji currently being long-pressed for skin tone selection, if any.
    pub long_press_index: Option<usize>,
    /// BL2579: when the current press started (for the 300 ms threshold).
    pub press_started_at: Option<std::time::Instant>,
    /// BL2579: whether the skin tone submenu is visible after a long press exceeded the threshold.
    pub tone_submenu_open: bool,
}

impl Default for EmojiPicker {
    fn default() -> Self {
        EmojiPicker {
            open: false,
            query: String::new(),
            category: None,
            tone: 0,
            selected: 0,
            recents: Recents::default(),
            long_press_index: None,
            press_started_at: None,
            tone_submenu_open: false,
        }
    }
}

impl EmojiPicker {
    /// A picker whose Recent row is read from disk.
    pub fn load() -> EmojiPicker {
        EmojiPicker { recents: Recents::load(), ..Default::default() }
    }

    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.category = None;
        self.selected = 0;
        self.long_press_index = None;
        self.press_started_at = None;
        self.tone_submenu_open = false;
    }

    /// BL2579: begin tracking a press on the emoji at `index` for the skin tone submenu.
    pub fn begin_press(&mut self, index: usize) {
        self.long_press_index = Some(index);
        self.press_started_at = Some(std::time::Instant::now());
        self.tone_submenu_open = false;
    }

    /// BL2579: release the current press without selecting a skin tone variant.
    pub fn end_press(&mut self) {
        self.long_press_index = None;
        self.press_started_at = None;
        if !self.tone_submenu_open {
            // If the submenu never opened, this was a normal tap — pick() handles it.
        }
    }

    /// BL2579: check whether the current press has exceeded the long-press threshold and open the
    /// skin tone submenu if so. Returns true if the submenu just opened.
    pub fn tick_long_press(&mut self) -> bool {
        if let (Some(_idx), Some(started)) = (self.long_press_index, self.press_started_at) {
            if !self.tone_submenu_open && started.elapsed().as_millis() >= LONG_PRESS_MS as u128 {
                self.tone_submenu_open = true;
                return true;
            }
        }
        false
    }

    /// BL2579: select a skin tone from the submenu (1..=5), apply it to the long-pressed emoji,
    /// record it as recent, and close both the submenu and the picker. Returns the toned glyph.
    pub fn pick_tone_variant(&mut self, tone: u8) -> Option<String> {
        if !self.tone_submenu_open {
            return None;
        }
        let idx = self.long_press_index?;
        let results = self.results();
        let base_glyph = results.get(idx)?;
        // Find the base name for this glyph so we can look up the toned variant.
        let base_name = EMOJI.iter().find(|(g, _, _)| g == base_glyph).map(|(_, n, _)| *n)?;
        let want = format!("{base_name}: {} skin tone", TONES[tone as usize - 1]);
        let toned = EMOJI.iter().find(|(_, n, _)| *n == want).map_or(base_glyph.clone(), |(g, _, _)| g.to_string());
        self.recents.push(&toned);
        self.open = false;
        self.long_press_index = None;
        self.press_started_at = None;
        self.tone_submenu_open = false;
        Some(toned)
    }

    /// BL2579: whether the given emoji glyph has any skin tone variants in the table.
    pub fn has_skin_tones(glyph: &str) -> bool {
        let base_name = match EMOJI.iter().find(|(g, _, _)| *g == glyph) {
            Some((_, n, _)) => *n,
            None => return false,
        };
        EMOJI.iter().any(|(_, n, _)| n.starts_with(base_name) && n.contains("skin tone"))
    }

    pub fn categories() -> &'static [&'static str] {
        GROUPS
    }

    /// The glyphs shown now: base emoji matching the query and category, best match first (ties in Unicode order), with the
    /// chosen skin tone applied where the emoji has one.
    pub fn results(&self) -> Vec<String> {
        let mut scored: Vec<(u32, usize, &'static str, &'static str)> = EMOJI
            .iter()
            .enumerate()
            .filter(|(_, (_, name, g))| is_base(name) && self.category.is_none_or(|c| c == *g as usize))
            .filter_map(|(i, (glyph, name, g))| {
                let s = score(&self.query, name, GROUPS[*g as usize]);
                (s > 0).then_some((s, i, *glyph, *name))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.into_iter().map(|(_, _, glyph, name)| self.toned(glyph, name)).collect()
    }

    /// `glyph` (the base emoji called `name`) in the chosen skin tone, when the table has that variant.
    fn toned(&self, glyph: &'static str, name: &str) -> String {
        if self.tone == 0 {
            return glyph.to_string();
        }
        let want = format!("{name}: {} skin tone", TONES[self.tone as usize - 1]);
        EMOJI.iter().find(|(_, n, _)| *n == want).map_or(glyph.to_string(), |(g, _, _)| g.to_string())
    }

    pub fn type_text(&mut self, text: &str) {
        self.query.push_str(text);
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    pub fn cycle_category(&mut self) {
        self.category = match self.category {
            None => Some(0),
            Some(c) if c + 1 < GROUPS.len() => Some(c + 1),
            Some(_) => None,
        };
        self.selected = 0;
    }

    pub fn cycle_tone(&mut self, delta: i32) {
        self.tone = (self.tone as i32 + delta).rem_euclid(TONES.len() as i32 + 1) as u8;
    }

    pub fn step(&mut self, delta: i32) {
        let n = self.results().len();
        if n > 0 {
            self.selected = (self.selected as i32 + delta).clamp(0, n as i32 - 1) as usize;
        }
    }

    /// Enter: the highlighted emoji. It joins the Recent row, and the picker closes.
    pub fn pick(&mut self) -> Option<String> {
        let g = self.results().get(self.selected).cloned()?;
        self.recents.push(&g);
        self.open = false;
        Some(g)
    }
}

/// A key while the picker is open (evdev keycodes): Escape closes, Enter picks, arrows move (Up/Down by a row of 8), Tab
/// changes category, Page Up/Down change the skin tone, Backspace edits the search, text types into it.
pub fn picker_key(state: &mut crate::state::CompositorState, keycode: u32, text: &str) {
    let p = &mut state.emoji_picker;
    match keycode {
        1 => p.open = false,
        28 | 96 => state.emoji_pick = p.pick(),
        105 => p.step(-1),
        106 => p.step(1),
        103 => p.step(-8),
        108 => p.step(8),
        15 => p.cycle_category(),
        104 => p.cycle_tone(-1),
        109 => p.cycle_tone(1),
        14 => p.backspace(),
        _ if !text.is_empty() && !text.chars().any(|c| c.is_control()) => p.type_text(text),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_the_unicode_data_with_groups_and_names() {
        assert_eq!(GROUPS.len(), 9);
        assert!(EMOJI.len() > 3000, "{}", EMOJI.len());
        assert!(EMOJI.iter().any(|(g, n, _)| *g == "😀" && *n == "grinning face"));
        assert!(EMOJI.iter().any(|(_, n, _)| n.ends_with(": medium-dark skin tone")), "single skin tones are in the table");
        assert!(!EMOJI.iter().any(|(_, n, _)| n.contains("skin tone,")), "no two-person tone combinations");
    }

    #[test]
    fn searching_smile_finds_smiling_faces_first() {
        let mut p = EmojiPicker::default();
        p.type_text("smile");
        let r = p.results();
        assert!(!r.is_empty());
        let first = EMOJI.iter().find(|(g, _, _)| *g == r[0]).unwrap();
        assert!(first.1.contains("smil"), "{first:?}");
        // by keyword that is not in a name
        let mut q = EmojiPicker::default();
        q.type_text("happy");
        assert!(!q.results().is_empty());
        // nothing for nonsense
        let mut z = EmojiPicker::default();
        z.type_text("zzzzqqqq");
        assert!(z.results().is_empty());
    }

    #[test]
    fn categories_filter_and_tab_cycles_through_all_of_them() {
        let mut p = EmojiPicker::default();
        let all = p.results().len();
        p.cycle_category();
        assert_eq!(p.category, Some(0));
        let smileys = p.results().len();
        assert!(smileys > 50 && smileys < all);
        for _ in 0..GROUPS.len() {
            p.cycle_category();
        }
        assert_eq!(p.category, None, "after the last category, all again");
    }

    #[test]
    fn skin_tone_applies_to_emoji_that_have_one_and_not_to_others() {
        let mut p = EmojiPicker::default();
        p.type_text("waving hand");
        let plain = p.results()[0].clone();
        p.cycle_tone(1);
        p.cycle_tone(1);
        p.cycle_tone(1); // medium
        assert_eq!(p.tone, 3);
        let toned = p.results()[0].clone();
        assert_ne!(plain, toned);
        assert!(EMOJI.iter().any(|(g, n, _)| *g == toned && *n == "waving hand: medium skin tone"));
        let mut s = EmojiPicker::default();
        s.tone = 3;
        s.type_text("grinning face");
        assert_eq!(s.results()[0], "😀", "a face has no tone: unchanged");
        p.cycle_tone(-4);
        assert_eq!(p.tone, 5, "wraps round through none");
    }

    #[test]
    fn recent_row_keeps_16_newest_first_once_each_and_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_STATE_HOME", dir.path());
        let mut p = EmojiPicker::load();
        assert!(p.recents.items().is_empty());
        for g in ["😀", "😃", "😄", "😁"] {
            p.recents.push(g);
        }
        p.recents.push("😀");
        assert_eq!(p.recents.items(), ["😀", "😁", "😄", "😃"]);
        for i in 0..40 {
            p.recents.push(&format!("x{i}"));
        }
        assert_eq!(p.recents.items().len(), RECENT_MAX, "BL2579: recents must cap at 16");
        let again = EmojiPicker::load();
        assert_eq!(again.recents.items(), p.recents.items(), "persisted");
        crate::tenv::remove_var("XDG_STATE_HOME");
    }

    /// BL2579: invoke picker, search "smile", select 😊, verify it is picked and the picker closes.
    #[test]
    fn bl2579_search_smile_select_and_pick_inserts_and_closes() {
        let mut p = EmojiPicker::default();
        p.open();
        assert!(p.open);
        p.type_text("smile");
        let results = p.results();
        assert!(!results.is_empty(), "search 'smile' must return results");
        // Find 😊 in results; if not first, navigate to it.
        let smile_idx = results.iter().position(|g| g == "😊").expect("😊 must appear in smile search results");
        p.selected = smile_idx;
        let picked = p.pick();
        assert_eq!(picked, Some("😊".to_string()), "BL2579: selecting 😊 must return it");
        assert!(!p.open, "BL2579: picker must close after selection");
        assert_eq!(p.recents.items()[0], "😊", "BL2579: picked emoji must be added to recents");
    }

    /// BL2579: long-press 👍 for ≥300 ms opens the skin tone submenu; selecting medium-dark
    /// skin tone returns the toned variant and closes the picker.
    #[test]
    fn bl2579_long_press_thumbs_up_opens_skin_tone_submenu_after_300ms() {
        let mut p = EmojiPicker::default();
        p.open();
        p.type_text("thumbs up");
        let results = p.results();
        let thumbs_idx = results.iter().position(|g| g == "👍").expect("👍 must appear in thumbs up search");
        assert!(EmojiPicker::has_skin_tones("👍"), "👍 must have skin tone variants");

        // Begin press and verify submenu is not yet open.
        p.begin_press(thumbs_idx);
        assert!(!p.tone_submenu_open, "submenu must not open immediately");
        assert_eq!(p.long_press_index, Some(thumbs_idx));

        // Simulate elapsed time exceeding the threshold by backdating press_started_at.
        p.press_started_at = Some(std::time::Instant::now() - std::time::Duration::from_millis(LONG_PRESS_MS + 1));
        let opened = p.tick_long_press();
        assert!(opened, "BL2579: tick_long_press must return true when threshold exceeded");
        assert!(p.tone_submenu_open, "BL2579: skin tone submenu must be open after 300 ms");

        // Select medium-dark skin tone (index 4).
        let toned = p.pick_tone_variant(4);
        assert_eq!(toned, Some("👍🏾".to_string()), "BL2579: medium-dark skin tone variant must be returned");
        assert!(!p.open, "BL2579: picker must close after skin tone selection");
        assert!(!p.tone_submenu_open, "BL2579: submenu must close after selection");
        assert_eq!(p.recents.items()[0], "👍🏾", "BL2579: toned variant must be added to recents");
    }

    /// BL2579: long-press below the 300 ms threshold does NOT open the skin tone submenu.
    #[test]
    fn bl2579_short_press_does_not_open_skin_tone_submenu() {
        let mut p = EmojiPicker::default();
        p.open();
        p.type_text("thumbs up");
        let results = p.results();
        let thumbs_idx = results.iter().position(|g| g == "👍").unwrap();
        p.begin_press(thumbs_idx);
        // Do not backdate — elapsed time is ~0 ms, well below threshold.
        let opened = p.tick_long_press();
        assert!(!opened, "BL2579: short press must not trigger submenu");
        assert!(!p.tone_submenu_open, "BL2579: submenu must remain closed for short press");
        // End press without picking a tone variant; normal pick should still work.
        p.end_press();
        let picked = p.pick();
        assert_eq!(picked, Some("👍".to_string()), "BL2579: short press + pick returns base emoji");
    }

    /// BL2579: has_skin_tones correctly identifies emoji with and without variants.
    #[test]
    fn bl2579_has_skin_tones_detects_variants() {
        assert!(EmojiPicker::has_skin_tones("👍"), "👍 has skin tone variants");
        assert!(EmojiPicker::has_skin_tones("👋"), "👋 has skin tone variants");
        assert!(!EmojiPicker::has_skin_tones("😀"), "😀 has no skin tone variants");
        assert!(!EmojiPicker::has_skin_tones("❤️"), "❤️ has no skin tone variants");
    }
}
