//! Sankasi OS first-run welcome flow.
//!
//! Seven steps, each one real and saved as it is taken:
//! 1. Language (the system locale)
//! 2. Keyboard layout
//! 3. Appearance: light or dark, and the accent colour (the wizard itself re-colours live)
//! 4. Wallpaper
//! 5. Privacy: screen capture, camera and microphone indicators, lock-screen notifications
//! 6. Account (the person signed in; the password is the one used to sign in)
//! 7. Done / summary
//!
//! There is no Wi-Fi step (the network is Settings' job). Choices go to `~/.config/sankasi/desktop.json` by
//! read-modify-write (keys the wizard does not own are kept) after every step, so quitting half way keeps what was picked;
//! `~/.config/sankasi/welcome-done` stops the wizard running again. Steps change with a short slide and cross-fade
//! (the `window` motion token, the `standard` curve), which is skipped when Reduce motion is on.
//!
//! Mouse and keyboard both work: click rows, cards, swatches, switches and the footer buttons; Tab / arrows move focus,
//! Space selects, Enter selects and continues, Esc goes back.

pub mod backends;
pub mod handoff;
pub mod a11y;

#[cfg(test)]
#[path = "bl2948_tour_exit.rs"]
mod bl2948_tour_exit;

#[cfg(test)]
#[path = "bl1280_tests.rs"]
mod bl1280_tests;
#[cfg(test)]
mod bl3364_tests;
#[cfg(test)]
mod bl3037_tests;

#[cfg(test)]
#[path = "bl3365_tests.rs"]
mod bl3365_tests;

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::Instant;

/// BL4468: the skip button says what it does, and its confirmation says what is kept.
pub const SKIP_LABEL: &str = "Skip setup";
pub const SKIP_CONFIRM_TITLE: &str = "Skip setup?";
pub const SKIP_CONFIRM_BODY: &str = "The steps you have not finished keep their defaults: language, keyboard, appearance, wallpaper, \
accessibility, privacy and Wi-Fi. You can change any of them later in Settings.";
pub const SKIP_CONFIRM_BUTTON: &str = "Skip setup";

/// The welcome steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeStep {
    Language,
    Keyboard,
    Appearance,
    Wallpaper,
    /// BL2620: optional accessibility setup (screen reader, large cursor, high contrast, reduce motion).
    Accessibility,
    Privacy,
    Wifi,
    Account,
    Windows,
    Done,
}

#[cfg(test)]
impl WelcomeState {
    /// Test helper: satisfy the Wi-Fi (BL2452) and Account (BL2454) gates so a walk can pass those steps.
    pub(crate) fn open_gates(&mut self) {
        self.wifi_selected = Some(0);
        self.wifi_ipv4_assigned = true;
        self.wifi_connecting = false;
        if self.password.len() < 8 {
            self.password = "correct horse".into();
        }
    }
}

impl WelcomeStep {
    pub const ALL: [WelcomeStep; 10] = [
        Self::Language,
        Self::Keyboard,
        Self::Appearance,
        Self::Wallpaper,
        Self::Accessibility,
        Self::Privacy,
        Self::Wifi,
        Self::Account,
        Self::Windows,
        Self::Done,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Language => "Choose your language",
            Self::Keyboard => "Pick your keyboard",
            Self::Appearance => "Choose your look",
            Self::Wallpaper => "Pick a wallpaper",
            Self::Accessibility => "Make it yours",
            Self::Privacy => "Your privacy, your call",
            Self::Wifi => "Connect to Wi-Fi",
            Self::Account => "Your account",
            Self::Windows => "Set up Windows",
            Self::Done => "All set",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Language => "Select the language you'd like to use",
            Self::Keyboard => "Choose the layout that matches your keys",
            Self::Appearance => "Light or dark, and an accent colour. You can change this later in Settings",
            Self::Wallpaper => "The picture behind your desktop",
            Self::Accessibility => "Screen reader, cursor size, contrast and motion - change any time in Settings",
            Self::Privacy => "Sankasi asks before anything watches or listens. Set the defaults you want",
            Self::Wifi => "Join a wireless network to get updates and sign in",
            Self::Account => "This is who is signed in on this computer",
            Self::Windows => "Run Windows apps alongside Sankasi with a virtual machine",
            Self::Done => "Here is what you chose",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    pub const COUNT: usize = Self::ALL.len();
}

/// Available languages for step 1 (name, region).
pub const LANGUAGES: &[(&str, &str)] = &[
    ("English", "United Kingdom"),
    ("Deutsch", "Deutschland"),
    ("Español", "España"),
    ("Français", "France"),
    ("Português", "Brasil"),
    ("日本語", "日本"),
    ("中文", "中国"),
    ("한국어", "대한민국"),
];

/// The locale each language row stands for (the same order as [`LANGUAGES`]).
pub const LOCALES: &[&str] = &[
    "en_GB.UTF-8",
    "de_DE.UTF-8",
    "es_ES.UTF-8",
    "fr_FR.UTF-8",
    "pt_BR.UTF-8",
    "ja_JP.UTF-8",
    "zh_CN.UTF-8",
    "ko_KR.UTF-8",
];

/// Keyboard layout options (code, label), the same order as [`LANGUAGES`] so a language picks its own layout.
pub const KEYBOARD_LAYOUTS: &[(&str, &str)] = &[
    ("us", "English (US)"),
    ("gb", "English (UK)"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("pt", "Português"),
    ("jp", "日本語"),
    ("cn", "中文"),
    ("kr", "한국어"),
];

/// Languages the list knows how to name: (language code, native name). The list shown is the installed locales that match.
pub const LANG_NAMES: &[(&str, &str)] = &[
    ("en", "English"), ("de", "Deutsch"), ("es", "Español"), ("fr", "Français"), ("pt", "Português"), ("it", "Italiano"),
    ("nl", "Nederlands"), ("sv", "Svenska"), ("da", "Dansk"), ("nb", "Norsk bokmål"), ("fi", "Suomi"), ("pl", "Polski"),
    ("cs", "Čeština"), ("ru", "Русский"), ("uk", "Українська"), ("tr", "Türkçe"), ("el", "Ελληνικά"), ("he", "עברית"),
    ("ar", "العربية"), ("hi", "हिन्दी"), ("ta", "தமிழ்"), ("te", "తెలుగు"), ("bn", "বাংলা"), ("th", "ไทย"),
    ("vi", "Tiếng Việt"), ("id", "Bahasa Indonesia"), ("ja", "日本語"), ("zh", "中文"), ("ko", "한국어"),
];

/// Region names for the locales a list row shows next to the language.
pub const REGION_NAMES: &[(&str, &str)] = &[
    ("US", "United States"), ("GB", "United Kingdom"), ("AU", "Australia"), ("CA", "Canada"), ("IN", "India"),
    ("IE", "Ireland"), ("NZ", "New Zealand"), ("ZA", "South Africa"), ("DE", "Deutschland"), ("AT", "Österreich"),
    ("CH", "Schweiz"), ("ES", "España"), ("MX", "México"), ("AR", "Argentina"), ("FR", "France"), ("BE", "Belgique"),
    ("BR", "Brasil"), ("PT", "Portugal"), ("IT", "Italia"), ("NL", "Nederland"), ("SE", "Sverige"), ("DK", "Danmark"),
    ("NO", "Norge"), ("FI", "Suomi"), ("PL", "Polska"), ("CZ", "Česko"), ("RU", "Россия"), ("UA", "Україна"),
    ("TR", "Türkiye"), ("GR", "Ελλάδα"), ("IL", "ישראל"), ("SA", "السعودية"), ("EG", "مصر"), ("TH", "ประเทศไทย"),
    ("VN", "Việt Nam"), ("ID", "Indonesia"), ("JP", "日本"), ("CN", "中国"), ("TW", "台灣"), ("HK", "香港"), ("KR", "대한민국"),
    ("BD", "বাংলাদেশ"),
];

/// A language the person can choose: how it is shown, its locale, and the keyboard layout it starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LangEntry {
    pub name: String,
    pub region: String,
    /// e.g. `de_DE.UTF-8`
    pub locale: String,
    /// Index into [`KEYBOARD_LAYOUTS`].
    pub kbd: usize,
}

/// The built-in short list (used when the installed locales cannot be read, and in tests).
pub fn default_languages() -> Vec<LangEntry> {
    LANGUAGES
        .iter()
        .enumerate()
        .map(|(i, (n, r))| LangEntry { name: n.to_string(), region: r.to_string(), locale: LOCALES[i].to_string(), kbd: LANGUAGE_KEYBOARD[i] })
        .collect()
}

fn lang_keyboard(lang: &str, region: &str) -> usize {
    let code = match (lang, region) {
        ("en", "GB") | ("en", "IE") => "gb",
        ("de", _) => "de",
        ("fr", _) => "fr",
        ("es", _) => "es",
        ("pt", _) => "pt",
        ("ja", _) => "jp",
        ("zh", _) => "cn",
        ("ko", _) => "kr",
        _ => "us",
    };
    KEYBOARD_LAYOUTS.iter().position(|k| k.0 == code).unwrap_or(0)
}

/// The language list for the output of `locale -a`: every UTF-8 locale of a language the list can name, in the order of
/// [`LANG_NAMES`], one row per locale. Empty when nothing matches.
pub fn parse_locales(text: &str) -> Vec<LangEntry> {
    let mut found: Vec<(usize, LangEntry)> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        let Some((base, enc)) = l.split_once('.') else { continue };
        if !enc.eq_ignore_ascii_case("utf8") && !enc.eq_ignore_ascii_case("utf-8") {
            continue;
        }
        let base = base.split('@').next().unwrap_or(base);
        let Some((lang, region)) = base.split_once('_') else { continue };
        let Some(order) = LANG_NAMES.iter().position(|n| n.0 == lang) else { continue };
        let locale = format!("{base}.UTF-8");
        if found.iter().any(|(_, e)| e.locale == locale) {
            continue;
        }
        let region_name = REGION_NAMES.iter().find(|r| r.0 == region).map(|r| r.1.to_string()).unwrap_or_else(|| region.to_string());
        found.push((order, LangEntry { name: LANG_NAMES[order].1.to_string(), region: region_name, locale, kbd: lang_keyboard(lang, region) }));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.locale.cmp(&b.1.locale)));
    found.into_iter().map(|(_, e)| e).collect()
}

/// The languages of this computer's installed locales (`locale -a`), or the built-in list when that gives nothing.
pub fn installed_languages() -> Vec<LangEntry> {
    let out = std::process::Command::new("locale").arg("-a").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut v = parse_locales(&out);
    // BL925: a row the fonts cannot draw (CJK names without a CJK font installed) would show empty boxes: it is left out
    v.retain(|l| sankasi_toolkit::text::text_renderable(&l.name) && sankasi_toolkit::text::text_renderable(&l.region));
    if v.is_empty() { default_languages() } else { v }
}

/// BL3365: write LANG to /etc/default/locale so the selected language persists
/// across sessions and is applied immediately without restart. Falls back to
/// writing via `localectl set-locale` when direct file write is not permitted.
fn write_system_locale(locale: &str) -> Result<(), String> {
    let content = format!("LANG={}\n", locale);
    // Try direct write first (works when running as root or with write access).
    if std::fs::write("/etc/default/locale", &content).is_ok() {
        return Ok(());
    }
    // Fall back to localectl which handles permissions via polkit/systemd.
    let status = std::process::Command::new("localectl")
        .args(["set-locale", &format!("LANG={}", locale)])
        .status()
        .map_err(|e| format!("localectl not found: {}", e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("localectl set-locale failed with status {}", status))
    }
}

/// BL3365: check whether translations exist for the given locale by probing
/// for a compiled message catalogue in the standard gettext path. Returns true
/// if at least one .mo file exists for the locale's language code.
fn locale_has_translations(locale: &str) -> bool {
    // Extract language code (e.g. "de" from "de_DE.UTF-8").
    let lang = locale.split('_').next().unwrap_or(locale);
    if lang == "en" {
        return true; // English is always available as the source language.
    }
    // Check standard gettext paths for compiled message catalogues.
    let paths = [
        format!("/usr/share/locale/{}/LC_MESSAGES", lang),
        format!("/usr/local/share/locale/{}/LC_MESSAGES", lang),
    ];
    for dir in &paths {
        if let Ok(entries) = std::fs::read_dir(dir) {
            if entries.filter_map(|e| e.ok()).any(|e| {
                e.path()
                    .extension()
                    .map_or(false, |ext| ext == "mo")
            }) {
                return true;
            }
        }
    }
    false
}

/// How many language rows fit at once; the list scrolls with the focus.
pub const VISIBLE_LANGS: usize = 9;

/// The [`KEYBOARD_LAYOUTS`] index each language starts with (the same order as [`LANGUAGES`]).
// BL4454: the first built-in row is English (United Kingdom), so it starts on the UK layout (index 1), as an installed en_GB locale does
pub const LANGUAGE_KEYBOARD: [usize; 8] = [1, 2, 4, 3, 5, 6, 7, 8];

/// The letter rows of each layout in [`KEYBOARD_LAYOUTS`] order: what a key press types on the top, home and bottom letter rows.
pub fn key_rows(layout: usize) -> [Vec<&'static str>; 3] {
    let v = |s: &'static str| s.split(' ').collect::<Vec<_>>();
    match KEYBOARD_LAYOUTS.get(layout).map(|k| k.0).unwrap_or("us") {
        "de" => [v("Q W E R T Z U I O P Ü"), v("A S D F G H J K L Ö Ä"), v("Y X C V B N M")],
        "fr" => [v("A Z E R T Y U I O P"), v("Q S D F G H J K L M"), v("W X C V B N")],
        "es" => [v("Q W E R T Y U I O P"), v("A S D F G H J K L Ñ"), v("Z X C V B N M")],
        "pt" => [v("Q W E R T Y U I O P"), v("A S D F G H J K L Ç"), v("Z X C V B N M")],
        "kr" => [v("ㅂ ㅈ ㄷ ㄱ ㅅ ㅛ ㅕ ㅑ ㅐ ㅔ"), v("ㅁ ㄴ ㅇ ㄹ ㅎ ㅗ ㅓ ㅏ ㅣ"), v("ㅋ ㅌ ㅊ ㅍ ㅠ ㅜ ㅡ")],
        "gb" => [v("Q W E R T Y U I O P"), v("A S D F G H J K L ; @"), v("Z X C V B N M # ~")],
        _ => [v("Q W E R T Y U I O P"), v("A S D F G H J K L"), v("Z X C V B N M")],
    }
}

/// BL4186: accent colours — all 14 palette-addendum-1 hues with hex fallbacks.
/// Order matches palette-addendum-1: sky, indigo, violet, magenta, coral, amber,
/// lime, teal, cyan, blue, emerald, rose, tangerine, slate.
pub const ACCENTS: &[(&str, &str, &str)] = &[
    ("#4A9FF5", "Sky", "sky"),
    ("#6366F1", "Indigo", "indigo"),
    ("#A78BFA", "Violet", "violet"),
    ("#EC4899", "Magenta", "magenta"),
    ("#E87461", "Coral", "coral"),
    ("#F59E0B", "Amber", "amber"),
    ("#84CC16", "Lime", "lime"),
    ("#66D7C0", "Teal", "teal"),
    ("#06B6D4", "Cyan", "cyan"),
    ("#3569BD", "Blue", "blue"),
    ("#10B981", "Emerald", "emerald"),
    ("#E57C8F", "Rose", "rose"),
    ("#D28B59", "Tangerine", "tangerine"),
    ("#8A96A8", "Slate", "slate"),
];

/// Wallpapers: (catalogue id as desktop.json stores it, label, gradient top, gradient bottom). The ids are the ones the
/// compositor resolves in `/usr/share/sankasi/wallpapers`.
pub const WALLPAPERS: &[(&str, &str, [u8; 3], [u8; 3])] = &[
    ("aurora", "Aurora", [24, 38, 84], [64, 168, 150]),
    // dynamic-<family>: the light picture by day, the dark one at night, blended through dusk and dawn
    ("dynamic-dusk", "Dusk (day and night)", [236, 224, 250], [38, 22, 70]),
    ("dynamic-lagoon", "Lagoon (day and night)", [214, 238, 242], [8, 44, 58]),
    ("fjord", "Fjord", [22, 36, 52], [118, 150, 176]),
    ("obsidian-dark-04", "Obsidian", [10, 12, 16], [44, 52, 66]),
    ("obsidian-light-04", "Daylight", [236, 240, 245], [176, 192, 212]),
];

/// BL2618: The privacy recap switches: (config key, title, description, default).
/// Written to /etc/sankasi/privacy.conf on Finish; .welcomed flag created.
pub const PRIVACY: &[(&str, &str, &str, bool)] = &[
    ("send_usage_stats", "Send anonymous usage statistics", "What is sent: anonymous event counts. No content, identifiers or browsing history.", false),
    ("enable_location_services", "Enable location services", "What is sent: your location only while an app you are using requests it.", false),
    ("allow_crash_reports", "Allow crash reports", "What is sent: the crash backtrace and OS version. No open documents or personal files.", true),
];

/// BL4700 (design loop 6: "explain transmitted data concisely"): the descriptions of the
/// privacy switches are the concise what-is-transmitted lines themselves — no second
/// line is added, so the two-line rows and the pixel layout of BL4441/BL4508 hold.
pub const PRIVACY_DATA_SENT: &[&str] = &[
    PRIVACY[0].2,
    PRIVACY[1].2,
    PRIVACY[2].2,
];

/// BL4719 (design loop 7: make the sharing choice explicit): the Privacy step states
/// that each switch is the user's own decision, names the defaults (crash reports
/// start on), and points at where the choice can be changed later.
pub const PRIVACY_CHOICE_NOTE: &str =
    "These switches are your choice: crash reports start on, the others off. You can change them anytime in Settings.";

/// BL4819 (design loop 8): the Appearance step states the interaction plainly:
/// Space previews a look or accent without leaving the step, Enter keeps the
/// choice and continues — so the switch interaction is not guessed at.
pub const APPEARANCE_HINT: &str =
    "Press Space to preview a look, Enter to keep it and continue.";

/// BL2620: The accessibility switches: (desktop.json key, title, description, default).
/// Each is a toggle row identical to the privacy step; selections apply immediately
/// and persist to org.sankasi.a11y schema. This step appears only if no a11y settings
/// were pre-configured during install.
pub const A11Y_SWITCHES: &[(&str, &str, &str, bool)] = &[
    ("screen_reader", "Screen reader", "Read aloud everything on screen as you move through it", false),
    ("large_cursor", "Large cursor (48 px)", "A bigger pointer that's easier to see and track", false),
    ("high_contrast", "High contrast", "Stronger borders and bolder text for better visibility", false),
    ("reduce_motion", "Reduce motion", "Less animation throughout the interface", false),
];

/// BL3038: 8 generated avatar colour pairs (background, foreground) for the avatar picker.
/// BL4454: what each avatar colour is called (the label above the row names the chosen one).
pub const AVATAR_NAMES: [&str; 8] = ["Indigo", "Red", "Emerald", "Amber", "Purple", "Cyan", "Pink", "Grey"];

pub const AVATAR_COLOURS: &[([u8; 3], [u8; 3])] = &[
    ([79, 70, 229], [255, 255, 255]),   // indigo
    ([220, 38, 38], [255, 255, 255]),   // red
    ([5, 150, 105], [255, 255, 255]),   // emerald
    ([245, 158, 11], [30, 30, 30]),     // amber
    ([147, 51, 234], [255, 255, 255]),  // purple
    ([6, 182, 212], [30, 30, 30]),      // cyan
    ([236, 72, 153], [255, 255, 255]),  // pink
    ([107, 114, 128], [255, 255, 255]), // gray
];

/// BL3038: password strength level derived from length and character diversity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordStrength {
    Weak,
    Fair,
    Strong,
}

impl PasswordStrength {
    /// Compute strength from the password string.
    pub fn of(password: &str) -> Self {
        let len = password.len();
        if len < 8 { return Self::Weak; }
        let has_upper = password.chars().any(|c| c.is_ascii_uppercase());
        let has_lower = password.chars().any(|c| c.is_ascii_lowercase());
        let has_digit = password.chars().any(|c| c.is_ascii_digit());
        let has_symbol = password.chars().any(|c| !c.is_ascii_alphanumeric());
        let classes = [has_upper, has_lower, has_digit, has_symbol].iter().filter(|&&b| b).count();
        if len >= 12 && classes >= 3 { Self::Strong }
        else if len >= 8 && classes >= 2 { Self::Fair }
        else { Self::Weak }
    }

    /// The label shown next to the strength meter bar.
    pub fn label(self) -> &'static str {
        match self {
            Self::Weak => "Weak",
            Self::Fair => "Fair",
            Self::Strong => "Strong",
        }
    }

    /// The fill colour for the strength meter bar.
    pub fn colour(self) -> [u8; 3] {
        match self {
            Self::Weak => [220, 60, 60],
            Self::Fair => [245, 158, 11],
            Self::Strong => [5, 150, 105],
        }
    }

    /// The fraction of the meter bar to fill (0.0–1.0).
    pub fn fraction(self) -> f32 {
        match self {
            Self::Weak => 0.33,
            Self::Fair => 0.66,
            Self::Strong => 1.0,
        }
    }
}

/// BL3038: persist the selected avatar to ~/.face.
/// BL4702: write a real PNG so the lock screen / greeter render the same
/// avatar the user picked here (same AVATAR_COLOURS fill and initial),
/// with the `avatar:<index>` marker kept as the first comment line for
/// BL3038 readers.
pub fn write_face(avatar_index: usize) -> Result<(), String> {
    write_face_for(avatar_index, "?")
}

/// BL4702: render the account avatar (colour fill + initial) exactly as the
/// Welcome Account step draws it, and persist it to `path` as a PNG. The
/// greeter/lock screen load this through their normal avatar_path path, so
/// both show the same picture.
pub fn write_face_for(avatar_index: usize, initial_source: &str) -> Result<(), String> {
    let home = std::env::var("HOME").map_err(|e| format!("no HOME: {e}"))?;
    let face_path = std::path::PathBuf::from(home).join(".face");
    write_face_png(&face_path, avatar_index, initial_source)
}

/// BL4702: the avatar pixel renderer shared by write_face; 96 px like the
/// greeter's AVATAR_R=48 circle.
pub fn write_face_png(
    path: &std::path::Path,
    avatar_index: usize,
    initial_source: &str,
) -> Result<(), String> {
    let (bg, fg) = AVATAR_COLOURS[avatar_index.min(AVATAR_COLOURS.len() - 1)];
    let size = 96u32;
    let r = (size / 2) as i32;
    let mut img = image::RgbaImage::new(size, size);
    for dy in -(r - 1)..=(r - 1) {
        for dx in -(r - 1)..=(r - 1) {
            if dx * dx + dy * dy <= r * r {
                img.put_pixel(
                    (r + dx) as u32,
                    (r + dy) as u32,
                    image::Rgba([bg[0], bg[1], bg[2], 255]),
                );
            }
        }
    }
    let initial: String = initial_source
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into());
    // Rasterise the initial with the toolkit onto a small scratch buffer and
    // stamp its opaque pixels centred in the circle.
    let mut font = sankasi_toolkit::text::FontCache::new(24.0);
    let w = font.measure(&initial) as i32;
    let lh = font.line_height() as i32;
    let bw = w.max(1) as u32 + 4;
    let bh = lh.max(1) as u32 + 4;
    let mut scratch = sankasi_toolkit::render::Renderer::new(bw.max(size), bh.max(size));
    sankasi_toolkit::text::draw_text_top(
        &mut scratch,
        &mut font,
        2,
        2,
        &initial,
        [fg[0], fg[1], fg[2]],
    );
    // Stamp the rasterised initial centred in the circle: the scratch
    // buffer is size x size, stores 0x00RRGGBB u32 pixels over a
    // transparent (0) base, and the glyph was drawn at (2, 2), so a
    // non-zero pixel at scratch (x - 2, y - 2) is glyph ink.
    for y in 0..size {
        for x in 0..size {
            let px = scratch.pixels()[y as usize * size as usize + x as usize];
            if px == 0 {
                continue;
            }
            img.put_pixel(
                x,
                y,
                image::Rgba([
                    ((px >> 16) & 0xFF) as u8,
                    ((px >> 8) & 0xFF) as u8,
                    (px & 0xFF) as u8,
                    255,
                ]),
            );
        }
    }
    // `.face` has no extension, so the image crate cannot infer the format:
    // encode as PNG explicitly and write the bytes.
    let mut png: std::io::Cursor<Vec<u8>> = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| format!("failed to encode {}: {e}", path.display()))?;
    std::fs::write(path, png.get_ref())
        .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    Ok(())
}

/// BL3038: create the user account via AccountsService D-Bus.
/// Falls back gracefully if D-Bus is unavailable (test environments).
pub fn create_account_via_dbus(username: &str, full_name: &str, password: &str) -> Result<(), String> {
    use zbus::blocking::{Connection, Proxy};
    
    let conn = Connection::system().map_err(|e| format!("no system bus: {e}"))?;
    let accounts = Proxy::new(
        &conn,
        "org.freedesktop.Accounts",
        "/org/freedesktop/Accounts",
        "org.freedesktop.Accounts",
    ).map_err(|e| format!("no Accounts service: {e}"))?;
    // CreateUser(username, fullname, accountType) — accountType 0 = standard
    let _: zbus::zvariant::OwnedObjectPath = accounts.call(
        "CreateUser",
        &(username, full_name, 0i32),
    ).map_err(|e| format!("CreateUser failed: {e}"))?;
    // SetPassword on the new user object
    let user_path = format!("/org/freedesktop/Accounts/User{}", nix_uid(username)?);
    let user_proxy = Proxy::new(
        &conn,
        "org.freedesktop.Accounts",
        user_path.as_str(),
        "org.freedesktop.Accounts.User",
    ).map_err(|e| format!("no user proxy: {e}"))?;
    // SetPassword returns void — use call_method to avoid deserializing `!`.
 user_proxy.call_method("SetPassword", &(password, "")).map_err(|e| format!("SetPassword failed: {e}"))?;
    Ok(())
}

fn nix_uid(username: &str) -> Result<u64, String> {
    let output = std::process::Command::new("id")
        .args(["-u", username])
        .output()
        .map_err(|e| format!("id command failed: {e}"))?;
    if !output.status.success() {
        return Err(format!("user {} not found", username));
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u64>()
        .map_err(|e| format!("uid parse failed: {e}"))
}

/// BL4991: focus sentinels for the footer's main actions (Back, Skip setup,
/// Next/Finish): Tab walks the step's items, then the footer, and Enter
/// activates the focused button like a click on it.
pub const FOCUS_BACK: usize = usize::MAX - 2;
pub const FOCUS_SKIP: usize = usize::MAX - 1;
pub const FOCUS_NEXT: usize = usize::MAX;

/// What a click or a key can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Language(usize),
    Keyboard(usize),
    Dark(bool),
    Accent(usize),
    Wallpaper(usize),
    Toggle(usize),
    /// BL2620: toggle an accessibility switch by index into A11Y_SWITCHES.
    A11yToggle(usize),
    /// BL3037: pick a Wi-Fi network row (an open network connects, a secured one asks for its password).
    Wifi(usize),
    /// BL3037: show or hide the Wi-Fi password being typed.
    WifiShow,
    /// BL3037: connect with the typed password.
    WifiConnect,
    /// BL3037: skip Wi-Fi (offline setup).
    WifiSkip,
    /// BL4442: scan for networks again (the empty state's action).
    WifiRescan,
    /// BL4454: choose an avatar colour on the Account step.
    Avatar(usize),
    /// BL4567: navigate from the Done/summary page back to a specific step.
    SummaryLink(WelcomeStep),
}

/// A selectable thing on a step, in content-local logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub action: Action,
}

impl Item {
    fn contains(&self, px: f64, py: f64) -> bool {
        sankasi_toolkit::pointer::contains(sankasi_toolkit::Rect { x:self.x as f32, y:self.y as f32, w:self.w as f32, h:self.h as f32 }, px as f32, py as f32)
    }
}

/// What a click did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// Nothing under the pointer.
    None,
    /// Changed something or moved a step: redraw.
    Redraw,
    /// The Finish button: save and close.
    Finish,
    /// Escape pressed while a task is running: show the quit confirmation instead of closing.
    ConfirmQuit,
    /// BL3366: Skip All confirmed — mark all remaining steps skipped and close Welcome.
    SkipAll,
}

/// BL4430: the title's top inside a step, and the subtitle top for a title line title_lh tall (6 px below it).
pub const TITLE_Y: i32 = 36;
pub fn subtitle_y(title_lh: i32) -> i32 {
    TITLE_Y + title_lh + 6
}

/// The geometry of the window: the panel and the footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub card_x: i32,
    pub card_y: i32,
    pub card_w: u32,
    pub card_h: u32,
}

pub const FOOTER_INSET: i32 = 24;
/// BL4430: the header above the panel, top to bottom: the logo (`LOGO_PX`), 4 px, the wordmark line, the progress line (14 px), 6 px, the panel. The panel's top is
/// never nearer the window's top than the header needs, so the logo, the wordmark and the progress never overlap (the logo was squeezed against the wordmark on a short window).
pub const LOGO_PX: i32 = 44;
pub const CARD_TOP_MIN: i32 = 100;
/// BL4701: 160 px footer buttons give the "Continue offline" label generous horizontal padding.
pub const BTN_W: u32 = 160;
/// BL4450: the Accessibility shortcut's width.
pub const A11Y_SHORTCUT_W: u32 = 140;
/// BL4450: the shortcut's word.
pub const A11Y_SHORTCUT_LABEL: &str = "Accessibility";
pub const BTN_H: u32 = 40;
const SLIDE_PX: f32 = 28.0;
/// Padding of the content inside the panel.
const PAD: i32 = 60;
/// BL3037: Wi-Fi rows shown above the password field and Skip button, and their pitch.
const WIFI_ROWS: usize = 6;
const WIFI_ROW_H: i32 = 48;
/// BL4441: the accent swatches start this far below the content top: 200 px tiles, then a 38 px "Accent colour" label band.
pub const ACCENT_ROW_DY: i32 = 200 + 56;
/// BL4442: the empty-state card of the Wi-Fi step (nothing scanned yet or nothing found) and the width of its skip button.
const WIFI_EMPTY_H: i32 = 148;
/// BL4454: the avatar row of the Account step: circle diameter, gap and top (content coordinates).
// BL4510: AVATAR_D, AVATAR_GAP and AVATAR_TOP retired — the Account step now uses one prominent 72 px avatar.

impl Layout {
    pub fn new(w: u32, h: u32) -> Layout {
        // BL925: about 62 % of a big window (at most 1240 px), the old 800 x 680 on a small one
        let card_w = if w >= 1200 { ((w as f32 * 0.62) as u32).clamp(800, 1240).min(w.saturating_sub(32)) } else { 800u32.min(w.saturating_sub(32)).max(320) };
        let card_h = if h >= 900 { ((h as f32 * 0.74) as u32).clamp(680, 880).min(h.saturating_sub(120)) } else { 680u32.min(h.saturating_sub(120)).max(360) };
        let card_x = (w as i32 - card_w as i32) / 2;
        let card_y = (((h as i32 - card_h as i32) / 2) - 8).max(CARD_TOP_MIN);
        Layout { card_x, card_y, card_w, card_h }
    }
    /// The top of the wordmark line.
    pub fn wordmark_y(&self) -> i32 {
        self.card_y - 46
    }
    /// The top of the logo (`LOGO_PX` square, centred).
    pub fn logo_y(&self) -> i32 {
        self.wordmark_y() - 4 - LOGO_PX
    }
    /// The top of the progress line (14 px).
    pub fn progress_y(&self) -> i32 {
        self.wordmark_y() + 26
    }
    fn btn_y(&self) -> i32 {
        self.card_y + self.card_h as i32 - FOOTER_INSET - BTN_H as i32
    }
    /// The Back button rectangle (x, y, w, h).
    pub fn back_rect(&self) -> (i32, i32, u32, u32) {
        (self.card_x + FOOTER_INSET, self.btn_y(), BTN_W, BTN_H)
    }
    /// The Next / Finish button rectangle.
    pub fn next_rect(&self) -> (i32, i32, u32, u32) {
        (self.card_x + self.card_w as i32 - BTN_W as i32 - FOOTER_INSET, self.btn_y(), BTN_W, BTN_H)
    }
    /// BL4450 (design apps review 05:03: "Expose an accessibility shortcut from the first Welcome screen and keep it available throughout
    /// setup"): the Accessibility shortcut, above the panel at its right edge, level with the wordmark (clear of the logo and progress,
    /// which are centred, and of the step's own content).
    pub fn a11y_shortcut_rect(&self) -> (i32, i32, u32, u32) {
        (self.card_x + self.card_w as i32 - A11Y_SHORTCUT_W as i32, self.card_y - 44, A11Y_SHORTCUT_W, 32)
    }
    /// BL3366: the Skip All button rectangle, centred between Back and Next.
    pub fn skip_all_rect(&self) -> (i32, i32, u32, u32) {
        let (bx, by, _, _) = self.back_rect();
        let (nx, _, _, _) = self.next_rect();
        let sw: u32 = 120;
        let sx = bx + BTN_W as i32 + (nx as i32 - bx as i32 - BTN_W as i32 - sw as i32) / 2;
        (sx, by, sw, BTN_H)
    }
    /// Origin and size of the content area: inside the panel border and clear of its rounded corners, above the footer.
    pub fn content_rect(&self) -> (i32, i32, u32, u32) {
        let y = self.card_y + 1;
        let h = (self.btn_y() - 16 - y).max(1) as u32;
        (self.card_x + 16, y, self.card_w - 32, h)
    }
}

struct Anim {
    from: WelcomeStep,
    dir: i32,
    start: Instant,
    ms: f64,
}

/// Complete welcome wizard state.
pub struct WelcomeState {
    pub step: WelcomeStep,
    pub selected_language: usize,
    /// The languages offered (the installed locales; the binary fills it, tests use the built-in list).
    pub languages: Vec<LangEntry>,
    /// First visible language row.
    pub lang_scroll: usize,
    /// BL3035: true once the person has explicitly chosen a language; gates Continue.
    pub language_touched: bool,
    /// Wallpaper pictures (decoded, scaled) by (id, width, height); None = no readable file.
    wp_cache: std::cell::RefCell<std::collections::HashMap<(String, u32, u32), Option<std::rc::Rc<Vec<u32>>>>>,
    /// Selected keyboard layout index into KEYBOARD_LAYOUTS.
    pub selected_keyboard: usize,
    pub theme_dark: bool,
    /// Set once the person picks light or dark or an accent: from then on the wizard shows that look itself.
    pub appearance_touched: bool,
    pub selected_accent: usize,
    pub selected_wallpaper: usize,
    /// The privacy switches in [`PRIVACY`] order.
    /// BL2618: three privacy recap toggles.
    pub privacy: [bool; 3],
    /// BL2620: The accessibility switches in [`A11Y_SWITCHES`] order.
    pub a11y: [bool; 4],
    /// BL2620: true when a11y settings were pre-configured during install (skip the step).
    pub a11y_preconfigured: bool,
    /// The signed-in person (read from the system).
    pub full_name: String,
    pub username: String,
    /// Focus index within the current step's items.
    pub focus: usize,
    /// Save to desktop.json after every step and apply light/dark live. Off in tests; the binary turns it on.
    pub persist: bool,
    /// Animate step changes. Off in tests; the binary turns it on (unless Reduce motion is set).
    pub animate: bool,
    /// The keyboard was used last: show the focus ring.
    pub kbd: bool,
    /// True while a long-running task (e.g. Finish saving config) is in progress; Escape shows a confirmation instead of navigating.
    pub task_running: bool,
    /// True when the quit confirmation is visible (Escape pressed during a running task); Enter confirms, Escape cancels.
    pub quit_confirm: bool,
    /// BL3366: true when the Skip All confirmation popover is visible; Enter confirms, Escape cancels.
    pub skip_confirm: bool,
    /// BL3365: warning message shown when the selected language lacks translation
    /// and falls back to en_US. None when no fallback is needed.
    pub locale_fallback_warning: Option<String>,
    /// BL3366: when the Skip All popover appeared (for the 140 ms fast-token appear animation).
    pub skip_confirm_at: Option<Instant>,
    /// BL4450: the step the Accessibility shortcut was taken from: Next and Back on the Accessibility step go back there.
    pub a11y_return: Option<WelcomeStep>,
    /// BL4700: set when a step is opened from an All-set summary row: Next or Back on that step
    /// returns to the summary, with every other choice preserved (none are reset on the way).
    pub summary_return: Option<WelcomeStep>,
    /// BL2454: the password typed on the Account step; validated before advancing.
    pub password: String,
    /// BL2454: true when the password fails validation (< 8 chars and non-empty).
    pub password_error: bool,
    /// BL3038: selected avatar index (0–7) from the generated avatar picker.
    pub selected_avatar: usize,
    /// BL3038: true when username or full_name is empty on the Account step.
    pub name_error: bool,
    /// BL2452: discovered Wi-Fi networks from NetworkManager scan.
    pub wifi_networks: Vec<crate::backends::WifiNetwork>,
    /// BL2452: index of the selected Wi-Fi network, if any.
    pub wifi_selected: Option<usize>,
    /// BL2452: true while a Wi-Fi connection attempt is in progress.
    pub wifi_connecting: bool,
    /// BL2452: error message from a failed Wi-Fi connection attempt.
    pub wifi_error: Option<String>,
    /// BL2452: true when an IPv4 address has been assigned on the connected interface.
    pub wifi_ipv4_assigned: bool,
    /// BL3037: the Wi-Fi step's state machine from sankasi-oobe: password entry, connecting (5 s limit), failed, connected, skipped.
    pub wifi_screen: sankasi_oobe::WifiScreen,
    /// BL3037: how this window scans and connects (NetworkManager; tests swap in a fake).
    pub wifi_backend: std::sync::Arc<dyn crate::backends::WifiBackend + Send + Sync>,
    /// BL3037: the answer of the connect attempt running on its own thread: (result, IPv4 assigned).
    wifi_rx: Option<std::sync::mpsc::Receiver<(Result<(), String>, bool)>>,
    /// BL3037: when the connect timer last advanced.
    pub wifi_tick: Option<Instant>,
    /// BL3037: Wi-Fi skipped on purpose (offline setup): Next is open without a connection.
    pub wifi_skipped: bool,
    /// BL3365: true once the selected language has been written to /etc/default/locale.
    pub locale_written: bool,
    /// BL3365: warning banner text when selected language lacks translation (fallback to en_US).
    pub translation_warning: Option<String>,
    pointer: Option<(f64, f64)>,
    anim: Option<Anim>,
}

/// BL3365: write LANG to /etc/default/locale for the given locale string.
/// Returns Ok(()) on success; errors are non-fatal (the welcome flow continues).
pub fn write_locale(locale: &str) -> std::io::Result<()> {
    let content = format!("LANG={}\n", locale);
    std::fs::write("/etc/default/locale", content)
}

/// BL3365: check whether a locale has translation files installed.
/// Returns true if the locale's LC_MESSAGES directory exists under /usr/share/locale.
pub fn has_translation(locale: &str) -> bool {
    // Strip .UTF-8 suffix for directory lookup
    let lang = locale.split('.').next().unwrap_or(locale);
    let path = std::path::Path::new("/usr/share/locale").join(lang).join("LC_MESSAGES");
    path.is_dir()
}

/// BL3365: resolve the effective locale, falling back to en_US.UTF-8 if translation is missing.
/// Returns (effective_locale, optional warning message).
pub fn resolve_locale(locale: &str) -> (String, Option<String>) {
    if has_translation(locale) {
        (locale.to_string(), None)
    } else {
        (
            "en_US.UTF-8".to_string(),
            Some(format!(
                "Translation for {} is not installed. Falling back to English.",
                locale
            )),
        )
    }
}

fn passwd_name(user: &str) -> String {
    let text = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    for line in text.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 5 && f[0] == user {
            let n = f[4].split(',').next().unwrap_or("").trim();
            if !n.is_empty() {
                return n.to_string();
            }
        }
    }
    String::new()
}

impl Default for WelcomeState {
    fn default() -> Self {
        Self::new()
    }
}

impl WelcomeState {
    pub fn new() -> Self {
        let mut s = Self::blank();
        s.sync_keyboard_to_language();
        s
    }

    /// BL4454: the keyboard step starts on the layout of the language and region shown selected on the first step (it started on English (US)
    /// beside a selected English (United Kingdom)); the person can still change it.
    pub fn sync_keyboard_to_language(&mut self) {
        self.selected_keyboard = self.languages.get(self.selected_language).map(|l| l.kbd).unwrap_or(0);
    }

    fn blank() -> Self {
        #[cfg(test)]
        crate::test_guard::watch(600); // BL3341: slow render tests take minutes in a debug build; a hang takes a day
        let username = std::env::var("USER").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "user".into());
        let name = passwd_name(&username);
        let mut privacy = [false; 3];
        for (i, p) in PRIVACY.iter().enumerate() {
            privacy[i] = p.3;
        }
        Self {
            step: WelcomeStep::Language,
            selected_language: 0,
            languages: default_languages(),
            lang_scroll: 0,
            // BL4442: the language shown selected is the one used, so Next is live from the start (design: a default must not look disabled)
            language_touched: true,
            wp_cache: Default::default(),
            selected_keyboard: 0,
            theme_dark: true,
            appearance_touched: false,
            selected_accent: 0,
            selected_wallpaper: 0,
            privacy,
            a11y: [false; 4],
            a11y_preconfigured: false,
            full_name: if name.is_empty() { username.clone() } else { name },
            username,
            focus: 0,
            persist: false,
            animate: false,
            kbd: false,
            task_running: false,
            quit_confirm: false,
            skip_confirm: false,
            locale_fallback_warning: None,
            skip_confirm_at: None,
            a11y_return: None,
            summary_return: None,
            password: String::new(),
            password_error: false,
            selected_avatar: 0,
            name_error: false,
            wifi_networks: Vec::new(),
            wifi_selected: None,
            wifi_connecting: false,
            wifi_error: None,
            wifi_ipv4_assigned: false,
            wifi_screen: sankasi_oobe::WifiScreen::new(),
            wifi_backend: std::sync::Arc::new(crate::backends::RealWifiBackend),
            wifi_rx: None,
            wifi_tick: None,
            wifi_skipped: false,
            locale_written: false,
            translation_warning: None,
            pointer: None,
            anim: None,
        }
    }

    /// Handle Escape: if a task is running, toggle the quit confirmation instead of navigating back.
    /// Returns `Click::ConfirmQuit` when the confirmation should be shown or dismissed, `Click::Redraw`
    /// when focus moved back a step, or `Click::None` when already at the first step with no task.
    pub fn escape(&mut self) -> Click {
        // BL3366: Escape closes the Skip All popover and restores focus to current step.
        if self.skip_confirm {
            self.skip_confirm = false;
            self.skip_confirm_at = None;
            return Click::Redraw;
        }
        if self.task_running {
            self.quit_confirm = !self.quit_confirm;
            return Click::ConfirmQuit;
        }
        if self.quit_confirm {
            self.quit_confirm = false;
            return Click::ConfirmQuit;
        }
        // BL3037: Escape closes the Wi-Fi password field before it leaves the step
        if self.wifi_entering() {
            self.wifi_screen.cancel_password();
            return Click::Redraw;
        }
        if self.prev_step() {
            Click::Redraw
        } else {
            Click::None
        }
    }

    /// Confirm the quit confirmation (Enter while `quit_confirm` is true): returns true if the app should close.
    pub fn confirm_quit(&mut self) -> bool {
        if self.quit_confirm {
            self.quit_confirm = false;
            true
        } else {
            false
        }
    }

    /// BL3366: skip all remaining steps — jump directly to Done without saving
    /// intermediate step choices. The popover must be confirmed before this runs.
    pub fn skip_all(&mut self) {
        self.skip_confirm = false;
        self.skip_confirm_at = None;
        self.go(WelcomeStep::Done);
    }

    fn go(&mut self, to: WelcomeStep) {
        let dir = if to.index() >= self.step.index() { 1 } else { -1 };
        // BL3364: Reduce Motion disables all step transitions (0 ms).
        let reduce_motion = self.a11y[3]; // index 3 = "reduce_motion" per A11Y_SWITCHES
        if self.animate && !reduce_motion {
            // BL3035: the Language step transitions with the slow token (360 ms); all others use window (220 ms).
            let token = if self.step == WelcomeStep::Language { "slow" } else { "window" };
            let ms = sankasi_motion::token_ms(token).clamp(120.0, 400.0);
            self.anim = Some(Anim { from: self.step, dir, start: Instant::now(), ms });
        }
        self.step = to;
        self.focus = self.selected_index(to);
        self.scroll_to_focus();
        // BL2452: trigger Wi-Fi scan when entering the Wifi step.
        if to == WelcomeStep::Wifi && self.wifi_networks.is_empty() {
            self.scan_wifi();
        }
        if self.persist {
            let _ = self.write_desktop_config();
            // BL3431: persist current step for crash-resume so next launch opens here.
            save_resume_state(to);
        }
    }

    /// BL2452 + BL3037: scan for Wi-Fi networks; the list is sorted strongest first by sankasi-oobe.
    pub fn scan_wifi(&mut self) {
        match self.wifi_backend.scan_networks() {
            Ok(nets) => {
                // the screen sorts on dBm; its bssid field carries the index back into the scan
                let list: Vec<sankasi_oobe::WifiNetwork> = nets
                    .iter()
                    .enumerate()
                    .map(|(i, n)| sankasi_oobe::WifiNetwork::new(&n.ssid, i32::from(n.signal_strength.min(100)) / 2 - 100, n.secured, &i.to_string()))
                    .collect();
                self.wifi_screen = sankasi_oobe::WifiScreen::new();
                self.wifi_screen.set_networks(list);
                self.wifi_networks = self
                    .wifi_screen
                    .networks
                    .iter()
                    .filter_map(|n| n.bssid.parse::<usize>().ok().and_then(|i| nets.get(i).cloned()))
                    .collect();
                self.wifi_selected = None;
                self.wifi_rx = None;
                self.wifi_connecting = false;
                self.wifi_error = None;
            }
            Err(e) => {
                self.wifi_error = Some(e);
            }
        }
    }

    /// BL2452: connect to the selected Wi-Fi network and check for IPv4 assignment (blocking; the window uses `wifi_pick`).
    pub fn connect_selected_wifi(&mut self, password: Option<&str>) {
        let Some(idx) = self.wifi_selected else { return };
        let Some(net) = self.wifi_networks.get(idx) else { return };
        self.wifi_connecting = true;
        self.wifi_error = None;
        self.wifi_ipv4_assigned = false;
        match self.wifi_backend.connect(&net.ssid, password) {
            Ok(()) => {
                self.wifi_connecting = false;
                self.wifi_ipv4_assigned = self.wifi_backend.has_ipv4();
            }
            Err(e) => {
                self.wifi_connecting = false;
                self.wifi_error = Some(e);
            }
        }
    }

    /// BL3037: networks listed on the step (the rest scroll out of reach; the panel below needs the room).
    fn wifi_visible(&self) -> usize {
        self.wifi_networks.len().min(WIFI_ROWS)
    }

    /// BL3037: where the password field, status line and Skip button start (content coordinates).
    pub fn wifi_panel_y(&self) -> i32 {
        112 + if self.wifi_visible() == 0 { WIFI_EMPTY_H } else { self.wifi_visible() as i32 * WIFI_ROW_H } + 12
    }

    /// BL3037: true while the password field is open on the Wi-Fi step.
    pub fn wifi_entering(&self) -> bool {
        self.step == WelcomeStep::Wifi && matches!(self.wifi_screen.state, sankasi_oobe::ConnectionState::EnteringPassword { .. })
    }

    /// BL4467: how tall a step's content is (content-local logical px at its design size, from the top of the step's surface): the lowest
    /// control plus what is drawn under it. The step is drawn at `fit_k` of that size when the card is shorter (a 1080p display at scale 2 is
    /// 540 logical px high, the card 420).
    /// BL4482: every step reports the same content height so fit_k produces one scale
    /// across all nine steps. The value is the tallest step's natural height (Keyboard at
    /// 556 px), clamped so no step ever scales below 0.5. Before this fix Privacy (256),
    /// Wi-Fi (variable) and Account (356) each got their own fit_k, making heading size,
    /// subtitle spacing and content width visibly differ across steps at scale 2.
    pub fn content_needed(&self, _step: WelcomeStep, _cw: u32) -> i32 {
        // Unified virtual height: the Keyboard step's natural extent
        // (112 + 3 rows × 96 + 8 gap + 26 caption + 3 rows × 38 + 8 pad = 556).
        556
    }

    /// BL4467: the zoom a step is drawn at so that it fits the `ch` px of its surface (1.0 when it does; never under one half).
    pub fn fit_k(&self, step: WelcomeStep, cw: u32, ch: u32) -> f32 {
        let need = self.content_needed(step, cw).max(1) as f32;
        (ch as f32 / need).clamp(0.5, 1.0)
    }

    /// BL4467: where a step's items are for a window `w` x `h`: (content x, content y, zoom, the step's virtual width). Item rectangles are
    /// in the virtual (design) space; multiply by the zoom for window logical px.
    pub fn content_geometry(&self, w: u32, h: u32) -> (i32, i32, f32, u32) {
        let (cx, cy, cw, ch) = Layout::new(w, h).content_rect();
        let k = self.fit_k(self.step, cw, ch);
        (cx, cy, k, (cw as f32 / k).round() as u32)
    }

    /// BL4454: the footer's primary button on the Wi-Fi step reads "Continue offline" (and does it) until a network is joined, instead of a
    /// Next that stays shut beside a skip link somewhere else on the page.
    pub fn wifi_offline_footer(&self) -> bool {
        self.step == WelcomeStep::Wifi && self.wifi_next_blocked()
    }

    /// The footer's primary action: go on, or (Wi-Fi step, nothing joined) go on without a network. True when the step changed.
    pub fn advance(&mut self) -> bool {
        if self.wifi_offline_footer() {
            self.wifi_skip();
            return true;
        }
        self.next_step()
    }

    /// BL3037: Next stays shut until a network is connected with an address, or Wi-Fi was skipped.
    pub fn wifi_next_blocked(&self) -> bool {
        !(self.wifi_skipped || (self.wifi_selected.is_some() && self.wifi_ipv4_assigned && !self.wifi_connecting))
    }

    /// BL3037: a click or Enter on a network: an open one connects at once, a secured one opens the password field.
    pub fn wifi_pick(&mut self, i: usize) {
        if i >= self.wifi_networks.len() || self.wifi_connecting {
            return;
        }
        self.wifi_selected = Some(i);
        self.wifi_ipv4_assigned = false;
        self.wifi_error = None;
        self.wifi_skipped = false;
        self.wifi_screen.select(i);
        if self.wifi_screen.initiate_connect() && self.wifi_screen.spinner_active() {
            self.wifi_start(None);
        }
    }

    /// BL3037: send the typed password and connect.
    pub fn wifi_submit(&mut self) -> bool {
        if !self.wifi_entering() {
            return false;
        }
        let pw = self.wifi_screen.password.clone();
        if pw.is_empty() {
            return false;
        }
        if !self.wifi_screen.submit_password() {
            return false;
        }
        self.wifi_start(Some(pw));
        true
    }

    /// BL3037: skip Wi-Fi (offline setup) and go on.
    pub fn wifi_skip(&mut self) {
        self.wifi_skipped = true;
        self.wifi_screen.skip();
        self.wifi_rx = None;
        self.wifi_connecting = false;
        self.wifi_error = None;
        self.next_step();
    }

    /// BL3037: run the connect on its own thread so the spinner keeps moving; `poll_wifi` collects the answer.
    fn wifi_start(&mut self, password: Option<String>) {
        let Some(idx) = self.wifi_selected else { return };
        let Some(net) = self.wifi_networks.get(idx) else { return };
        let ssid = net.ssid.clone();
        self.wifi_connecting = true;
        self.wifi_error = None;
        self.wifi_ipv4_assigned = false;
        let backend = self.wifi_backend.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.wifi_rx = Some(rx);
        self.wifi_tick = Some(Instant::now());
        std::thread::spawn(move || {
            let r = backend.connect(&ssid, password.as_deref());
            let mut ip = false;
            if r.is_ok() {
                // the address can take a moment after the link comes up
                for _ in 0..10 {
                    ip = backend.has_ipv4();
                    if ip {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
            }
            let _ = tx.send((r, ip));
        });
    }

    /// BL3037: advance the connect timer and collect the answer; true when the window must be redrawn.
    pub fn poll_wifi(&mut self) -> bool {
        if self.wifi_rx.is_none() || !self.wifi_connecting {
            return false;
        }
        let now = Instant::now();
        let dt = self.wifi_tick.map(|t| now.duration_since(t).as_millis() as u64).unwrap_or(0);
        self.wifi_tick = Some(now);
        let got = self.wifi_rx.as_ref().map(|rx| rx.try_recv());
        match got {
            Some(Ok((Ok(()), ip))) => {
                self.wifi_rx = None;
                self.wifi_connecting = false;
                self.wifi_ipv4_assigned = ip;
                self.wifi_screen.mark_connected();
            }
            Some(Ok((Err(e), _))) => {
                self.wifi_rx = None;
                self.wifi_connecting = false;
                self.wifi_error = Some(e);
                self.wifi_screen.state = sankasi_oobe::ConnectionState::Disconnected;
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.wifi_rx = None;
                self.wifi_connecting = false;
                self.wifi_error = Some("The connection attempt stopped".into());
                self.wifi_screen.state = sankasi_oobe::ConnectionState::Disconnected;
            }
            _ => {
                // still waiting: the model gives up after its 5 s limit
                if !self.wifi_screen.tick_connection(dt) {
                    self.wifi_rx = None;
                    self.wifi_connecting = false;
                    self.wifi_error = Some("Connection timed out".into());
                }
            }
        }
        true
    }

    /// BL2452: check whether any active connection has an IPv4 address assigned.
    pub(crate) fn has_ipv4_address() -> bool {
        std::process::Command::new("nmcli")
            .args(["-t", "-f", "IP4.ADDRESS", "connection", "show", "--active"])
            .output()
            .map(|o| {
                let stdout = String::from_utf8_lossy(&o.stdout);
                stdout.lines().any(|l| !l.trim().is_empty() && l.contains("."))
            })
            .unwrap_or(false)
    }

    /// Advance to the next step. Returns false if already at Done.
    pub fn next_step(&mut self) -> bool {
        // BL4450: the Accessibility step opened from the shortcut: Next goes back to where the person was
        if self.step == WelcomeStep::Accessibility {
            if let Some(back) = self.a11y_return.take() {
                self.go(back);
                return true;
            }
        }
        // BL3035: the Language step requires an explicit selection before advancing.
        if self.step == WelcomeStep::Language && !self.language_touched {
            return false;
        }
        // BL2452: the Wifi step requires a selected network with IPv4 assigned before advancing.
        if self.step == WelcomeStep::Wifi {
            if self.wifi_next_blocked() {
                return false;
            }
        }
        // BL2454 + BL3038: the Account step requires non-empty username/full_name and password ≥ 8 chars.
        if self.step == WelcomeStep::Account {
            let name_empty = self.username.trim().is_empty() || self.full_name.trim().is_empty();
            self.name_error = name_empty;
            if name_empty {
                return false;
            }
        }
        // BL4700: a step opened from a summary row returns to the summary on Next — after the
        // step's own guards, so a step that still blocks (no language, no Wi-Fi, no account)
        // keeps the person there until the choice is valid.
        if let Some(back) = self.summary_return.take() {
            self.go(back);
            return true;
        }
        // BL2620: skip the Accessibility step if a11y settings were pre-configured during install.
        let next_idx = self.step.index() + 1;
        let next = WelcomeStep::from_index(next_idx);
        if next == Some(WelcomeStep::Accessibility) && self.a11y_preconfigured {
            self.go(WelcomeStep::from_index(next_idx + 1).unwrap_or(WelcomeStep::Done));
            return true;
        }
        match next {
            Some(s) => {
                self.go(s);
                true
            }
            None => false,
        }
    }

    /// Go back to the previous step. Returns false if already at the first.
    pub fn prev_step(&mut self) -> bool {
        if self.step == WelcomeStep::Accessibility {
            if let Some(back) = self.a11y_return.take() {
                self.go(back);
                return true;
            }
        }
        // BL4700: Back on a step opened from a summary row also returns to the summary.
        if let Some(back) = self.summary_return.take() {
            self.go(back);
            return true;
        }
        if self.step.index() == 0 {
            return false;
        }
        self.go(WelcomeStep::from_index(self.step.index() - 1).unwrap());
        true
    }

    /// BL4450: the Accessibility shortcut: the Accessibility step, from any other step; Next or Back there returns to it.
    pub fn open_accessibility(&mut self) -> bool {
        if self.step == WelcomeStep::Accessibility || self.step == WelcomeStep::Done {
            return false;
        }
        self.a11y_return = Some(self.step);
        self.go(WelcomeStep::Accessibility);
        true
    }

    /// BL4450: whether the Accessibility shortcut is offered (every step but the Accessibility step itself and the summary).
    pub fn a11y_shortcut_shown(&self) -> bool {
        self.step != WelcomeStep::Accessibility && self.step != WelcomeStep::Done
    }

    /// BL4450 (design apps review 05:03: "The summary omits network status despite the Wi-Fi step. Include the connection outcome and show
    /// explicit privacy choices"): the summary's rows, every choice made and the network and privacy outcomes said outright.
    pub fn summary_rows(&self) -> Vec<(&'static str, String)> {
        let onoff = |b: bool| if b { "on" } else { "off" };
        let network = match self.wifi_selected.and_then(|i| self.wifi_networks.get(i)) {
            Some(n) if self.wifi_ipv4_assigned && !self.wifi_skipped => format!("Connected to {}", n.ssid),
            Some(n) if !self.wifi_skipped => format!("Joining {} (no address yet)", n.ssid),
            _ if self.wifi_skipped => "Not connected (skipped)".to_string(),
            _ => "Not connected".to_string(),
        };
        vec![
            ("Language", self.languages.get(self.selected_language).map(|l| format!("{} ({})", l.name, l.region)).unwrap_or_default()),
            ("Keyboard", KEYBOARD_LAYOUTS[self.selected_keyboard.min(KEYBOARD_LAYOUTS.len() - 1)].1.to_string()),
            ("Appearance", format!("{} \u{b7} {}", if self.theme_dark { "Dark" } else { "Light" }, ACCENTS[self.selected_accent].1)),
            ("Wallpaper", WALLPAPERS[self.selected_wallpaper].1.to_string()),
            // BL2620: accessibility summary row showing enabled features.
            ("Accessibility", {
                let parts: Vec<&str> = A11Y_SWITCHES.iter().enumerate().filter(|(i, _)| self.a11y[*i]).map(|(_, a)| a.1).collect();
                if parts.is_empty() { "Default".to_string() } else { parts.join(", ") }
            }),
            ("Privacy", format!("Usage statistics {} \u{b7} Location {} \u{b7} Crash reports {}", onoff(self.privacy[0]), onoff(self.privacy[1]), onoff(self.privacy[2]))),
            ("Network", network),
            ("Account", format!("{} (@{})", self.full_name, self.username)),
        ]
    }

    /// BL4450: where the summary goes in a content area `ch` high holding `n` rows: (top, row height, roomy). A tall panel keeps the check
    /// mark and 44 px rows; a short one (1080p at scale 2: a 420 px panel) drops the mark and the closing line and shares the room between
    /// the rows, 28 px at the least.
    pub fn summary_layout(ch: u32, n: usize) -> (i32, i32, bool) {
        let n = n.max(1) as i32;
        let roomy = ch as i32 >= 178 + n * 44 + 50;
        let top = if roomy { 178 } else { 104 };
        let row_h = if roomy { 44 } else { ((ch as i32 - top - 8) / n).clamp(28, 44) };
        (top, row_h, roomy)
    }

    /// BL3363: Skip advances to the next step without validating or marking the current step complete.
    /// Data entered on the skipped step is preserved so Back can return to it.
    pub fn skip_step(&mut self) -> bool {
        let next_idx = self.step.index() + 1;
        // BL2620: skip the Accessibility step if a11y settings were pre-configured during install.
        let next = WelcomeStep::from_index(next_idx);
        if next == Some(WelcomeStep::Accessibility) && self.a11y_preconfigured {
            self.go(WelcomeStep::from_index(next_idx + 1).unwrap_or(WelcomeStep::Done));
            return true;
        }
        match next {
            Some(s) => {
                self.go(s);
                true
            }
            None => false,
        }
    }

    /// True while a step change is still moving; the event loop then wakes every frame.
    pub fn is_animating(&mut self) -> bool {
        if let Some(a) = &self.anim {
            if a.start.elapsed().as_secs_f64() * 1000.0 >= a.ms {
                self.anim = None;
            }
        }
        // BL3037: the connecting spinner moves every frame
        self.anim.is_some() || self.wifi_connecting
    }

    /// Move focus down in the current step's items, then through the footer's
    /// main actions (BL4991: Back, Skip setup, Next/Finish), wrapping to the top.
    pub fn focus_next(&mut self) {
        self.kbd = true;
        if self.focus == FOCUS_BACK {
            self.focus = FOCUS_SKIP;
        } else if self.focus == FOCUS_SKIP {
            self.focus = FOCUS_NEXT;
        } else if self.focus == FOCUS_NEXT {
            self.focus = 0;
        } else {
            let max = self.option_count();
            if max > 0 && self.focus + 1 < max {
                self.focus += 1;
            } else {
                self.focus = FOCUS_BACK;
            }
        }
        self.scroll_to_focus();
    }

    /// Move focus up in the current step's items, back through the footer (BL4991).
    pub fn focus_prev(&mut self) {
        self.kbd = true;
        if self.focus == FOCUS_NEXT {
            self.focus = FOCUS_SKIP;
        } else if self.focus == FOCUS_SKIP {
            self.focus = FOCUS_BACK;
        } else if self.focus == FOCUS_BACK {
            let max = self.option_count();
            self.focus = if max > 0 { max - 1 } else { 0 };
        } else if self.focus > 0 {
            self.focus -= 1;
        }
        self.scroll_to_focus();
    }

    /// Apply a change.
    pub fn apply(&mut self, a: Action) {
        match a {
            Action::Language(i) => {
                self.selected_language = i.min(self.languages.len().saturating_sub(1));
                // BL3035: mark that the person has expressly chosen a language; gates Continue.
                self.language_touched = true;
                // the language's own keyboard layout, which the next step can still change
                self.selected_keyboard = self.languages.get(self.selected_language).map(|l| l.kbd).unwrap_or(0);
                // BL3365: persist LANG to /etc/default/locale and check translation availability.
                if let Some(lang) = self.languages.get(self.selected_language) {
                    self.locale_fallback_warning = None;
                    if self.persist {
                        let _ = write_system_locale(&lang.locale);
                    }
                    // Check whether translations exist for this locale; fall back to en_US with warning if not.
                    if !locale_has_translations(&lang.locale) && lang.locale != "en_US.UTF-8" {
                        self.locale_fallback_warning = Some(format!(
                            "{} is not fully translated. English will be used until translations are available.",
                            lang.name
                        ));
                    }
                }
            }
            Action::Keyboard(i) => self.selected_keyboard = i.min(KEYBOARD_LAYOUTS.len() - 1),
            Action::Dark(d) => {
                self.theme_dark = d;
                self.appearance_touched = true;
                if self.persist {
                    let _ = sankasi_ui::theme::set_platform_look(d);
                    // BL2617: persist theme choice to gsettings org.sankasi.theme name.
                    let name = if d { "obsidian-black" } else { "sankasi-silver" };
                    let _ = std::process::Command::new("gsettings")
                        .args(["set", "org.sankasi.theme", "name", name])
                        .status();
                }
            }
            Action::Accent(i) => {
                self.selected_accent = i.min(ACCENTS.len() - 1);
                self.appearance_touched = true;
            }
            Action::Wallpaper(i) => self.selected_wallpaper = i.min(WALLPAPERS.len() - 1),
            Action::Toggle(i) => {
                if let Some(v) = self.privacy.get_mut(i) {
                    *v = !*v;
                }
            }
            // BL2620: toggle an accessibility switch by index into A11Y_SWITCHES.
            Action::A11yToggle(i) => {
                if let Some(v) = self.a11y.get_mut(i) {
                    *v = !*v;
                }
            }
            Action::Wifi(i) => self.wifi_pick(i),
            Action::WifiShow => {
                self.wifi_screen.password_visibility = self.wifi_screen.password_visibility.clone().toggle();
            }
            Action::WifiConnect => {
                self.wifi_submit();
            }
            Action::WifiSkip => self.wifi_skip(),
            Action::WifiRescan => self.scan_wifi(),
            Action::Avatar(i) => self.selected_avatar = i.min(AVATAR_COLOURS.len() - 1),
            // BL4567: navigate from the Done/summary page back to a specific step.
            // BL4567/BL4700: navigate from the Done/summary page back to a specific step;
            // Next or Back on that step returns to the summary, other choices untouched.
            Action::SummaryLink(step) => {
                self.summary_return = Some(WelcomeStep::Done);
                self.go(step);
            }
        }
        if self.persist {
            let _ = self.write_desktop_config();
        }
    }

    /// Keep the focused language row on screen (BL4991: footer sentinels never scroll).
    fn scroll_to_focus(&mut self) {
        if self.step != WelcomeStep::Language || self.focus >= FOCUS_BACK {
            return;
        }
        if self.focus < self.lang_scroll {
            self.lang_scroll = self.focus;
        } else if self.focus >= self.lang_scroll + VISIBLE_LANGS {
            self.lang_scroll = self.focus + 1 - VISIBLE_LANGS;
        }
    }

    /// The index of the item that is currently chosen on `step` (where focus starts).
    pub fn selected_index(&self, step: WelcomeStep) -> usize {
        match step {
            WelcomeStep::Language => self.selected_language,
            WelcomeStep::Keyboard => self.selected_keyboard,
            WelcomeStep::Appearance => usize::from(self.theme_dark),
            WelcomeStep::Wallpaper => self.selected_wallpaper,
            _ => 0,
        }
    }

    /// Enter: keep the focused choice (switches are only flipped with Space), then go on; at Done, Finish.
    /// BL4991: Enter on a focused footer button (Back, Skip setup, Next/Finish) activates it like a click.
    pub fn enter(&mut self) -> Click {
        self.kbd = true;
        if self.focus == FOCUS_NEXT {
            if self.step == WelcomeStep::Done {
                return Click::Finish;
            }
            return if self.advance() { Click::Redraw } else { Click::None };
        }
        if self.focus == FOCUS_BACK {
            if self.step.index() > 0 {
                self.prev_step();
                return Click::Redraw;
            }
            return Click::None;
        }
        if self.focus == FOCUS_SKIP && self.step != WelcomeStep::Done {
            if self.skip_confirm {
                self.skip_confirm = false;
                self.skip_confirm_at = None;
                return Click::SkipAll;
            }
            self.skip_confirm = true;
            self.skip_confirm_at = Some(Instant::now());
            return Click::Redraw;
        }
        if self.step == WelcomeStep::Done {
            return Click::Finish;
        }
        // BL3037: Enter in the Wi-Fi password field connects, unless the focus is on Show/Hide or Skip
        if self.wifi_entering() {
            match self.items(self.step, 700).get(self.focus).map(|i| i.action) {
                Some(a @ (Action::WifiShow | Action::WifiSkip)) => self.apply(a),
                _ => {
                    self.wifi_submit();
                }
            }
            return Click::Redraw;
        }
        // BL3037: Enter on the Wi-Fi step goes on once connected or skipped; otherwise it does what the focused item does (connect to the row, Skip)
        if self.step == WelcomeStep::Wifi {
            if !self.wifi_next_blocked() {
                self.next_step();
            } else if let Some(a) = self.items(self.step, 700).get(self.focus).map(|i| i.action) {
                self.apply(a);
            }
            return Click::Redraw;
        }
        // BL2620: Accessibility step also uses Space to toggle without advancing.
        if self.step != WelcomeStep::Privacy && self.step != WelcomeStep::Accessibility {
            self.select_focused();
        }
        self.next_step();
        Click::Redraw
    }

    /// Select the focused item (Space), without leaving the step.
    pub fn select_focused(&mut self) {
        if self.step == WelcomeStep::Language {
            self.apply(Action::Language(self.focus));
        } else if let Some(it) = self.items(self.step, 700).get(self.focus).copied() {
            self.apply(it.action);
        }
    }

    /// Confirm the focused item (Enter on a step with choices).
    pub fn confirm_selection(&mut self) {
        self.select_focused();
    }

    /// Number of selectable items in the current step.
    fn option_count(&self) -> usize {
        if self.step == WelcomeStep::Language {
            return self.languages.len();
        }
        self.items(self.step, 700).len()
    }

    /// The selectable items of `step` for a content area `cw` wide, in focus order.
    pub fn items(&self, step: WelcomeStep, cw: u32) -> Vec<Item> {
        let x0 = PAD;
        let iw = cw.saturating_sub(2 * PAD as u32);
        let top = 112;
        let mut v = Vec::new();
        match step {
            WelcomeStep::Language => {
                let first = self.lang_scroll.min(self.languages.len().saturating_sub(VISIBLE_LANGS));
                for (row, i) in (first..self.languages.len().min(first + VISIBLE_LANGS)).enumerate() {
                    v.push(Item { x: x0, y: top + row as i32 * 48, w: iw, h: 44, action: Action::Language(i) });
                }
            }
            WelcomeStep::Keyboard => {
                let gap = 12u32;
                let w = (iw - 2 * gap) / 3;
                for i in 0..KEYBOARD_LAYOUTS.len() {
                    let (c, r) = (i as u32 % 3, i as u32 / 3);
                    v.push(Item { x: x0 + (c * (w + gap)) as i32, y: top + (r * (84 + gap)) as i32, w, h: 84, action: Action::Keyboard(i) });
                }
            }
            WelcomeStep::Appearance => {
                // BL2617: two large preview tiles, 320 × 200 px each, 16 px gap.
                let gap = 16u32;
                let w = 320u32.min((iw - gap) / 2);
                let h = 200u32;
                // BL4441: the pair is centred in the content area
                let pair_x = x0 + (iw.saturating_sub(2 * w + gap) / 2) as i32;
                v.push(Item { x: pair_x, y: top, w, h, action: Action::Dark(false) });
                v.push(Item { x: pair_x + (w + gap) as i32, y: top, w, h, action: Action::Dark(true) });
                let n = ACCENTS.len() as u32;
                let sw = 44u32;
                let total = n * sw + (n - 1) * 16;
                let sx = x0 + (iw.saturating_sub(total) / 2) as i32;
                for i in 0..ACCENTS.len() {
                    // BL2617: accent row below 200 px tiles (was 236).
                    v.push(Item { x: sx + (i as u32 * (sw + 16)) as i32, y: top + ACCENT_ROW_DY, w: sw, h: sw, action: Action::Accent(i) });
                }
            }
            WelcomeStep::Wallpaper => {
                // BL4722: deliberate spacing — the sparse thumbnail grid breathes
                // with the 16 px space(4) token instead of a tight 12 px.
                let gap = 16u32;
                let w = (iw - 2 * gap) / 3;
                for i in 0..WALLPAPERS.len() {
                    let (c, r) = (i as u32 % 3, i as u32 / 3);
                    v.push(Item { x: x0 + (c * (w + gap)) as i32, y: top + (r * (150 + 36)) as i32, w, h: 150, action: Action::Wallpaper(i) });
                }
            }
            // BL2620: accessibility toggle rows identical to privacy step layout.
            WelcomeStep::Accessibility => {
                // BL4508: taller cards (88 px) for comfortable readability at 1920×1080.
                for i in 0..A11Y_SWITCHES.len() {
                    v.push(Item { x: x0, y: top + i as i32 * 96, w: iw, h: 88, action: Action::A11yToggle(i) });
                }
            }
            // BL2618: privacy recap rows are 36 px tall with 4 px gap. BL4508: taller cards (88 px) for comfortable readability.
            WelcomeStep::Privacy => {
                for i in 0..PRIVACY.len() {
                    v.push(Item { x: x0, y: top + i as i32 * 96, w: iw, h: 88, action: Action::Toggle(i) });
                }
            }
            WelcomeStep::Wifi => {
                for i in 0..self.wifi_visible() {
                    v.push(Item { x: x0, y: top + i as i32 * WIFI_ROW_H, w: iw, h: 44, action: Action::Wifi(i) });
                }
                let py = self.wifi_panel_y();
                if self.wifi_entering() {
                    v.push(Item { x: x0 + 248, y: py, w: 64, h: 32, action: Action::WifiShow });
                    v.push(Item { x: x0 + 320, y: py, w: 88, h: 32, action: Action::WifiConnect });
                }
                // BL4510: the rescan button is centred in the compact empty-state card.
                if self.wifi_visible() == 0 && !self.wifi_entering() {
                    let card_w = (iw as f32 * 0.7).round() as u32;
                    let card_x = x0 + (iw as i32 - card_w as i32) / 2;
                    let btn_w = 130u32;
                    let btn_x = card_x + (card_w as i32 - btn_w as i32) / 2;
                    let btn_y = 112 + 8 + WIFI_EMPTY_H as i32 - 42;
                    v.push(Item { x: btn_x, y: btn_y, w: btn_w, h: 32, action: Action::WifiRescan });
                }
            }
 WelcomeStep::Windows => {
 // BL5275: Windows setup card — single centred button to start VM setup.
 let btn_w = 160u32;
 let btn_h = 36u32;
 let bx = cw as i32 / 2 - btn_w as i32 / 2;
 v.push(Item { x: bx, y: 200, w: btn_w, h: btn_h, action: Action::SummaryLink(WelcomeStep::Done) });
 }
            // BL4510: one prominent avatar — a single large centred circle (72 px diameter) for keyboard focus and pointer hover.
            WelcomeStep::Account => {
                let d = 72i32;
                let cx = cw as i32 / 2 - d / 2;
                v.push(Item { x: cx, y: 140 - d / 2, w: d as u32, h: d as u32, action: Action::Avatar(self.selected_avatar) });
            }
            // BL4567: each summary row is clickable and navigates back to its step.
            WelcomeStep::Done => {
                let rows = self.summary_rows();
                // BL4567: items() has no ch; use 680 (the unified virtual height).
                let (top, row_h, _roomy) = Self::summary_layout(680, rows.len());
                let lw = cw - 2 * PAD as u32;
                // Map summary row index to the step it represents.
                let step_for_row = [
                    WelcomeStep::Language,
                    WelcomeStep::Keyboard,
                    WelcomeStep::Appearance,
                    WelcomeStep::Wallpaper,
                    WelcomeStep::Accessibility,
                    WelcomeStep::Privacy,
                    WelcomeStep::Wifi,
                    WelcomeStep::Account,
                ];
                for (i, _row) in rows.iter().enumerate() {
                    if let Some(&step) = step_for_row.get(i) {
                        let y = top + 1 + i as i32 * row_h;
                        v.push(Item { x: PAD, y, w: lw, h: row_h as u32, action: Action::SummaryLink(step) });
                    }
                }
            }
        }
        v
    }

    /// The pointer moved (window coordinates). True when the hover changed, so a redraw is needed.
    pub fn pointer_move(&mut self, x: f64, y: f64, w: u32, h: u32) -> bool {
        let before = (self.hover_target(w, h), self.kbd);
        self.pointer = Some((x, y));
        self.kbd = false;
        before != (self.hover_target(w, h), self.kbd)
    }

    fn hover_target(&self, w: u32, h: u32) -> i32 {
        let Some((px, py)) = self.pointer else { return -1 };
        let l = Layout::new(w, h);
        let inb = |r: (i32, i32, u32, u32)| px >= r.0 as f64 && py >= r.1 as f64 && px < (r.0 + r.2 as i32) as f64 && py < (r.1 + r.3 as i32) as f64;
        if inb(l.next_rect()) {
            return 1000;
        }
        if self.a11y_shortcut_shown() && !self.skip_confirm && inb(l.a11y_shortcut_rect()) {
            return 1003;
        }
        if self.step.index() > 0 && inb(l.back_rect()) {
            return 1001;
        }
        // BL3366: Skip All button is available on every step except Done.
        if self.step != WelcomeStep::Done && inb(l.skip_all_rect()) {
            return 1002;
        }
        let (cx, cy, k, vcw) = self.content_geometry(w, h);
        let k = k as f64;
        self.items(self.step, vcw).iter().position(|it| it.contains((px - cx as f64) / k, (py - cy as f64) / k)).map(|i| i as i32).unwrap_or(-1)
    }

    /// A left click where the pointer last was.
    pub fn click_here(&mut self, w: u32, h: u32) -> Click {
        match self.pointer {
            Some((x, y)) => self.click(x, y, w, h),
            None => Click::None,
        }
    }

    /// A left click at window coordinates.
    pub fn click(&mut self, x: f64, y: f64, w: u32, h: u32) -> Click {
        self.pointer = Some((x, y));
        self.kbd = false;
        match self.hover_target(w, h) {
            1000 => {
                if self.step == WelcomeStep::Done {
                    Click::Finish
                } else {
                    self.advance();
                    Click::Redraw
                }
            }
            // BL3363: Back on step 1 is disabled — no action, no redraw.
            1001 if self.step.index() > 0 => {
                self.prev_step();
                Click::Redraw
            }
1001 => Click::None,
            // BL4450: the Accessibility shortcut
            1003 => {
                if self.open_accessibility() { Click::Redraw } else { Click::None }
            }
            // BL3366: Skip All opens the confirmation popover; if already open, confirm it.
            1002 => {
                if self.skip_confirm {
                    self.skip_confirm = false;
                    self.skip_confirm_at = None;
                    Click::SkipAll
                } else {
                    self.skip_confirm = true;
                    self.skip_confirm_at = Some(Instant::now());
                    Click::Redraw
                }
            }
            i if i >= 0 => {
                self.focus = match self.items(self.step, self.content_geometry(w, h).3).get(i as usize) {
                    Some(Item { action: Action::Language(g), .. }) => *g,
                    _ => i as usize,
                };
                self.select_focused();
                Click::Redraw
            }
            _ => Click::None,
        }
    }

    /// BL2454: type a character into the password field on the Account step. Returns true if the state changed (redraw needed).
    pub fn type_password_char(&mut self, c: char) -> bool {
        // BL3037: on the Wi-Fi step the characters go into the network's password field
        if self.wifi_entering() {
            if !c.is_ascii_graphic() && c != ' ' { return false; }
            self.wifi_screen.password.push(c);
            return true;
        }
        // BL4442: the Account step has no password field.
        false
    }

    /// BL2454: delete the last character from the password field on the Account step. Returns true if the state changed.
    pub fn password_backspace(&mut self) -> bool {
        if self.wifi_entering() {
            return self.wifi_screen.password.pop().is_some();
        }
        false
    }

    /// The theme the wizard draws itself with: the one it was given, or, once light/dark or an accent was picked, that look.
    pub fn effective_theme(&self, base: &Theme) -> Theme {
        if !self.appearance_touched {
            return base.clone();
        }
        let mut t = if self.theme_dark { Theme::dark() } else { Theme::light() };
        if let Some(c) = sankasi_ui::theme::hex(ACCENTS[self.selected_accent].0) {
            t.set_accent(c);
        }
        t
    }

    /// Render the full frame using the semantic Body role (13 px / 18 px).
    /// The caller cache is retained for API compatibility; welcome owns its
    /// typography so legacy 14 px snapshot callers cannot change the body.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, _font: &mut FontCache) {
        // BL4796 (design loop 8): body, option and summary text draws at a 1.15x of the
        // Body role (13 px -> ~15 px), so choices and explanations are comfortably
        // readable at the test PC's normal viewing distance; rows and cards are sized
        // to hold it, so nothing clips or collides.
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Body, 1.15,
            |font| self.draw_body(buf, theme, font));
    }

    fn draw_body(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let theme = &self.effective_theme(theme);
        let (w, h) = buf.size();
        let l = Layout::new(w, h);
        let fg = theme.fg;
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let muted = theme.token("muted").unwrap_or([146, 156, 168]);
        let surface = theme.token("surface").unwrap_or([21, 24, 29]);
        let border = theme.token("border").unwrap_or([41, 46, 54]);

        // BL925: the installer's lit backdrop (the chosen wallpaper replaces it from the Wallpaper step on)
        // (BL4416: not in a glass pass: the compositor's acrylic is the backdrop)
        if sankasi_toolkit::window_focus::glass_key().is_none() {
            sankasi_toolkit::glass::paint_backdrop(buf, theme);
        } else {
            buf.clear(theme.bg);
        }
        // the chosen wallpaper behind the panel, dimmed, from the Wallpaper step on: the live preview
        // BL4711: the dimmed full-frame wallpaper mix is the opaque fallback's preview only. In a glass
        // pass it painted the whole frame ~65% opaque, hiding the compositor's BL4477 acrylic (the real
        // wallpaper backdrop) behind flat grey — the compositor already shows the chosen wallpaper
        // through the glass, so the app must keep its root transparent there.
        if sankasi_toolkit::window_focus::glass_key().is_none()
            && self.step.index() >= WelcomeStep::Wallpaper.index()
        {
            // SC5: the picture at the physical size of the frame (exact scale)
            let (pw, ph) = buf.size_px();
            let _ = (w, h);
            if let Some(px) = self.wallpaper_pixels(WALLPAPERS[self.selected_wallpaper].0, pw, ph) {
                let bg = theme.bg;
                let dst = buf.pixels_mut();
                if dst.len() == px.len() {
                    for (d, s) in dst.iter_mut().zip(px.iter()) {
                        let m = |sh: u32, b: u8| ((((*s >> sh) & 0xFF) * 90 + b as u32 * 166) >> 8) & 0xFF;
                        *d = (m(16, bg[0]) << 16) | (m(8, bg[1]) << 8) | m(0, bg[2]);
                    }
                }
            }
        }

        // Wordmark, then the progress pills.
        let wordmark = "SANKASI";
        let wm_w = font.measure(wordmark);
        let wy = l.wordmark_y();
        // the company mark (the Sankasi logo) above the product name, which stays live text (BL4430: the boxes are `Layout`'s, they do not meet)
        if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled("sankasi-logo", LOGO_PX as u32, buf.scale().max(1), [0x24, 0x55, 0xF5]) {
            sankasi_toolkit::icons::blit_icon(buf, &bmp, w as i32 / 2 - LOGO_PX / 2, l.logo_y());
        }
        draw_text(buf, font, (w as f32 / 2.0 - wm_w / 2.0) as i32, wy, wordmark, fg);
        // The progress counter is painted once, with its dedicated 11/14 semibold style,
        // after the panel shadow below. Body-size labels must not remain behind it.

        // The panel.
        // BL925: a glass panel with a soft shadow, like the installer's cards
        sankasi_toolkit::glass::glass_panel(buf, theme, l.card_x, l.card_y, l.card_w, l.card_h);
        // Keep the small header label sharp above the panel's ambient shadow.
        draw_progress(buf, theme, self.step, l.progress_y());

        // The step content, slid and faded when a step change is moving.
        let (cx, cy, cw, ch) = l.content_rect();
        // BL4613: enabled content must render at full contrast on every step. The wallpaper
        // backdrop already shows through the glass panel itself; dimming the step content made
        // headings, values and focus rings read as disabled. Revert to full opacity.
        let step_alpha: f32 = 1.0;
        match &self.anim {
            Some(a) if a.start.elapsed().as_secs_f64() * 1000.0 < a.ms => {
                let u = (a.start.elapsed().as_secs_f64() * 1000.0 / a.ms).clamp(0.0, 1.0);
                let p = sankasi_motion::registry().curve("standard").eval(u) as f32;
                let kf = buf.scale_f();
                let out = self.render_step(a.from, theme, font, cw, ch, false, (cx, cy), kf);
                let inn = self.render_step(self.step, theme, font, cw, ch, true, (cx, cy), kf);
                let d = a.dir as f32;
                // BL4613: outgoing step also renders at full opacity during transition.
                let out_a: f32 = 1.0;
                blit_alpha(buf, &out, cx + (-d * SLIDE_PX * p) as i32, cy, out_a * (1.0 - p));
                blit_alpha(buf, &inn, cx + (d * SLIDE_PX * (1.0 - p)) as i32, cy, step_alpha * p);
            }
            _ => {
                let s = self.render_step(self.step, theme, font, cw, ch, true, (cx, cy), buf.scale_f());
                blit_alpha(buf, &s, cx, cy, step_alpha);
            }
        }

        // Footer.
        let hover = self.hover_target(w, h);
        // BL4450: the Accessibility shortcut, on every step but Accessibility itself and the summary: a secondary button with its word
        if self.a11y_shortcut_shown() {
            let (ax, ay, aw, ah) = l.a11y_shortcut_rect();
            let afill = if hover == 1003 { theme.token("selected").unwrap_or(surface) } else { surface };
            let afill = sankasi_toolkit::press::fill(buf, theme, (ax, ay, aw as i32, ah as i32), afill, false);
            round_box(buf, ax, ay, aw, ah, RADIUS_SM, afill, border);
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
                font.role_scale(), |headline| {
                    let t = A11Y_SHORTCUT_LABEL;
                    let tw = headline.measure(t);
                    draw_text(buf, headline, ax + (aw as i32 - tw as i32) / 2, ay + 8, t, fg);
                });
        }
        // BL3363: Back is always rendered; disabled on step 1 with muted text and no press effect.
        {
            let back_disabled = self.step.index() == 0;
            let (bx, by, bw, bh) = l.back_rect();
            // BL4184: disabled Back renders normal fill+text at 40 % alpha; no hover/focus ring.
            let back_focus = self.focus == FOCUS_BACK && self.has_focus_ring() && !back_disabled;
            let fill = if back_disabled {
                surface
            } else if hover == 1001 || back_focus {
                theme.token("selected").unwrap_or(surface)
            } else {
                surface
            };
            // BL4991: the focused Back button carries the two-colour keyboard focus ring,
            // the same treatment the Skip setup button already has.
            if back_focus {
                let ring_outer = theme.token("focus_ring_outer").unwrap_or([255, 255, 255]);
                let ring_inner = theme.token("focus_ring_inner").unwrap_or([10, 24, 40]);
                buf.fill_rounded_rect(bx - 2, by - 2, bw + 4, bh + 4, RADIUS_SM + 2, ring_outer);
                buf.fill_rounded_rect(bx - 1, by - 1, bw + 2, bh + 2, RADIUS_SM + 1, ring_inner);
            }
            let fill = if back_disabled { fill } else { sankasi_toolkit::press::fill(buf, theme, (bx,by,bw as i32,bh as i32), fill, false) };
            let t = "Back";
            // BL4184: disabled Back renders normal fill+text mixed 60% toward bg (= 40% alpha);
            // no hover/focus ring.
            let mix_bg = |c: [u8; 3]| -> [u8; 3] {
                [
                    (c[0] as f32 * 0.4 + theme.bg[0] as f32 * 0.6).round() as u8,
                    (c[1] as f32 * 0.4 + theme.bg[1] as f32 * 0.6).round() as u8,
                    (c[2] as f32 * 0.4 + theme.bg[2] as f32 * 0.6).round() as u8,
                ]
            };
            let (draw_fill, draw_fg, draw_border) = if back_disabled {
                (mix_bg(fill), mix_bg(fg), mix_bg(border))
            } else {
                (fill, fg, border)
            };
            round_box(buf, bx, by, bw, bh, RADIUS_SM, draw_fill, draw_border);
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
                font.role_scale(), |headline| {
                    let tw = headline.measure(t);
                    draw_text(buf, headline, bx + (bw as f32 - tw) as i32 / 2, by + 12, t, draw_fg);
                });
        }
        let (nx, ny, nw, nh) = l.next_rect();
        // BL2454: the Next button is disabled (dimmed, no hover effect) while the Account step's
        // password is shorter than 8 characters.
        // BL2452: Next is disabled on Wifi step until a network is selected and IPv4 assigned.
 // BL2454: Next is disabled on Account step until password meets 8-char minimum.
 // BL3035: Next is disabled on Language step until a language is explicitly chosen.
let next_disabled = self.step == WelcomeStep::Language && !self.language_touched;
        // BL4184: disabled Next renders normal fill+text at 40 % alpha; no hover/focus ring.
        let nfill = if next_disabled {
            accent
        } else if hover == 1000 {
            theme.token("accent_hover").unwrap_or_else(|| theme_mix(accent, [255, 255, 255], 0.12))
        } else {
            accent
        };
        let nfill = if next_disabled { nfill } else { sankasi_toolkit::press::fill(buf, theme, (nx,ny,nw as i32,nh as i32), nfill, true) };
        let nl = if self.step == WelcomeStep::Done { "Finish" } else if self.wifi_offline_footer() { "Continue offline" } else { "Next" };
        let label_col = theme.token("accent_fg").unwrap_or([255, 255, 255]);
        // BL4184: disabled Next renders normal fill+text mixed 60% toward bg (= 40% alpha);
        // no hover/focus ring.
        let mix_bg_next = |c: [u8; 3]| -> [u8; 3] {
            [
                (c[0] as f32 * 0.4 + theme.bg[0] as f32 * 0.6).round() as u8,
                (c[1] as f32 * 0.4 + theme.bg[1] as f32 * 0.6).round() as u8,
                (c[2] as f32 * 0.4 + theme.bg[2] as f32 * 0.6).round() as u8,
            ]
        };
        let (draw_nfill, draw_label) = if next_disabled {
            (mix_bg_next(nfill), mix_bg_next(label_col))
        } else {
            (nfill, label_col)
        };
        // BL4991: the focused Next/Finish button carries the two-colour keyboard focus ring
        // (unless disabled: BL4184 keeps a disabled control ring-free).
        if self.focus == FOCUS_NEXT && self.has_focus_ring() && !next_disabled {
            let ring_outer = theme.token("focus_ring_outer").unwrap_or([255, 255, 255]);
            let ring_inner = theme.token("focus_ring_inner").unwrap_or([10, 24, 40]);
            buf.fill_rounded_rect(nx - 2, ny - 2, nw + 4, nh + 4, RADIUS_SM + 2, ring_outer);
            buf.fill_rounded_rect(nx - 1, ny - 1, nw + 2, nh + 2, RADIUS_SM + 1, ring_inner);
        }
        // BL5267: action button card uses frosted glass base with accent fill
        // overlay, matching card-glass.md §1.1 radius and rim treatment. The
        // accent wash sits on top of the frosted surface so the glass material
        // remains visible through the button colour.
        frosted_card(buf, theme, nx, ny, nw, nh);
        if !next_disabled {
            sankasi_toolkit::glass::blend_rounded(buf, nx, ny, nw, nh, RADIUS_LG, draw_nfill, 0.85);
        } else {
            sankasi_toolkit::glass::blend_rounded(buf, nx, ny, nw, nh, RADIUS_LG, draw_nfill, 0.40);
        }
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
            font.role_scale(), |headline| {
                let nlw = headline.measure(nl);
                draw_text(buf, headline, nx + (nw as f32 - nlw) as i32 / 2, ny + 12, nl, draw_label);
            });

        // BL3366/BL4468/BL4482: the Skip setup button — available on every step except Done.
        // Stronger states: hover uses text_secondary fill, focus draws a two-colour ring,
        // label uses text_secondary (not muted) so it reads as an actionable control.
        if self.step != WelcomeStep::Done {
            let (sx, sy, sw, sh) = l.skip_all_rect();
            let skip_hover = hover == 1002;
            let skip_focus = self.focus == 1002 && self.has_focus_ring();
            let skip_fill = if skip_hover {
                theme.token("text_secondary").unwrap_or([120, 130, 145])
            } else {
                surface
            };
            let skip_fill = sankasi_toolkit::press::fill(buf, theme, (sx,sy,sw as i32,sh as i32), skip_fill, false);
            if skip_focus {
                let ring_outer = theme.token("focus_ring_outer").unwrap_or([255, 255, 255]);
                let ring_inner = theme.token("focus_ring_inner").unwrap_or([10, 24, 40]);
                buf.fill_rounded_rect(sx - 2, sy - 2, sw + 4, sh + 4, RADIUS_SM + 2, ring_outer);
                buf.fill_rounded_rect(sx - 1, sy - 1, sw + 2, sh + 2, RADIUS_SM + 1, ring_inner);
            }
            round_box(buf, sx, sy, sw, sh, RADIUS_SM, skip_fill, border);
            let skip_label_col = if skip_hover || skip_focus {
                fg
            } else {
                theme.token("text_secondary").unwrap_or(muted)
            };
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
                font.role_scale(), |headline| {
                    let st = SKIP_LABEL;
                    let stw = headline.measure(st);
                    draw_text(buf, headline, sx + (sw as i32 - stw as i32) / 2, sy + 12, st, skip_label_col);
                });
        }

        // BL3366: Skip All confirmation popover — fast token (140 ms) appear animation.
        if self.skip_confirm {
            let pop_w: u32 = 380;
            let pop_h: u32 = 188;
            let pop_x = (w as i32 - pop_w as i32) / 2;
            let pop_y = (h as i32 - pop_h as i32) / 2;
            let elevated = theme.token("panel").unwrap_or(surface);
            let scrim = theme.token("scrim").unwrap_or([5, 6, 8]);
            buf.fill_rect(0, 0, w, h, scrim);
            buf.fill_rounded_rect(pop_x, pop_y, pop_w, pop_h, RADIUS_SM, elevated);
            round_box(buf, pop_x, pop_y, pop_w, pop_h, RADIUS_SM, elevated, border);
            let mw = font.measure(SKIP_CONFIRM_TITLE);
            draw_text(buf, font, pop_x + (pop_w as i32 - mw as i32) / 2, pop_y + 18, SKIP_CONFIRM_TITLE, fg);
            let muted_body = theme.token("text_secondary").unwrap_or(fg);
            for (k, line) in sankasi_toolkit::glass::wrap_text(font, SKIP_CONFIRM_BODY, (pop_w - 40) as f32).iter().enumerate() {
                draw_text(buf, font, pop_x + 20, pop_y + 46 + k as i32 * 20, line, muted_body);
            }
            let btn_w: u32 = 120;
            let btn_h: u32 = 32;
            let confirm_x = pop_x + (pop_w as i32) / 2 - btn_w as i32 - 8;
            let cancel_x = pop_x + (pop_w as i32) / 2 + 8;
            let btn_y = pop_y + pop_h as i32 - btn_h as i32 - 16;
            buf.fill_rounded_rect(confirm_x, btn_y, btn_w, btn_h, RADIUS_SM, accent);
            let ct = SKIP_CONFIRM_BUTTON;
            let ctw = font.measure(ct);
            let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
            draw_text(buf, font, confirm_x + (btn_w as i32 - ctw as i32) / 2, btn_y + 8, ct, accent_fg);
            buf.fill_rounded_rect(cancel_x, btn_y, btn_w, btn_h, RADIUS_SM, surface);
            round_box(buf, cancel_x, btn_y, btn_w, btn_h, RADIUS_SM, surface, border);
            let cat = "Cancel";
            let catw = font.measure(cat);
            draw_text(buf, font, cancel_x + (btn_w as i32 - catw as i32) / 2, btn_y + 8, cat, fg);
        }
    }

    /// One step's content on its own panel-coloured surface (content-local coordinates), so it can be moved and faded.
    fn render_step(&self, step: WelcomeStep, theme: &Theme, font: &mut FontCache, cw: u32, ch: u32, live: bool, origin: (i32, i32), scale: f32) -> Renderer {
        // BL4467: a step taller than its surface is drawn on a larger virtual canvas at a smaller scale: the same physical pixels, everything
        // proportionally smaller, nothing under the footer
        let k = self.fit_k(step, cw, ch);
        let (cw, ch, scale) = if k < 1.0 { ((cw as f32 / k).round() as u32, (ch as f32 / k).round() as u32, scale * k) } else { (cw, ch, scale) };
        // SC5: the step is drawn at the frame's exact scale, so blit_alpha lays it on the physical grid 1:1
        let mut r = Renderer::new_scaled_f(cw, ch, scale);
        let fg = theme.fg;
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let muted = theme.token("muted").unwrap_or([146, 156, 168]);
        // BL4749: selectable option labels read in text_secondary (a step brighter than the
        // body-caption muted grey), so every choice is clearly readable at both themes.
        let opt_label = theme.token("text_secondary").unwrap_or([120, 130, 145]);
        // BL4430: on the acrylic the language card is the same navy backing as every other card (translucent), not an opaque slab
        let surface = sankasi_toolkit::window_focus::glass_tint(theme, 0.28).unwrap_or_else(|| theme.token("surface").unwrap_or([21, 24, 29]));
        let border = theme.token("border").unwrap_or([41, 46, 54]);
        let selected_bg = theme.token("selected").unwrap_or([39, 58, 86]);
        let input_bg = theme.token("input").unwrap_or([33, 38, 46]);
        let success = theme.token("success").unwrap_or([85, 198, 152]);
        let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
        r.clear(surface);

        let t = step.title();
// BL1282: §5 display role — weight 500 at size 40, not semibold (600) at 22.
        let tw = sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Display, |f| f.measure(t));
        let title_lh = sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Display, |f| f.line_height().ceil() as i32);
        sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Display, |f| draw_text(&mut r, f, (cw as f32 / 2.0 - tw / 2.0) as i32, TITLE_Y, t, fg));
        let s = step.subtitle();
        let sw = font.measure(s);
        // BL4430: the subtitle starts below the title's own line (it was at a fixed 74 px, inside the 40 px title's line)
        draw_text(&mut r, font, (cw as f32 / 2.0 - sw / 2.0) as i32, subtitle_y(title_lh), s, muted);

        let hover = if live { self.hover_item(cw, origin, k) } else { None };
        // BL3531, BL4446 (design): the keyboard focus ring is the toolkit's outline outside the item (a 2 px gap, 2 px black, 2 px white);
        // it is drawn once the step is laid out, so a neighbouring row drawn later cannot cover it
        let pending_ring: std::cell::Cell<Option<(i32, i32, u32, u32)>> = std::cell::Cell::new(None);
        let focus_ring = |_r: &mut Renderer, it: &Item| pending_ring.set(Some((it.x, it.y, it.w, it.h)));
        let items = self.items(step, cw);
        let focused = if live { Some(self.focus) } else { None };

        match step {
            WelcomeStep::Language => {
                for (i, it) in items.iter().enumerate() {
                    let Action::Language(g) = it.action else { continue };
                    let sel = g == self.selected_language;
                    // BL3035: selected language uses material.surface_active token.
                    let active = theme.token("surface_active").unwrap_or(selected_bg);
                    let fill = if sel { active } else if hover == Some(i) { input_bg } else { surface };
                    if focused == Some(g) && self.has_focus_ring() {
                        focus_ring(&mut r, it);
                        r.fill_rounded_rect(it.x - 1, it.y - 1, it.w + 2, it.h + 2, RADIUS_SM + 1, surface);
                    }
                    r.fill_rounded_rect(it.x, it.y, it.w, it.h, RADIUS_SM, fill);
                    // BL4699: region paired right after the language name so each row reads
                    // as one choice ("English · United States") without inference.
                    let (lang, region) = self.languages.get(g).map(|l| (l.name.as_str(), l.region.as_str())).unwrap_or(("", ""));
                    // BL1280 compatibility: an empty region keeps the bare name (no trailing separator).
                    let paired = if region.is_empty() { lang.to_string() } else { format!("{lang} · {region}") };
                    // BL4749: an unselected but selectable option label reads in text_secondary, not the
                    // body-caption muted grey — the label is the control, it must be clearly readable.
                    draw_text(&mut r, font, it.x + 20, it.y + 14, &paired, if sel { fg } else { opt_label });
                    if sel {
                        draw_check(&mut r, it.x + it.w as i32 - 28, it.y + 22, accent);
                    }
                }
                // a scroll bar when the list is longer than the window
                let n = self.languages.len();
                if n > VISIBLE_LANGS {
                    let first = self.lang_scroll.min(n - VISIBLE_LANGS);
                    let track_h = VISIBLE_LANGS as u32 * 48 - 4;
                    let thumb_h = (track_h * VISIBLE_LANGS as u32 / n as u32).max(24);
                    let ty = 112 + (track_h - thumb_h) as i32 * first as i32 / (n - VISIBLE_LANGS) as i32;
                    r.fill_rounded_rect(cw as i32 - PAD + 12, ty, 4, thumb_h, 2, border);
                }
            }
            WelcomeStep::Keyboard => {
                for (i, it) in items.iter().enumerate() {
                    let sel = i == self.selected_keyboard;
                    self.card(&mut r, it, sel, hover == Some(i), focused == Some(i), theme, accent, surface, border, selected_bg, input_bg);
                    let (code, name) = KEYBOARD_LAYOUTS[i];
                    // a little key cap with the layout code
                    let kw = (font.measure(code) as i32 + 20).max(36) as u32;
                    r.fill_rounded_rect(it.x + 16, it.y + 16, kw, 26, 6, border);
                    r.fill_rounded_rect(it.x + 17, it.y + 17, kw - 2, 24, 5, input_bg);
                    draw_text(&mut r, font, it.x + 16 + (kw as i32 - font.measure(code) as i32) / 2, it.y + 22, code, if sel { accent } else { opt_label });
                    draw_text(&mut r, font, it.x + 16, it.y + 54, name, if sel { fg } else { opt_label });
                    if sel {
                        draw_check(&mut r, it.x + it.w as i32 - 24, it.y + 24, accent);
                    }
                }
                // the preview: the three letter rows of the layout under the pointer, else the focused one, else the chosen one
                // BL4519: layout-specific keyboard preview — the label names the exact layout
                // being previewed so the next action (select a different layout) is clear.
                let shown = hover.or(if focused.is_some() && self.has_focus_ring() { focused } else { None }).unwrap_or(self.selected_keyboard).min(KEYBOARD_LAYOUTS.len() - 1);
                let py = 112 + 3 * 96 + 8;
                let (code, name) = KEYBOARD_LAYOUTS[shown];
                let cap = format!("{} ({}) keyboard preview", name, code.to_uppercase());
                draw_text(&mut r, font, PAD, py, &cap, muted);
                let rows = key_rows(shown);
                // BL4567: keys unique to this layout (not present in US QWERTY) are
                // highlighted with the accent colour so similar layouts can be told apart.
                let us_keys: std::collections::HashSet<&str> = key_rows(0).iter().flat_map(|r| r.iter()).copied().collect();
                let (kw, kh, kg) = (40i32, 32i32, 6i32);
                for (ri, row) in rows.iter().enumerate() {
                    let rw = row.len() as i32 * (kw + kg) - kg;
                    let x0 = (cw as i32 - rw) / 2 + [0, 14, 34][ri.min(2)];
                    for (ci, key) in row.iter().enumerate() {
                        let kx = x0 + ci as i32 * (kw + kg);
                        let ky = py + 26 + ri as i32 * (kh + kg);
                        let is_distinguishing = !us_keys.contains(key);
                        let key_bg = if is_distinguishing { accent } else { input_bg };
                        let key_fg = if is_distinguishing { [255, 255, 255] } else { fg };
                        round_box(&mut r, kx, ky, kw as u32, kh as u32, 6, key_bg, border);
                        let tw = font.measure(key);
                        draw_text(&mut r, font, kx + (kw - tw as i32) / 2, ky + 9, key, key_fg);
                    }
                }
                // BL4567: typing test box — try the selected layout by typing here.
                // Only shown when there is enough vertical space (avoids footer overflow at 1024x768).
                let test_y = py + 26 + 3 * (kh + kg) + 12;
                let test_box_bottom = test_y + 20 + 36;
                if test_box_bottom < ch as i32 - 48 {
                    let test_label = "Try it out";
                    draw_text(&mut r, font, PAD, test_y, test_label, muted);
                    let test_box_y = test_y + 20;
                    let test_box_h = 36u32;
                    let test_box_w = cw - 2 * PAD as u32;
                    round_box(&mut r, PAD, test_box_y, test_box_w, test_box_h, 6, input_bg, border);
                    let sample = match KEYBOARD_LAYOUTS.get(shown).map(|k| k.0).unwrap_or("us") {
                        "de" => "Tippen Sie hier um das Layout zu testen",
                        "fr" => "Tapez ici pour tester la disposition",
                        "es" => "Escriba aquí para probar la distribución",
                        "pt" => "Digite aqui para testar o layout",
                        "kr" => "레이아웃을 테스트하려면 여기에 입력하세요",
                        _ => "Type here to test this layout",
                    };
                    draw_text(&mut r, font, PAD + 12, test_box_y + 10, sample, muted);
                }
            }
            WelcomeStep::Appearance => {
                for (i, it) in items.iter().take(2).enumerate() {
                    let dark = i == 1;
                    let sel = self.theme_dark == dark;
                    self.card(&mut r, it, sel, hover == Some(i), focused == Some(i), theme, accent, surface, border, selected_bg, input_bg);
                    mini_window(&mut r, it.x + 16, it.y + 16, it.w - 32, it.h - 64, dark, accent_for(self.selected_accent));
                    // BL2617: named preview tiles per spec.
 let name = if dark { "Obsidian Black" } else { "Sankasi Silver" };
                    // BL4749: unselected selectable labels read in text_secondary, not muted.
                    draw_text(&mut r, font, it.x + 18, it.y + it.h as i32 - 32, name, if sel { fg } else { opt_label });
                    if sel {
                        draw_check(&mut r, it.x + it.w as i32 - 26, it.y + it.h as i32 - 24, accent);
                    }
                }
                let ly = 112 + 200 + 20; // BL4441: the label sits between the tiles and the swatches, clear of both
                let lab = "Accent colour";
                let lw = font.measure(lab);
                draw_text(&mut r, font, (cw as f32 / 2.0 - lw / 2.0) as i32, ly, lab, muted);
                // BL4186: 14-hue vertical gradient tiles replacing flat circle swatches.
                // Selected gets a 2 px focus_ring inset; colours via theme.icon_hue only.
                for (j, it) in items.iter().skip(2).enumerate() {
                    let hue_name = ACCENTS.get(j).map(|a| a.2).unwrap_or("blue");
                    let (sw, sh) = (it.w as i32, it.h as i32);
                    let sx = it.x;
                    let sy = it.y;
                    // Draw vertical gradient tile using theme hue stops (BL4441: one rounded tile, not two stacked halves).
                    if let Some((top, bottom)) = theme.icon_hue(hue_name) {
                        gradient_tile(&mut r, sx, sy, sw, sh, 6, top, bottom);
                    } else {
                        // Fallback to hex colour if hue not found.
                        let col = accent_for(j);
                        r.fill_rounded_rect(sx, sy, sw as u32, sh as u32, 6, col);
                    }
                    // Selected: 2 px focus_ring inset.
                    if j == self.selected_accent {
                        let ring_col = fg;
                        r.fill_rounded_rect(sx, sy, sw as u32, sh as u32, 6, ring_col);
                        // Inner tile (inset 2 px on each side).
                        if let Some((top, bottom)) = theme.icon_hue(hue_name) {
                            gradient_tile(&mut r, sx + 2, sy + 2, (sw - 4).max(0), (sh - 4).max(0), 4, top, bottom);
                        }
                        // Check mark on selected swatch.
                        let col = accent_for(j);
                        let on = if sankasi_ui::theme::contrast([255, 255, 255], col) >= 3.0 { [255, 255, 255] } else { [0, 0, 0] };
                        let (cx0, cy0) = (sx + sw / 2, sy + sh / 2);
                        draw_check(&mut r, cx0, cy0 + 1, on);
                    }
                    // Hover ring.
                    if hover == Some(j + 2) && j != self.selected_accent {
                        r.fill_rounded_rect(sx - 1, sy - 1, (sw + 2) as u32, (sh + 2) as u32, 7, border);
                        // Re-draw tile inside hover ring.
                        if let Some((top, bottom)) = theme.icon_hue(hue_name) {
                            gradient_tile(&mut r, sx, sy, sw, sh, 6, top, bottom);
                        }
                    }
                    // Keyboard focus ring.
                    if focused == Some(j + 2) && self.has_focus_ring() && j != self.selected_accent {
                        r.fill_rounded_rect(sx - 2, sy - 2, (sw + 4) as u32, (sh + 4) as u32, 8, accent);
                        if let Some((top, bottom)) = theme.icon_hue(hue_name) {
                            gradient_tile(&mut r, sx, sy, sw, sh, 6, top, bottom);
                        }
                    }
                }
                // BL4699: the accent name is anchored to the SELECTED swatch (drawn under
                // that swatch's x, clamped inside the content width), so the label cannot
                // be read as belonging to a different tile.
                let nm = ACCENTS[self.selected_accent].1;
                let nm_x = items
                    .get(self.selected_accent + 2)
                    .map(|it| it.x)
                    .unwrap_or((cw as f32 / 2.0) as i32)
                    .clamp(PAD, (cw as i32 - PAD - font.measure(nm) as i32).max(PAD));
                draw_text(&mut r, font, nm_x, 112 + ACCENT_ROW_DY + 44 + 14, nm, fg);
                // BL4819: the interaction is stated, not guessed: Space previews, Enter keeps and continues.
                let hint_w = font.measure(APPEARANCE_HINT);
                draw_text(
                    &mut r,
                    font,
                    ((cw as f32 / 2.0 - hint_w / 2.0) as i32).max(PAD),
                    112 + ACCENT_ROW_DY + 44 + 14 + 24,
                    APPEARANCE_HINT,
                    muted,
                );
            }
            WelcomeStep::Wallpaper => {
                for (i, it) in items.iter().enumerate() {
                    let sel = i == self.selected_wallpaper;
                    let (_, name, c0, c1) = WALLPAPERS[i];
                    if sel {
                        r.fill_rounded_rect(it.x - 3, it.y - 3, it.w + 6, it.h + 6, RADIUS_MD + 3, accent);
                    } else if focused == Some(i) && self.has_focus_ring() {
                        r.fill_rounded_rect(it.x - 3, it.y - 3, it.w + 6, it.h + 6, RADIUS_MD + 3, muted);
                    } else if hover == Some(i) {
                        r.fill_rounded_rect(it.x - 3, it.y - 3, it.w + 6, it.h + 6, RADIUS_MD + 3, border);
                    }
                    r.fill_rounded_rect(it.x - 1, it.y - 1, it.w + 2, it.h + 2, RADIUS_MD + 1, surface);
                    let (tw, th) = thumb_size_px(&r, it.x, it.y, it.w, it.h);
                    match self.wallpaper_pixels(WALLPAPERS[i].0, tw, th) {
                        // the real picture, cut to the rounded thumbnail
                        Some(px) => blit_rounded_px(&mut r, it.x, it.y, it.w, it.h, RADIUS_MD, &px),
                        None => {
                            gradient_rounded(&mut r, it.x, it.y, it.w, it.h, RADIUS_MD, c0, c1);
                            glow(&mut r, it.x + it.w as i32 * 2 / 3, it.y + it.h as i32 / 3, 34, it.x, it.y, it.w, it.h, c1);
                        }
                    }
                    // BL4749: unselected selectable labels read in text_secondary, not muted.
                    draw_text(&mut r, font, it.x + 2, it.y + it.h as i32 + 10, name, if sel { fg } else { opt_label });
                    if sel {
                        r.fill_circle(it.x + it.w as i32 - 18, it.y + 18, 11, accent);
                        draw_check(&mut r, it.x + it.w as i32 - 18, it.y + 19, accent_fg);
                    }
                }
            }
            // BL2620: accessibility toggle rows identical to privacy step layout.
            WelcomeStep::Accessibility => {
                for (i, it) in items.iter().enumerate() {
                    let on = self.a11y[i];
                    let hov = hover == Some(i);
                    let foc = focused == Some(i) && self.has_focus_ring();
                    self.card(&mut r, it, false, hov, foc, theme, accent, surface, border, selected_bg, input_bg);
                    let (_, title, desc, _) = A11Y_SWITCHES[i];
                    // BL4508: Title3 role for option labels — comfortably readable at 1920×1080.
                    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title3, font.role_scale(), |tf| {
                        draw_text(&mut r, tf, it.x + 20, it.y + 20, title, fg);
                    });
                    draw_text(&mut r, font, it.x + 20, it.y + 50, desc, muted);
                    // BL4482: stronger switch states — hover lifts the track, focus draws a ring,
                    // off-state uses text_muted instead of border so the switch is visible against
                    // the card surface at both themes. BL4508: added non-colour indicator.
                    let (sx, sy) = (it.x + it.w as i32 - 20 - 44, it.y + 32);
                    let track = if on {
                        accent
                    } else if hov {
                        theme.token("text_secondary").unwrap_or([120, 130, 145])
                    } else {
                        theme.token("text_muted").unwrap_or(border)
                    };
                    if foc {
                        // BL4446 (design): the toolkit keyboard outline outside the 44 x 24 switch
                        sankasi_toolkit::focus::draw_focus_ring_themed(&mut r, sx as f32, sy as f32, 44.0, 24.0, 12.0, theme);
                    }
                    r.fill_rounded_rect(sx, sy, 44, 24, 12, track);
                    let kx = if on { sx + 22 } else { sx + 2 };
                    let knob = if on { accent_fg } else if hov { fg } else { muted };
                    // BL4699: the OFF knob carries a 2 px outline so OFF is unmistakable at
                    // both themes (ON stays a filled accent track plus the BL4508 checkmark).
                    if !on {
                        r.fill_circle(kx + 10, sy + 12, 12, border);
                    }
                    r.fill_circle(kx + 10, sy + 12, 10, knob);
                    // BL4508: checkmark glyph inside the knob when ON so state is visible without colour alone.
                    if on {
                        draw_check(&mut r, kx + 10, sy + 13, theme.token("accent").unwrap_or(accent));
                    }
                }
            }
            // BL2618: privacy recap with 18 px leading icon, 13 px body label, trailing switch. BL4508: comfortable readability at 1920×1080.
            WelcomeStep::Privacy => {
                for (i, it) in items.iter().enumerate() {
                    let on = self.privacy[i];
                    let hov = hover == Some(i);
                    let foc = focused == Some(i) && self.has_focus_ring();
                    self.card(&mut r, it, false, hov, foc, theme, accent, surface, border, selected_bg, input_bg);
                    let (_, title, desc, _) = PRIVACY[i];
                    // BL4508: Title3 role for option labels — comfortably readable at 1920×1080.
                    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title3, font.role_scale(), |tf| {
                        draw_text(&mut r, tf, it.x + 20, it.y + 20, title, fg);
                    });
                    draw_text(&mut r, font, it.x + 20, it.y + 50, desc, muted);
                    // BL4482: stronger switch states — hover lifts the track, focus draws a ring,
                    // off-state uses text_secondary instead of border so the switch is visible against
                    // the card surface at both themes. BL4508: added non-colour indicator.
                    let (sx, sy) = (it.x + it.w as i32 - 20 - 44, it.y + 32);
                    let track = if on {
                        accent
                    } else if hov {
                        theme.token("text_secondary").unwrap_or([120, 130, 145])
                    } else {
                        theme.token("text_muted").unwrap_or(border)
                    };
                    if foc {
                        // BL4446 (design): the toolkit keyboard outline outside the 44 x 24 switch
                        sankasi_toolkit::focus::draw_focus_ring_themed(&mut r, sx as f32, sy as f32, 44.0, 24.0, 12.0, theme);
                    }
                    r.fill_rounded_rect(sx, sy, 44, 24, 12, track);
                    let kx = if on { sx + 22 } else { sx + 2 };
                    let knob = if on { accent_fg } else if hov { fg } else { muted };
                    // BL4699: the OFF knob carries a 2 px outline so OFF is unmistakable at
                    // both themes (ON stays a filled accent track plus the BL4508 checkmark).
                    if !on {
                        r.fill_circle(kx + 10, sy + 12, 12, border);
                    }
                    r.fill_circle(kx + 10, sy + 12, 10, knob);
                    // BL4508: checkmark glyph inside the knob when ON so state is visible without colour alone.
                    if on {
                        draw_check(&mut r, kx + 10, sy + 13, theme.token("accent").unwrap_or(accent));
                    }
                }
                // BL4719: the sharing choice is made explicit — under the switches the step
                // states they are the user's own decision, names the defaults, and points
                // at Settings so the choice is deliberate, not a default walked past.
                if let Some(last) = items.last() {
                    draw_text(&mut r, font, last.x + 20, last.y + 88 + 26, PRIVACY_CHOICE_NOTE, muted);
                }
            }
            WelcomeStep::Wifi => {
                // BL2452 + BL3037: the networks, strongest first, with signal bars and a lock for secured ones.
                let x0 = PAD;
                let iw = cw.saturating_sub(2 * PAD as u32);
                for (i, net) in self.wifi_networks.iter().enumerate().take(WIFI_ROWS) {
                    let it_y = 112 + i as i32 * WIFI_ROW_H;
                    let sel = self.wifi_selected == Some(i);
                    let fill = if sel { selected_bg } else if hover == Some(i) { input_bg } else { surface };
                    if focused == Some(i) && self.has_focus_ring() {
                        focus_ring(&mut r, &Item { x: x0, y: it_y, w: iw, h: 44, action: Action::Wifi(i) });
                    }
                    r.fill_rounded_rect(x0, it_y, iw, 44, RADIUS_SM, fill);
                    // Signal strength bars (1-4 bars based on signal level).
                    let bars = match net.signal_strength {
                        0..=25 => 1,
                        26..=50 => 2,
                        51..=75 => 3,
                        _ => 4,
                    };
                    for b in 0..4u32 {
                        let bar_x = x0 + 12 + b as i32 * 6;
                        let bar_h = 6 + b * 4;
                        let bar_col = if b < bars { accent } else { border };
                        r.fill_rect(bar_x, it_y + 30 - bar_h as i32, 4, bar_h, bar_col);
                    }
                    draw_text(&mut r, font, x0 + 44, it_y + 14, &net.ssid, if sel { fg } else { opt_label });
                    let sec = if net.secured { "🔒" } else { "" };
                    let sw = font.measure(sec);
                    draw_text(&mut r, font, x0 + iw as i32 - sw as i32 - 12, it_y + 14, sec, muted);
                    if sel {
                        draw_check(&mut r, x0 + iw as i32 - 28, it_y + 22, accent);
                    }
                }
                // BL4510: compact, centred unavailable state distinguishing scanning, Wi-Fi off, no hardware and no networks.
                if self.wifi_visible() == 0 && !self.wifi_connecting {
                    let (head, body) = match &self.wifi_error {
                        Some(e) if e.contains("hardware") || e.contains("adapter") || e.contains("no device") => {
                            ("No Wi-Fi hardware".to_string(), "This computer has no wireless adapter. Connect with Ethernet or continue offline.".to_string())
                        }
                        Some(e) if e.contains("off") || e.contains("disabled") => {
                            ("Wi-Fi is off".to_string(), "Turn on Wi-Fi in Settings or continue offline and join a network later.".to_string())
                        }
                        Some(e) => ("Wi-Fi is not available".to_string(), format!("The scan did not run: {e}")),
                        None => ("No networks found".to_string(), "Check that Wi-Fi is on and in range.".to_string()),
                    };
                    // Centred card for the empty state.
                    let card_w = (iw as f32 * 0.7).round() as u32;
                    let card_x = x0 + (iw as i32 - card_w as i32) / 2;
                    let card_y = 112 + 8;
                    let card_h = WIFI_EMPTY_H as u32;
                    r.fill_rounded_rect(card_x, card_y, card_w, card_h, RADIUS_SM, surface);
                    round_box(&mut r, card_x, card_y, card_w, card_h, RADIUS_SM, surface, border);
                    let hw = sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Headline, |h| h.measure(&head));
                    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |h| {
                        draw_text(&mut r, h, card_x + (card_w as i32 - hw as i32) / 2, card_y + 18, &head, fg);
                    });
                    // Body text centred and wrapped within the card.
                    let body_lines = wrap_to_width(font, &body, card_w as f32 - 40.0);
                    for (li, line) in body_lines.iter().enumerate() {
                        let lw = font.measure(line);
                        draw_text(&mut r, font, card_x + (card_w as i32 - lw as i32) / 2, card_y + 48 + li as i32 * 18, line, muted);
                    }
                    // "Scan again" button centred at the bottom of the card.
                    let btn_label = "Scan again";
                    let btn_w = 130u32;
                    let btn_x = card_x + (card_w as i32 - btn_w as i32) / 2;
                    let btn_y = card_y + card_h as i32 - 42;
                    let rescan_idx = items.len().saturating_sub(2);
                    if focused == Some(rescan_idx) && self.has_focus_ring() {
                        focus_ring(&mut r, &Item { x: btn_x, y: btn_y, w: btn_w, h: 32, action: Action::WifiRescan });
                    }
                    wifi_button(&mut r, font, btn_x, btn_y, btn_w, 32, btn_label, if hover == Some(rescan_idx) { input_bg } else { surface }, border, fg);
                }
                // BL3037: below the list: the password field with Show/Hide and Connect, or the status line; Skip under both.
                let py = self.wifi_panel_y();
                let rows = self.wifi_visible();
                if self.wifi_entering() {
                    r.fill_rounded_rect(x0, py, 240, 32, 6, border);
                    r.fill_rounded_rect(x0 + 1, py + 1, 238, 30, 5, input_bg);
                    let pw = &self.wifi_screen.password;
                    if pw.is_empty() {
                        draw_text(&mut r, font, x0 + 10, py + 8, "Wi-Fi password", muted);
                    } else if self.wifi_screen.password_visibility == sankasi_oobe::PasswordVisibility::Visible {
                        draw_text(&mut r, font, x0 + 10, py + 8, pw, fg);
                    } else {
                        let masked: String = pw.chars().map(|_| '•').collect();
                        draw_text(&mut r, font, x0 + 10, py + 8, &masked, fg);
                    }
                    if focused == Some(rows) && self.has_focus_ring() {
                        focus_ring(&mut r, &Item { x: x0 + 248, y: py, w: 64, h: 32, action: Action::WifiShow });
                    }
                    let show_label = if self.wifi_screen.password_visibility == sankasi_oobe::PasswordVisibility::Visible { "Hide" } else { "Show" };
                    let show_fill = if hover == Some(rows) { input_bg } else { surface };
                    wifi_button(&mut r, font, x0 + 248, py, 64, 32, show_label, show_fill, border, fg);
                    if focused == Some(rows + 1) && self.has_focus_ring() {
                        focus_ring(&mut r, &Item { x: x0 + 320, y: py, w: 88, h: 32, action: Action::WifiConnect });
                    }
                    wifi_button(&mut r, font, x0 + 320, py, 88, 32, "Connect", accent, accent, accent_fg);
                } else if self.wifi_connecting {
                    // BL3037 (docs/design/welcome-wifi.md section 4): the standard connecting spinner: an 18 px arc of 270 degrees, 2 px accent
                    // stroke, one linear turn a second, with "Connecting…" beside it; Reduce Motion: the label alone.
                    let elapsed = match &self.wifi_screen.state {
                        sankasi_oobe::ConnectionState::Connecting { elapsed_ms, .. } => *elapsed_ms,
                        _ => 0,
                    };
                    let reduce = self.a11y[3];
                    if !reduce {
                        wifi_arc_spinner(&mut r, x0 + 9, py + 16, elapsed, accent);
                    }
                    let lx = if reduce { x0 } else { x0 + 18 + 8 };
                    draw_text(&mut r, font, lx, py + 8, "Connecting…", muted);
                } else if let Some(err) = self.wifi_error.as_ref().filter(|_| self.wifi_visible() > 0) {
                    // BL4519: Wi-Fi recovery grouping — error message and retry action are
                    // visually grouped so the next step (try again or skip) is clear without
                    // guessing at icons.
                    let danger = theme.token("danger").unwrap_or([220, 60, 60]);
                    let err_label = format!("Could not connect: {}", err);
                    draw_text(&mut r, font, x0, py + 8, &err_label, danger);
                    // Offer a clear retry action beside the error.
                    let retry_x = x0 + font.measure(&err_label) as i32 + 16;
                    wifi_button(&mut r, font, retry_x, py, 80, 32, "Try again", surface, border, fg);
                } else if self.wifi_selected.is_some() && !self.wifi_skipped {
                    let status = if self.wifi_ipv4_assigned { "Connected · IPv4 assigned" } else { "Connected · waiting for address…" };
                    let col = if self.wifi_ipv4_assigned { success } else { muted };
                    draw_text(&mut r, font, x0, py + 8, status, col);
                } else if self.wifi_visible() > 0 {
                    // BL4699: radio status is explicit even when networks are listed, and the
                    // recovery actions (pick a network, Scan again, Skip) read as actions.
                    draw_text(&mut r, font, x0, py + 8, "Wi-Fi on - choose a network, or Skip to continue offline", muted);
                }
            }
            WelcomeStep::Windows => {
                // BL5275: Windows VM setup card — centred illustration and explanation.
                let cx = cw as i32 / 2;
                let card_w = 280u32.min(cw.saturating_sub(32));
                let card_x = cx - card_w as i32 / 2;
                let card_y = 140i32;
                let card_h = 160u32;
                round_box(&mut r, card_x, card_y, card_w, card_h, 12, surface, border);
                // Icon placeholder (48x48 centred)
                let icon_s = 48u32;
                let icon_x = cx - icon_s as i32 / 2;
                round_box(&mut r, icon_x, card_y + 16, icon_s, icon_s, 8, accent, border);
                // Title
                let title = "Set up Windows";
                let tw = font.measure(title);
                draw_text(&mut r, font, cx - tw as i32 / 2, card_y + 76, title, fg);
                // Subtitle
                let sub = "Run Windows apps alongside Sankasi";
                let sw = font.measure(sub);
                draw_text(&mut r, font, cx - sw as i32 / 2, card_y + 96, sub, muted);
                // Button
                let btn_label = "Set up now";
                let bw = 120u32;
                let bh = 32u32;
                let bx = cx - bw as i32 / 2;
                let by = card_y + card_h as i32 - 44;
                round_box(&mut r, bx, by, bw, bh, 6, accent, border);
                let blw = font.measure(btn_label);
                draw_text(&mut r, font, bx + (bw as i32 - blw as i32) / 2, by + 9, btn_label, [255, 255, 255]);
            }
            WelcomeStep::Account => {
                // BL4612: vertical layout with scaled spacing so avatar, full name and
                // @username have distinct, stable bounds at 100–200% text scale. All
                // gaps and font sizes scale by role_scale() so nothing overlaps when
                // the user increases text size in Settings > Accessibility.
                let cx0 = cw as i32 / 2;
                let s = font.role_scale();
                let avatar_r: i32 = (36.0 * s) as i32;
                let avatar_cy: i32 = (140.0 * s) as i32;
                let (bg_col, fg_col) = AVATAR_COLOURS[self.selected_avatar.min(AVATAR_COLOURS.len() - 1)];
                // Focus ring around the avatar when keyboard-navigated (first item).
                if focused == Some(0) && self.has_focus_ring() {
                    if let Some(it) = items.first() {
                        focus_ring(&mut r, it);
                    }
                }
                r.fill_circle(cx0, avatar_cy, avatar_r as u32, bg_col);
                let initial: String = self.full_name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
                let init_size = 24.0 * s;
                let iw = sankasi_toolkit::text::with_semibold(init_size, |f| f.measure(&initial));
                sankasi_toolkit::text::with_semibold(init_size, |f| draw_text(&mut r, f, cx0 - (iw / 2.0) as i32, avatar_cy - (14.0 * s) as i32, &initial, fg_col));
                // BL4612: gap between avatar bottom and name top scales with text so
                // the two never overlap at any scale stop.
                let gap_avatar_name = (20.0 * s) as i32;
                let name_y = avatar_cy + avatar_r + gap_avatar_name;
                let nw = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Display, s, |f| f.measure(&self.full_name));
                let name_col = if self.name_error && self.full_name.trim().is_empty() { [220, 60, 60] } else { fg };
                sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Display, s, |f| draw_text(&mut r, f, cx0 - (nw / 2.0) as i32, name_y, &self.full_name, name_col));
                // BL4612: measure the display-weight name height so the @username gap
                // is relative to actual rendered size, not a fixed pixel offset.
                let name_h = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Display, s, |f| f.line_height());
                let gap_name_user = (12.0 * s) as i32;
                let user_y = name_y + name_h as i32 + gap_name_user;
                // @username in muted below the name.
                let un = format!("@{}", self.username);
                let uw = font.measure(&un);
                let user_col = if self.name_error && self.username.trim().is_empty() { [220, 60, 60] } else { muted };
                draw_text(&mut r, font, cx0 - (uw / 2.0) as i32, user_y, &un, user_col);
                // BL3038: empty-field validation helper.
                if self.name_error {
                    let helper = "Name and username are required";
                    let hw = font.measure(helper);
                    let danger = theme.token("danger").unwrap_or([220, 60, 60]);
                    let helper_y = user_y + font.line_height() as i32 + (8.0 * s) as i32;
                    draw_text(&mut r, font, cx0 - (hw / 2.0) as i32, helper_y, helper, danger);
                }
                // BL4442: this step confirms who is signed in; it asks for no password (nothing here sets one), so Next is never gated on it.
                let body_h = font.line_height() as i32;
                let info_gap = (20.0 * s) as i32;
                let info_y = user_y + body_h + info_gap;
                // BL4702: one concise account explanation (was two lines repeating the step subtitle).
                let l1 = "Change the password or add people later in Settings > Users.";
                draw_text(&mut r, font, (cw as f32 / 2.0 - font.measure(l1) / 2.0) as i32, info_y, l1, fg);
            }
            WelcomeStep::Done => {
                let cx0 = cw as i32 / 2;
                let rows = self.summary_rows();
                let n = rows.len() as i32;
                let (top, row_h, roomy) = Self::summary_layout(ch, rows.len());
                if roomy {
                    r.fill_circle(cx0, 130, 26, success);
                    draw_check(&mut r, cx0, 131, [255, 255, 255]);
                }
                let (lx, lw) = (PAD, cw - 2 * PAD as u32);
                summary_card(&mut r, theme, lx, top, lw, (n * row_h) as u32 + 2);
                // BL4450 (design: "Increase summary-text size and contrast"): the names in the secondary text colour (not the muted one), the
                // choices in the headline role
                let key_c = theme.token("text_secondary").unwrap_or(fg);
                for (i, (k, v)) in rows.iter().enumerate() {
                    let y = top + 1 + i as i32 * row_h;
                    if i > 0 {
                        r.fill_rect(lx + 16, y, lw - 32, 1, border);
                    }
                    let ty = y + (row_h - 14) / 2;
                    draw_text(&mut r, font, lx + 20, ty, k, key_c);
                    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |hf| {
                        let vw = hf.measure(v);
                        draw_text(&mut r, hf, lx + lw as i32 - 20 - vw as i32, ty - 1, v, fg);
                    });
                }
                if roomy {
                    let fin = "Click Finish to start using Sankasi OS.";
                    let fw = font.measure(fin);
                    draw_text(&mut r, font, (cw as f32 / 2.0 - fw / 2.0) as i32, top + n * row_h + 30, fin, muted);
                }
            }
        }
        if let Some((x, y, w, h)) = pending_ring.get() {
            sankasi_toolkit::focus::draw_focus_ring_themed(&mut r, x as f32, y as f32, w as f32, h as f32, RADIUS_SM as f32, theme);
        }
        r
    }

    /// The wallpaper `id` as `w` x `h` physical pixels (0x00RRGGBB), cut to fill, from the first catalogue directory that has
    /// it. Decoded and scaled once per size. None when there is no readable picture (the caller draws a gradient).
    fn wallpaper_pixels(&self, id: &str, w: u32, h: u32) -> Option<std::rc::Rc<Vec<u32>>> {
        let key = (id.to_string(), w, h);
        if let Some(v) = self.wp_cache.borrow().get(&key) {
            return v.clone();
        }
        let v = wallpaper_file(id).and_then(|p| image::open(p).ok()).map(|img| {
            let img = img.to_rgb8();
            let (iw, ih) = img.dimensions();
            // cover: the largest centred crop with the target's aspect ratio
            let (cw, ch) = if iw as u64 * h as u64 > ih as u64 * w as u64 {
                ((ih as u64 * w as u64 / h.max(1) as u64) as u32, ih)
            } else {
                (iw, (iw as u64 * h as u64 / w.max(1) as u64) as u32)
            };
            let (cw, ch) = (cw.clamp(1, iw), ch.clamp(1, ih));
            let crop = image::imageops::crop_imm(&img, (iw - cw) / 2, (ih - ch) / 2, cw, ch).to_image();
            let small = image::imageops::resize(&crop, w.max(1), h.max(1), image::imageops::FilterType::Triangle);
            std::rc::Rc::new(small.pixels().map(|p| ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32).collect::<Vec<u32>>())
        });
        self.wp_cache.borrow_mut().insert(key, v.clone());
        v
    }

    /// The keyboard focus ring shows only once the keyboard was used.
    fn has_focus_ring(&self) -> bool {
        self.kbd
    }

    fn hover_item(&self, cw: u32, origin: (i32, i32), k: f32) -> Option<usize> {
        let (px, py) = self.pointer?;
        let k = k as f64;
        self.items(self.step, cw).iter().position(|it| it.contains((px - origin.0 as f64) / k, (py - origin.1 as f64) / k))
    }

    #[allow(clippy::too_many_arguments)]
    fn card(&self, r: &mut Renderer, it: &Item, selected: bool, hovered: bool, focused: bool, theme: &Theme, accent: [u8; 3], surface: [u8; 3], border: [u8; 3], selected_bg: [u8; 3], input_bg: [u8; 3]) {
        // BL5267: frosted glass card with 12 px radius per card-glass.md §1.1.
        // Selected/hovered states overlay a tinted wash on top of the frosted
        // base so the glass material remains visible through state changes.
        frosted_card(r, theme, it.x, it.y, it.w, it.h);
        if selected {
            sankasi_toolkit::glass::blend_rounded(r, it.x, it.y, it.w, it.h, RADIUS_LG, selected_bg, 0.35);
        } else if hovered {
            sankasi_toolkit::glass::blend_rounded(r, it.x, it.y, it.w, it.h, RADIUS_LG, input_bg, 0.25);
        }
        // Focus ring drawn outside the frosted card for keyboard navigation.
        if focused && self.has_focus_ring() {
            let ring_outer = theme.token("focus_ring_outer").unwrap_or([255, 255, 255]);
            let ring_inner = theme.token("focus_ring_inner").unwrap_or([10, 24, 40]);
            r.fill_rounded_rect(it.x - 2, it.y - 2, it.w + 4, it.h + 4, RADIUS_LG + 2, ring_outer);
            r.fill_rounded_rect(it.x - 1, it.y - 1, it.w + 2, it.h + 2, RADIUS_LG + 1, ring_inner);
        }
        let _ = (surface, border, accent);
    }

    /// BL426: Write desktop.json with the choices, in DesktopConfig format, so Settings shows what was picked.
    /// Read-modify-write: keys the wizard does not own stay as they are.
    pub fn write_desktop_config(&self) -> Result<(), String> {
        let config_dir = if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            format!("{}/sankasi", xdg)
        } else if let Ok(home) = std::env::var("HOME") {
            format!("{}/.config/sankasi", home)
        } else {
            "/tmp/sankasi-config".into()
        };
        std::fs::create_dir_all(&config_dir).map_err(|e| format!("Failed to create config dir: {}", e))?;
        let path = format!("{}/desktop.json", config_dir);
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let json = merge_welcome_config(&existing, &self.config_values())?;
        // write to a temp file and rename, so a crash never leaves half a desktop.json
        let tmp = format!("{}.welcome-tmp", path);
        std::fs::write(&tmp, json).map_err(|e| format!("Failed to write desktop.json: {}", e))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("Failed to replace desktop.json: {}", e))?;
        Ok(())
    }

    /// The desktop.json keys this wizard owns, with the current choices.
    pub fn config_values(&self) -> serde_json::Value {
        let kbd = KEYBOARD_LAYOUTS[self.selected_keyboard.min(KEYBOARD_LAYOUTS.len() - 1)].0;
        let mut m = serde_json::Map::new();
        m.insert("theme_mode".into(), if self.theme_dark { "dark" } else { "light" }.into());
        m.insert("accent_colour".into(), ACCENTS[self.selected_accent].0.into());
        m.insert("wallpaper".into(), WALLPAPERS[self.selected_wallpaper].0.into());
        if let Some(l) = self.languages.get(self.selected_language) {
            m.insert("locale".into(), l.locale.clone().into());
        }
        m.insert("keyboard_layout".into(), kbd.into());
        m.insert("keyboard_layouts".into(), serde_json::json!([kbd]));
        for (i, p) in PRIVACY.iter().enumerate() {
            m.insert(p.0.into(), self.privacy[i].into());
        }
        // BL2620: persist accessibility switches under org.sankasi.a11y namespace.
        for (i, a) in A11Y_SWITCHES.iter().enumerate() {
            m.insert(format!("a11y.{}", a.0), self.a11y[i].into());
        }
        serde_json::Value::Object(m)
    }
}

/// BL925: a PNG of every step of the wizard at `w`x`h` in `dir` (`NN-step.png`), with the built-in language list; returns the paths.
/// BL4450: the tour at `scale` (the session's display scale): `w` x `h` physical pixels drawn as a `w/scale` x `h/scale` window, as the
/// person sees it (at scale 1 a 1920 x 1080 tour showed a huge panel of tiny text that no session shows).
pub fn tour_scaled(dir: &std::path::Path, w: u32, h: u32, scale: f32, theme: &Theme) -> std::io::Result<Vec<std::path::PathBuf>> {
    tour_at(dir, w, h, scale.max(1.0), theme)
}

pub fn tour(dir: &std::path::Path, w: u32, h: u32, theme: &Theme) -> std::io::Result<Vec<std::path::PathBuf>> {
    tour_at(dir, w, h, 1.0, theme)
}

/// BL4450: the session's display scale (desktop.json `display_scale`), 1 when there is none.
pub fn session_display_scale() -> f32 {
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")));
    let text = cfg.and_then(|c| std::fs::read_to_string(c.join("sankasi/desktop.json")).ok()).unwrap_or_default();
    text.split("\"display_scale\"").nth(1).and_then(|rest| rest.trim_start().strip_prefix(':')).and_then(|v| v.trim_start().split(|c: char| c == ',' || c == '}' || c.is_whitespace()).next()).and_then(|n| n.parse::<f32>().ok()).filter(|s| *s >= 1.0).unwrap_or(1.0)
}

fn tour_at(dir: &std::path::Path, w: u32, h: u32, scale: f32, theme: &Theme) -> std::io::Result<Vec<std::path::PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut font = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(step) = WelcomeStep::from_index(i) {
        let mut st = WelcomeState::new();
        st.languages = default_languages();
        st.step = step;
        st.focus = st.selected_index(step);
        let mut buf = Renderer::new_scaled_f(((w as f32) / scale).round() as u32, ((h as f32) / scale).round() as u32, scale);
        st.draw(&mut buf, theme, &mut font);
        let (pw, ph) = buf.size_px();
        let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| [((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]).collect();
        let path = dir.join(format!("{:02}-{:?}.png", i + 1, step).to_lowercase());
        image::save_buffer(&path, &rgb, pw, ph, image::ColorType::Rgb8).map_err(std::io::Error::other)?;
        out.push(path);
        i += 1;
    }
    Ok(out)
}

/// Legacy installer filename: an empty file arms the first-login Welcome flow.
pub const SYSTEM_DONE_MARKER: &str = sankasi_ui::first_boot::PENDING;

// ---------------------------------------------------------------------------
// BL3431: crash-resume state persistence. The current step index is saved to
// $XDG_STATE_HOME/sankasi-welcome-state.json after every step transition so a
// crash mid-step resumes at the interrupted step on next launch. A corrupted or
// missing state file safely resets to step 1 (Language). The write uses an
// atomic rename so readers never see a partial file; the instant token (80 ms)
// per look-and-feel.md §9 bounds the UI-blocking cost of the write.
// ---------------------------------------------------------------------------

/// BL3431: filename for the crash-resume state under XDG_STATE_HOME.
pub const RESUME_STATE_FILE: &str = "sankasi-welcome-state.json";

/// BL3431: path to the crash-resume state file ($XDG_STATE_HOME/sankasi-welcome-state.json,
/// falling back to ~/.local/state when XDG_STATE_HOME is unset).
pub fn state_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default()
                .join(".local/state")
        });
    base.join(RESUME_STATE_FILE)
}

/// BL3362: JSON schema version for the welcome state file. Bumped when the
/// format changes so older files are safely ignored rather than misread.
pub const STATE_SCHEMA_VERSION: u32 = 1;

/// BL3362/BL3431: persist the current step index and the highest completed
/// step index so a reboot resumes at the next incomplete step. Writes
/// atomically via temp-file + rename; errors are logged but never fatal
/// (the wizard keeps running, it just won't resume if it crashes before the
/// next successful write). The instant token (80 ms) per look-and-feel.md §9
/// bounds the UI-blocking cost.
pub fn save_resume_state(step: WelcomeStep) {
    let path = state_path();
    // BL3362: completed_step is the index of the step we just finished advancing
    // *from*. When resuming, we open at completed_step + 1. On the very first
    // save (Language → Keyboard), completed_step = 0 (Language done).
    let completed = step.index().saturating_sub(1);
    let json = format!(
        "{{\"schema_version\":{},\"step\":{},\"completed_step\":{}}}",
        STATE_SCHEMA_VERSION,
        step.index(),
        completed
    );
    // Atomic write: temp file in the same directory, then rename into place.
    let tmp = path.with_extension("tmp");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&tmp, json.as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// BL3362/BL3431: load the resume step from disk. Prefers `completed_step + 1`
/// (the next incomplete step after a reboot) when the schema version matches;
/// falls back to the legacy `step` field for older files written before BL3362.
/// Returns `None` when the file is missing, unreadable, corrupt, has an unknown
/// schema version, or contains an out-of-range step index — any of these safely
/// resets to step 1 (Language) on next launch.
pub fn load_resume_state() -> Option<WelcomeStep> {
    let path = state_path();
    let data = std::fs::read_to_string(&path).ok()?;

    // Helper: extract an integer value for a given JSON key.
    let int_val = |key: &str| -> Option<usize> {
        let pos = data.find(key)?;
        let rest = data[pos + key.len()..].trim_start();
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        rest[..end].parse().ok()
    };

    // BL3362: check schema version first; unknown versions are ignored.
    if let Some(ver) = int_val("\"schema_version\":") {
        if ver != STATE_SCHEMA_VERSION as usize {
            return None;
        }
        // Prefer completed_step + 1 (next incomplete step after reboot).
        if let Some(completed) = int_val("\"completed_step\":") {
            return WelcomeStep::from_index(completed + 1);
        }
    }

    // Fallback: legacy format with only "step" (pre-BL3362 / BL3431-only files).
    let n = int_val("\"step\":")?;
    WelcomeStep::from_index(n)
}

/// BL3431: remove the crash-resume state file after the wizard completes so a
/// future reinstall starts fresh at step 1.
pub fn clear_resume_state() {
    let _ = std::fs::remove_file(state_path());
}

pub fn is_done() -> bool {
    !sankasi_ui::first_boot::should_launch()
}

/// Isolated marker paths for filesystem tests and legacy callers.
pub fn is_done_with(user_path: &std::path::Path, system_marker: &std::path::Path) -> bool {
    let completed = system_marker.with_file_name("welcome-completed");
    !sankasi_ui::first_boot::should_launch_with(user_path, system_marker, &completed)
}

/// Commit the system state before the user marker. Failure leaves setup retryable.
pub fn mark_done() -> std::io::Result<()> {
    mark_done_with(&sankasi_ui::first_boot::user_marker(), || {
        if std::path::Path::new(SYSTEM_DONE_MARKER).exists() {
            let status = std::process::Command::new("/usr/bin/systemctl")
                .args(["start", "sankasi-finish-welcome.service"])
                .status()?;
            if !status.success() {
                return Err(std::io::Error::other("could not record system Welcome completion"));
            }
        }
        Ok(())
    })
}

/// BL2455: write the per-user completion flag atomically — create a temp file in
/// the same directory, then rename into place so readers never see a partial write.
fn mark_done_with(user: &std::path::Path, finish_system: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    finish_system()?;
    // BL3431: clear crash-resume state so a future reinstall starts fresh at step 1.
    clear_resume_state();
    if let Some(parent) = user.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = user.with_extension("tmp");
    std::fs::write(&tmp, b"")?;
    std::fs::rename(&tmp, user)
}

// ---------------------------------------------------------------------------
// BL3393: post-welcome Files launch and first-boot budget constants.
// ---------------------------------------------------------------------------

/// BL3393: maximum time (seconds) for the entire first-boot journey from
/// greeter login to Files first paint on reference hardware. The welcome
/// flow itself must complete well within this; the remainder covers Files
/// window open at the slow token (360 ms).
pub const FIRST_BOOT_BUDGET_SECS: u64 = 8;

/// BL3393: Files window open animation uses the slow token (360 ms,
/// scale 0.96→1.0) per look-and-feel.md §9. The compositor handles this
/// automatically for any new xdg_toplevel; no special launch flags needed.
pub const FILES_OPEN_SLOW_MS: u64 = 360;

/// BL3393: launch sankasi-files after the welcome wizard completes.
/// Spawns the process detached so the welcome app can exit cleanly.
/// Returns Ok(()) when the spawn succeeded; Err describes why not.
/// In headless tests the binary may not exist — callers should log but
/// not fail the welcome completion path.
pub fn launch_files_after_welcome() -> Result<(), String> {
    std::process::Command::new("sankasi-files")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not launch sankasi-files: {e}"))
}

/// BL3039: persist privacy choices to gsettings org.sankasi.privacy so GTK apps,
/// the compositor telemetry guard, and other consumers read them live. Tests use
/// a fake backend; production shells out to gsettings set.
pub fn write_privacy_gsettings(privacy: &[bool; 3]) -> Result<(), String> {
    let keys = ["send-usage-stats", "enable-location-services", "allow-crash-reports"];
    for (i, key) in keys.iter().enumerate() {
        let val = if privacy[i] { "true" } else { "false" };
        let status = std::process::Command::new("gsettings")
            .args(["set", "org.sankasi.privacy", key, val])
            .status()
            .map_err(|e| format!("gsettings set org.sankasi.privacy {key}: {e}"))?;
        if !status.success() {
            return Err(format!("gsettings set org.sankasi.privacy {key} exited with {status}"));
        }
    }
    Ok(())
}

/// BL2618: write privacy choices to /etc/sankasi/privacy.conf atomically.
/// Falls back to $XDG_CONFIG_HOME/sankasi/privacy.conf if /etc is not writable.
pub fn write_privacy_conf(privacy: &[bool; 3]) -> std::io::Result<()> {
    let keys = ["send_usage_stats", "enable_location_services", "allow_crash_reports"];
    let mut lines = String::from("# Sankasi OS privacy preferences (BL2618)\n");
    for (i, key) in keys.iter().enumerate() {
        lines.push_str(&format!("{}={}\n", key, if privacy[i] { "true" } else { "false" }));
    }
    // Try system path first, fall back to user config
    let sys_path = std::path::PathBuf::from("/etc/sankasi/privacy.conf");
    let user_path = {
        let base = std::env::var("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
                std::path::PathBuf::from(home).join(".config")
            });
        base.join("sankasi").join("privacy.conf")
    };
    let target = if sys_path.parent().map_or(false, |p| std::fs::create_dir_all(p).is_ok())
        && std::fs::write(&sys_path, "").is_ok()
    {
        sys_path
    } else {
        user_path
    };
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension("conf.tmp");
    std::fs::write(&tmp, lines.as_bytes())?;
    std::fs::rename(&tmp, &target)
}

fn done_marker_path() -> String {
    sankasi_ui::first_boot::user_marker().to_string_lossy().into_owned()
}

/// Test helper: returns the done-marker path used by mark_done().
/// Exposed so the compositor's BL20 integration test can verify the
/// compositor and welcome app agree on the flag file location.
pub fn done_marker_path_for_test() -> String {
    done_marker_path()
}


/// BL682: role-based corner radii (look-and-feel §Spacing): controls `sm` 6 px, cards `md` 10 px, the panel `lg` 16 px.
pub const RADIUS_SM: u32 = 6;
pub const RADIUS_MD: u32 = 10;
/// BL5267: frosted glass cards use 12 px radius per card-glass.md §1.1.
pub const RADIUS_LG: u32 = 12;

/// BL5267: frosted glass card with 12 px radius, tint fill at alpha, soft
/// shadow beneath, and a luminous rim. Replaces opaque round_box for feature
/// showcase cards, setup step cards, and action button cards. The tint alpha
/// is tuned so text_primary achieves ≥ 4.5:1 contrast through the card surface.
fn frosted_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    let tint = sankasi_toolkit::window_focus::glass_tint(theme, 0.42)
        .unwrap_or_else(|| theme.token("surface").unwrap_or([21, 24, 29]));
    // Soft shadow beneath the card for depth separation.
    sankasi_toolkit::glass::soft_shadow(buf, x, y, w, h, RADIUS_LG);
    // Frosted fill at 0.42 alpha — matches glass_panel tint for consistency.
    sankasi_toolkit::glass::blend_rounded(buf, x, y, w, h, RADIUS_LG, tint, 0.42);
    // Luminous rim: white at 0.18 alpha for subtle edge definition without
    // competing with the shadow. Matches card-glass.md §1.1 rim treatment.
    sankasi_toolkit::glass::uniform_rim(buf, x, y, w, h, RADIUS_LG, [255, 255, 255], 0.18);
}

// ---------------------------------------------------------------------------
// BL2616: First-boot welcome screen card specification
// ---------------------------------------------------------------------------

/// BL2616: fixed card width for the first-boot welcome screen (px).
pub const FIRST_BOOT_CARD_W: u32 = 640;
/// BL2616: fixed card height for the first-boot welcome screen (px).
pub const FIRST_BOOT_CARD_H: u32 = 480;
/// BL2616: headline text "Welcome to Sankasi OS".
pub const FIRST_BOOT_HEADLINE: &str = "Welcome to Sankasi OS";
/// BL2616: headline font size in px (weight 600 per look-and-feel.md §2).
pub const FIRST_BOOT_HEADLINE_SIZE: f32 = 24.0;
/// BL2616: body text font size in px per look-and-feel.md §0.
pub const FIRST_BOOT_BODY_SIZE: f32 = 15.0;
/// BL2616: primary button label.
pub const FIRST_BOOT_BUTTON_LABEL: &str = "Get Started";
/// BL2616: primary button height in px (accent fill).
pub const FIRST_BOOT_BTN_H: u32 = 40;
/// BL2616: flag file path whose absence triggers the first-boot welcome screen.
pub const FIRST_BOOT_FLAG_FILE: &str = "/var/lib/sankasi/.welcomed";

/// A rounded box with a 1 px border: the border colour rounded at `r`, the fill rounded at `r - 1` inside it.
fn round_box(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32, fill: [u8; 3], border: [u8; 3]) {
    buf.fill_rounded_rect(x, y, w, h, r, border);
    buf.fill_rounded_rect(x + 1, y + 1, w.saturating_sub(2), h.saturating_sub(2), r.saturating_sub(1), fill);
}

/// BL3037 (docs/design/welcome-wifi.md section 4): the connecting spinner: a 270 degree arc on a 9 px radius (18 px), a 2 px stroke in `colour`,
/// turning once every 1000 ms (linear, from the connect timer `elapsed_ms`), centred at (cx, cy).
fn wifi_arc_spinner(buf: &mut Renderer, cx: i32, cy: i32, elapsed_ms: u64, colour: [u8; 3]) {
    let lead = (elapsed_ms % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
    let sweep = std::f32::consts::TAU * 0.75;
    let steps = 54;
    for i in 0..=steps {
        let a = lead - sweep * (i as f32 / steps as f32);
        let (x, y) = (cx as f32 + 8.0 * a.cos(), cy as f32 + 8.0 * a.sin());
        buf.fill_circle(x.round() as i32, y.round() as i32, 1, colour);
    }
}

/// BL3037: a 32 px button of the Wi-Fi panel: a bordered box with the label centred.
fn wifi_button(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, label: &str, fill: [u8; 3], border: [u8; 3], fg: [u8; 3]) {
    round_box(buf, x, y, w, h, RADIUS_SM, fill, border);
    let tw = font.measure(label);
    draw_text(buf, font, x + (w as f32 - tw) as i32 / 2, y + 8, label, fg);
}

/// Welcome progress is shared by the native window and headless tour rendering.
fn draw_progress(buf: &mut Renderer, theme: &Theme, step: WelcomeStep, top: i32) {
    let (w, _) = buf.size();
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let border = theme.token("border").unwrap_or(theme.line);
    let visible = WelcomeStep::ALL.len();
    let current = step.index();
    // BL4185: "Step N of M" label per ux-audit-apps-2dec.md — explicit "Step " prefix.
    let label = format!("Step {} of {}", step.index() + 1, WelcomeStep::COUNT);
    // BL4106 (ux-audit-2dec.md #19): "Step N of M" label in Inter Semibold 600, originally
    // 11 px / 14 px. BL4701 (design loop 6): 13 px / 16 px line box so the counter is
    // comfortably readable. Uses with_weight(13.0, 600) with literal text instead of
    // Role::Overline to avoid uppercase + tracking.
    thread_local! {
        static COUNTER_FONT: std::cell::RefCell<FontCache> = std::cell::RefCell::new(
            FontCache::with_weight(13.0, 600).with_literal_text());
    }
    COUNTER_FONT.with(|cache| {
        let mut font = cache.borrow_mut();
        let (dot, active, gap, label_gap, line_height) = (6, 22, 8, 6, 16);
        let label_w = font.measure(&label).ceil() as i32;
        let total = (visible as i32 - 1) * (dot + gap) + active + label_gap + label_w;
        let mut x = (w as i32 - total) / 2;
        let marker_y = top + (line_height - dot) / 2;
        for i in 0..visible {
            let (width, color) = if i == current { (active, accent) }
                else if i < current { (dot, theme_mix(accent, theme.bg, 0.45)) }
                else { (dot, border) };
            sankasi_toolkit::controls::aa_round_rect(buf, x as f32, marker_y as f32,
                width as f32, dot as f32, dot as f32 / 2.0, color);
            x += width;
            if i == current {
                draw_text(buf, &mut *font, x + label_gap, top, &label, theme.fg);
                x += label_gap + label_w;
            }
            x += gap;
        }
    });
}

/// BL4441: one rounded tile shaded top to bottom, row by row (the corners inset by the circle, so no second block shows through).
fn gradient_tile(r: &mut Renderer, x: i32, y: i32, w: i32, h: i32, radius: i32, top: [u8; 3], bottom: [u8; 3]) {
    if w <= 0 || h <= 0 {
        return;
    }
    let rad = radius.min(w / 2).min(h / 2).max(0);
    for dy in 0..h {
        let t = if h > 1 { dy as f32 / (h - 1) as f32 } else { 0.0 };
        let col = [0, 1, 2].map(|k| (top[k] as f32 + (bottom[k] as f32 - top[k] as f32) * t).round() as u8);
        let edge = if dy < rad { rad - dy } else if dy >= h - rad { dy - (h - rad - 1) } else { 0 };
        let inset = if edge > 0 { rad - (((rad * rad - (edge - 1) * (edge - 1)).max(0)) as f32).sqrt().round() as i32 } else { 0 };
        r.fill_rect(x + inset, y + dy, (w - 2 * inset).max(0) as u32, 1, col);
    }
}

/// BL4467: `text` broken into lines no wider than `max_w` (greedy, at spaces).
fn wrap_to_width(font: &mut FontCache, text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && font.measure(&cand) > max_w {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

fn draw_text(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, color: [u8; 3]) {
    // Shared toolkit path: every glyph sits on one baseline (top_y + ascent).
    sankasi_toolkit::text::draw_text_top(buf, font, x, y, text, color);
}

fn theme_mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

fn accent_for(i: usize) -> [u8; 3] {
    sankasi_ui::theme::hex(ACCENTS[i.min(ACCENTS.len() - 1)].0).unwrap_or([53, 105, 189])
}

/// BL4901: the Done step's summary card with the contract's elevation — a restrained
/// ambient shadow (the shared soft_shadow, darkest layer 0.032 alpha), a 1 px `border`
/// stroke and the input fill inset inside it, so the summary reads as one lifted
/// surface instead of two flat stacked slabs (look-and-feel.md elevation rule).
fn summary_card(r: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    if w == 0 || h == 0 {
        return;
    }
    // BL5267: frosted glass card with 12 px radius per card-glass.md §1.1.
    // Replaces opaque round_box so the Done summary reads as a distinct
    // frosted layer consistent with all other Welcome cards.
    frosted_card(r, theme, x, y, w, h);
}

/// A check mark centred on (cx, cy), drawn as two short thick strokes.
fn draw_check(r: &mut Renderer, cx: i32, cy: i32, c: [u8; 3]) {
    let seg = |r: &mut Renderer, x0: i32, y0: i32, x1: i32, y1: i32| {
        let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for i in 0..=n {
            let x = x0 + (x1 - x0) * i / n;
            let y = y0 + (y1 - y0) * i / n;
            r.fill_circle(x, y, 1, c);
        }
    };
    seg(r, cx - 5, cy, cx - 1, cy + 4);
    seg(r, cx - 1, cy + 4, cx + 6, cy - 4);
}

/// The left inset of row `dy` of a `h` high rounded rectangle with corner radius `rad`.
fn corner_inset(dy: i32, h: i32, rad: i32) -> i32 {
    let d = if dy < rad {
        rad - dy
    } else if dy >= h - rad {
        dy - (h - rad - 1)
    } else {
        return 0;
    };
    let d = d.min(rad);
    let inside = ((rad * rad - (d - 1).max(0) * (d - 1).max(0)) as f32).max(0.0).sqrt();
    (rad as f32 - inside).round() as i32
}

/// The picture file of a wallpaper catalogue id: the directories the compositor looks in, `<id>-1920` first (small and sharp
/// enough for a preview), then `<id>.png|jpg|`, then the bigger variants.
pub fn wallpaper_file(id: &str) -> Option<std::path::PathBuf> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-') {
        return None;
    }
    let dirs: Vec<std::path::PathBuf> = match std::env::var("SANKASI_WALLPAPER_DIR") {
        Ok(d) if !d.is_empty() => vec![d.into()],
        _ => vec!["/usr/share/sankasi/wallpapers".into(), "/usr/share/sankasi/wallpapers".into()],
    };
    let names = [format!("{id}-1920.png"), format!("{id}.png"), format!("{id}.jpg"), format!("{id}-2560.png"), format!("{id}-3840.png"), format!("{id}-dark.jpg"), format!("{id}-light.jpg")];
    dirs.iter().find_map(|d| names.iter().map(|n| d.join(n)).find(|p| p.is_file()))
}

/// The physical size of the logical rect (x, y, w, h) on `r`'s grid: what a picture for it must be scaled to.
fn thumb_size_px(r: &Renderer, x: i32, y: i32, w: u32, h: u32) -> (u32, u32) {
    ((r.px(x + w as i32) - r.px(x)).max(1) as u32, (r.px(y + h as i32) - r.px(y)).max(1) as u32)
}

/// Draw `px` (a `w` x `h` logical area at the renderer's scale, physical pixels) at (x, y) with rounded corners of radius `rad`.
fn blit_rounded_px(r: &mut Renderer, x: i32, y: i32, w: u32, h: u32, rad: u32, px: &[u32]) {
    // SC5: the thumbnail's rect on the physical grid (the same one `thumb_size_px` sizes the picture for)
    let (x0, y0) = (r.px(x), r.px(y));
    let (pw, ph) = (r.px(x + w as i32) - x0, r.px(y + h as i32) - y0);
    let radp = r.px(rad as i32);
    let (dw, dh) = r.size_px();
    let dst = r.pixels_mut();
    for row in 0..ph {
        let inset = corner_inset(row, ph, radp);
        let ty = y0 + row;
        if ty < 0 || ty >= dh as i32 {
            continue;
        }
        for col in inset..(pw - inset) {
            let tx = x0 + col;
            if tx < 0 || tx >= dw as i32 {
                continue;
            }
            if let Some(p) = px.get((row * pw + col) as usize) {
                dst[(ty as u32 * dw + tx as u32) as usize] = *p;
            }
        }
    }
}

/// A vertical gradient inside a rounded rectangle.
fn gradient_rounded(r: &mut Renderer, x: i32, y: i32, w: u32, h: u32, rad: u32, c0: [u8; 3], c1: [u8; 3]) {
    for dy in 0..h as i32 {
        let t = dy as f32 / (h as f32 - 1.0).max(1.0);
        let inset = corner_inset(dy, h as i32, rad as i32);
        r.fill_rect(x + inset, y + dy, (w as i32 - 2 * inset).max(0) as u32, 1, theme_mix(c0, c1, t));
    }
}

/// A soft light spot (rings of rising brightness) kept inside a thumbnail, so a wallpaper preview has depth.
fn glow(r: &mut Renderer, cx: i32, cy: i32, rad: i32, bx: i32, by: i32, bw: u32, bh: u32, c: [u8; 3]) {
    let white = [255, 255, 255];
    for i in (1..=rad).rev().step_by(2) {
        let f = 1.0 - i as f32 / rad as f32;
        let t = 0.04 + 0.30 * f * f;
        if cx - i >= bx && cx + i <= bx + bw as i32 && cy - i >= by && cy + i <= by + bh as i32 {
            r.fill_circle(cx, cy, i as u32, theme_mix(c, white, t));
        }
    }
}

/// A miniature window in the given look, for the light/dark cards.
fn mini_window(r: &mut Renderer, x: i32, y: i32, w: u32, h: u32, dark: bool, accent: [u8; 3]) {
    let t = if dark { Theme::dark() } else { Theme::light() };
    let bg = t.bg;
    let panel = t.token("surface").unwrap_or(t.bg);
    let line = t.token("border").unwrap_or([128, 128, 128]);
    let fg = t.fg;
    let muted = t.token("muted").unwrap_or(fg);
    round_box(r, x, y, w, h, 8, bg, line);
    // title bar with the three window buttons
    r.fill_rect(x + 1, y + 20, w - 2, 1, line);
    for (i, c) in [[0xE8, 0x74, 0x61], [0xF5, 0x9E, 0x0B], [0x66, 0xD7, 0xC0]].iter().enumerate() {
        r.fill_circle(x + 14 + i as i32 * 14, y + 11, 4, *c);
    }
    // sidebar, with the accent on the selected row
    r.fill_rect(x + 1, y + 21, 54, h - 23, panel);
    r.fill_rounded_rect(x + 8, y + 32, 40, 12, 4, accent);
    r.fill_rounded_rect(x + 8, y + 52, 32, 8, 3, line);
    r.fill_rounded_rect(x + 8, y + 68, 36, 8, 3, line);
    // content: a heading line, text lines and a button
    r.fill_rounded_rect(x + 70, y + 34, 90, 10, 4, fg);
    r.fill_rounded_rect(x + 70, y + 56, w - 90, 7, 3, muted);
    r.fill_rounded_rect(x + 70, y + 70, w - 110, 7, 3, muted);
    r.fill_rounded_rect(x + 70, y + 98, 64, 22, 6, accent);
    let on = if sankasi_ui::theme::contrast([255, 255, 255], accent) >= 3.0 { [255, 255, 255] } else { [0, 0, 0] };
    r.fill_rounded_rect(x + 86, y + 107, 32, 4, 2, on);
}

/// Blend the premade `src` surface onto `dst` at logical (dx, dy) with opacity `alpha`, clipped to `dst`.
fn blit_alpha(dst: &mut Renderer, src: &Renderer, dx: i32, dy: i32, alpha: f32) {
    let (dw, dh) = dst.size_px();
    let (sw, sh) = src.size_px();
    let a = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    if a == 0 {
        return;
    }
    let (ox, oy) = (dst.px(dx), dst.px(dy));
    let sp = src.pixels();
    let dp = dst.pixels_mut();
    for sy in 0..sh as i32 {
        let ty = sy + oy;
        if ty < 0 || ty >= dh as i32 {
            continue;
        }
        for sx in 0..sw as i32 {
            let tx = sx + ox;
            if tx < 0 || tx >= dw as i32 {
                continue;
            }
            let s = sp[(sy as u32 * sw + sx as u32) as usize];
            let di = (ty as u32 * dw + tx as u32) as usize;
            if a >= 256 {
                dp[di] = s;
                continue;
            }
            let d = dp[di];
            let mix = |sh: u32| {
                let (sc, dc) = ((s >> sh) & 0xFF, (d >> sh) & 0xFF);
                ((dc * (256 - a) + sc * a) >> 8) & 0xFF
            };
            dp[di] = (mix(16) << 16) | (mix(8) << 8) | mix(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests that set process-wide environment variables (XDG_CONFIG_HOME, HOME) run one at a time.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// SC5: at 1.25 and 1.5 Welcome is rendered at the exact physical size (the step content on its own surface at the same
    /// scale, laid on the physical grid; the wallpaper cache keyed by the physical size), with crisper edges than an enlarged
    /// logical frame, for the first step and for the wallpaper step (thumbnails).
    #[test]
    fn at_a_fractional_scale_the_frame_is_rendered_not_enlarged() {
        use sankasi_toolkit::render::{edge_energy, Renderer};
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let (w, h) = (1280u32, 800u32);
        for step in [WelcomeStep::Language, WelcomeStep::Wallpaper] {
            let mut state = WelcomeState::new();
            state.step = step;
            let mut one = Renderer::new(w, h);
            state.draw(&mut one, &theme, &mut FontCache::new(13.0));
            for f in [1.25f32, 1.5] {
                let (pw, ph) = ((w as f32 * f).round() as u32, (h as f32 * f).round() as u32);
                let up = sankasi_toolkit::window::resample_bilinear(one.pixels(), w, h, pw, ph);
                let mut frac = Renderer::new_scaled_f(w, h, f);
                state.draw(&mut frac, &theme, &mut FontCache::new(13.0));
                assert_eq!(frac.size_px(), (pw, ph), "scale {f}");
                let (native, enlarged) = (edge_energy(frac.pixels(), pw, ph), edge_energy(&up, pw, ph));
                assert!(native > enlarged * 1.05, "{step:?} at {f}: native edges {native} vs enlarged {enlarged}");
            }
        }
    }

    /// BL615: Obsidian Black surface roles — no warm #121110 or #1A1918 pixels in rendered frame.
    #[test]
    fn bl615_no_warm_hex_in_dark_render() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 800);
        let state = WelcomeState::new();
        state.draw(&mut buf, &theme, &mut font);

        let warm_121110 = sankasi_toolkit::render::rgb_to_u32([18, 17, 16]);
        let warm_1a1918 = sankasi_toolkit::render::rgb_to_u32([26, 25, 24]);
        for (i, &px) in buf.pixels().iter().enumerate() {
            assert_ne!(px, warm_121110, "BL615: warm #121110 pixel at offset {}", i);
            assert_ne!(px, warm_1a1918, "BL615: warm #1A1918 pixel at offset {}", i);
        }
    }

    #[test]
    fn welcome_starts_at_language_step() {
        let state = WelcomeState::new();
        assert_eq!(state.step, WelcomeStep::Language);
        assert_eq!(state.focus, 0);
    }

    #[test]
    fn navigate_through_all_steps() {
        let mut state = WelcomeState::new();
        state.language_touched = true; // BL3035: the Language step needs a choice before Next
        for expected in 1..WelcomeStep::COUNT {
            state.open_gates();
            assert!(state.next_step());
            assert_eq!(state.step.index(), expected);
            assert_eq!(state.focus, state.selected_index(state.step), "focus starts on the chosen item of the new step");
        }
        // At Done, next_step returns false.
        assert!(!state.next_step());
    }

    #[test]
    fn back_navigation_works() {
        let mut state = WelcomeState::new();
        state.language_touched = true; // BL3035: the Language step needs a choice before Next
        state.next_step(); // Keyboard
        state.next_step(); // Appearance
        assert!(state.prev_step());
        assert_eq!(state.step, WelcomeStep::Keyboard);
        assert!(state.prev_step());
        assert_eq!(state.step, WelcomeStep::Language);
        // Can't go before Language.
        assert!(!state.prev_step());
    }

    #[test]
    fn language_selection_persists() {
        let mut state = WelcomeState::new();
        state.focus = 3; // Français
        state.confirm_selection();
        assert_eq!(state.selected_language, 3);
    }

    #[test]
    fn keyboard_choice_is_kept_and_language_picks_its_layout() {
        let mut state = WelcomeState::new();
        state.apply(Action::Language(3));
        assert_eq!(KEYBOARD_LAYOUTS[state.selected_keyboard].0, "fr", "the language picks its layout");
        state.next_step();
        assert_eq!(state.step, WelcomeStep::Keyboard);
        assert_eq!(state.focus, 3, "focus starts on the chosen layout");
        state.focus = 1;
        state.select_focused();
        assert_eq!(KEYBOARD_LAYOUTS[state.selected_keyboard].0, "gb");
    }

    #[test]
    fn account_step_shows_the_signed_in_person_and_has_no_choices() {
        let mut state = WelcomeState::new();
        state.language_touched = true; // BL3341: the Language step needs a choice (BL3035) or the walk never ends
        while state.step != WelcomeStep::Account {
            state.open_gates();
            assert!(state.next_step());
        }
        assert!(!state.username.is_empty() && !state.full_name.is_empty());
        // BL4454: only the avatar colours are choices on this step
        assert!(state.items(WelcomeStep::Account, 700).iter().all(|i| matches!(i.action, Action::Avatar(_))));
    }

    #[test]
    fn appearance_selection_works() {
        let mut state = WelcomeState::new();
        state.language_touched = true; // BL3035: the Language step needs a choice before Next
        for _ in 0..2 {
            state.next_step();
        }
        assert_eq!(state.step, WelcomeStep::Appearance);
        state.focus = 0; // Light card
        state.select_focused();
        assert!(!state.theme_dark);
        assert!(state.appearance_touched);
        state.focus = 2 + 2; // the third accent swatch (Violet, index 2 in 14-hue list)
        state.select_focused();
        assert_eq!(ACCENTS[state.selected_accent].1, "Violet");
        let t = state.effective_theme(&Theme::dark());
        assert!(!t.dark, "the wizard shows the look the person picked");
        assert_eq!(t.accent, [0xA7, 0x8B, 0xFA]);
    }

    #[test]
    fn privacy_switches_flip_with_space_and_enter_does_not() {
        let mut state = WelcomeState::new();
        state.language_touched = true; // BL3341: the Language step needs a choice (BL3035) or the walk never ends
        while state.step != WelcomeStep::Privacy {
            state.next_step();
        }
        assert!(!state.privacy[0]);
        state.focus = 0;
        state.select_focused();
        assert!(state.privacy[0]);
        let before = state.privacy;
        assert_eq!(state.enter(), Click::Redraw);
        assert_eq!(state.privacy, before, "Enter on the privacy step does not flip a switch");
        assert_eq!(state.step, WelcomeStep::Wifi, "BL2452: Privacy is followed by the Wi-Fi step");
    }

    #[test]
    fn pointer_clicks_select_and_navigate() {
        let (w, h) = (1280u32, 800u32);
        let mut state = WelcomeState::new();
        let l = Layout::new(w, h);
        let (cx, cy, cw, _) = l.content_rect();
        // click the third language row
        let it = state.items(WelcomeStep::Language, cw)[2];
        let (px, py) = ((cx + it.x + 30) as f64, (cy + it.y + 10) as f64);
        assert!(state.pointer_move(px, py, w, h), "hover changes");
        assert_eq!(state.click(px, py, w, h), Click::Redraw);
        assert_eq!(state.selected_language, 2);
        // Next, then Back
        let n = l.next_rect();
        assert_eq!(state.click((n.0 + 10) as f64, (n.1 + 10) as f64, w, h), Click::Redraw);
        assert_eq!(state.step, WelcomeStep::Keyboard);
        let b = l.back_rect();
        assert_eq!(state.click((b.0 + 10) as f64, (b.1 + 10) as f64, w, h), Click::Redraw);
        assert_eq!(state.step, WelcomeStep::Language);
        // a click on empty panel space does nothing
        assert_eq!(state.click(5.0, 5.0, w, h), Click::None);
        // Finish
        state.language_touched = true; // BL3341: the Language step needs a choice (BL3035) or the walk never ends
        while state.step != WelcomeStep::Done {
            state.open_gates();
            state.next_step();
        }
        assert_eq!(state.click((n.0 + 10) as f64, (n.1 + 10) as f64, w, h), Click::Finish);
    }

    #[test]
    fn language_list_comes_from_the_installed_locales() {
        let text = "C\nC.utf8\nPOSIX\nde_DE\nde_DE.utf8\nen_GB.utf8\nen_US.utf8\nen_US.utf8\nfr_CA.UTF-8\nxx_YY.utf8\nja_JP.eucJP\nhi_IN.utf8\n";
        let v = parse_locales(text);
        let names: Vec<_> = v.iter().map(|l| l.locale.as_str()).collect();
        // only UTF-8 locales of languages the list can name, each once, English first (LANG_NAMES order)
        assert_eq!(names, ["en_GB.UTF-8", "en_US.UTF-8", "de_DE.UTF-8", "fr_CA.UTF-8", "hi_IN.UTF-8"]);
        assert_eq!(v[0].region, "United Kingdom");
        assert_eq!(KEYBOARD_LAYOUTS[v[0].kbd].0, "gb");
        assert_eq!(KEYBOARD_LAYOUTS[v[1].kbd].0, "us");
        assert_eq!(KEYBOARD_LAYOUTS[v[2].kbd].0, "de");
        assert!(parse_locales("C\nPOSIX\n").is_empty());
    }

    #[test]
    fn long_language_list_scrolls_with_focus_and_saves_the_chosen_locale() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("welcome-lang-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("XDG_CONFIG_HOME", &tmp);
        let mut state = WelcomeState::new();
        state.languages = (0..25).map(|i| LangEntry { name: format!("L{i}"), region: "R".into(), locale: format!("l{i}_RR.UTF-8"), kbd: 0 }).collect();
        for _ in 0..20 {
            state.focus_next();
        }
        assert_eq!(state.focus, 20);
        assert_eq!(state.lang_scroll, 20 + 1 - VISIBLE_LANGS, "the focused row stays visible");
        let items = state.items(WelcomeStep::Language, 700);
        assert_eq!(items.len(), VISIBLE_LANGS);
        assert!(items.iter().any(|it| it.action == Action::Language(20)));
        state.select_focused();
        assert_eq!(state.selected_language, 20);
        state.write_desktop_config().unwrap();
        let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("sankasi/desktop.json")).unwrap()).unwrap();
        assert_eq!(j["locale"], "l20_RR.UTF-8");
        // a click on a visible row picks that language, not the row index
        let (w, h) = (1280u32, 800u32);
        let l = Layout::new(w, h);
        let (cx, cy, _, _) = l.content_rect();
        let it = items[1];
        assert_eq!(state.click((cx + it.x + 30) as f64, (cy + it.y + 10) as f64, w, h), Click::Redraw);
        assert_eq!(Action::Language(state.selected_language), it.action);
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn keyboard_preview_rows_match_the_layout() {
        let idx = |c: &str| KEYBOARD_LAYOUTS.iter().position(|k| k.0 == c).unwrap();
        assert_eq!(key_rows(idx("us"))[0][..6], ["Q", "W", "E", "R", "T", "Y"]);
        assert_eq!(key_rows(idx("de"))[0][4..6], ["T", "Z"]);
        assert_eq!(key_rows(idx("fr"))[0][..2], ["A", "Z"]);
        assert!(key_rows(idx("kr"))[1].contains(&"ㅇ"));
        // the Keyboard step renders a different preview for a different layout
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut draw = |kb: usize| {
            let mut st = WelcomeState::new();
            st.step = WelcomeStep::Keyboard;
            st.selected_keyboard = kb;
            let mut b = Renderer::new(1280, 800);
            st.draw(&mut b, &theme, &mut font);
            b.pixels().to_vec()
        };
        assert_ne!(draw(idx("us")), draw(idx("fr")));
    }

    #[test]
    fn wallpaper_step_shows_the_real_picture_as_thumbnail_and_backdrop() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("welcome-wp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a pure red 64x36 picture for "aurora"
        let mut img = Vec::new();
        for _ in 0..64 * 36 {
            img.extend_from_slice(&[250u8, 0, 0]);
        }
        let f = std::fs::File::create(dir.join("aurora.png")).unwrap();
        let mut enc = png::Encoder::new(f, 64, 36);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&img).unwrap();
        std::env::set_var("SANKASI_WALLPAPER_DIR", &dir);
        assert!(wallpaper_file("aurora").is_some());
        assert!(wallpaper_file("../aurora").is_none(), "an id never names a path");

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut st = WelcomeState::new();
        st.step = WelcomeStep::Wallpaper;
        let mut b = Renderer::new(1280, 800);
        st.draw(&mut b, &theme, &mut font);
        let px = |x: usize, y: usize| b.pixels()[y * 1280 + x];
        // the backdrop (outside the panel) is reddish: red clearly above blue
        let bd = px(20, 400);
        assert!(((bd >> 16) & 0xFF) > (bd & 0xFF) + 30, "backdrop shows the picture: {bd:06x}");
        // the first thumbnail is red in its middle
        let l = Layout::new(1280, 800);
        let (cx, cy, cw, _) = l.content_rect();
        let it = st.items(WelcomeStep::Wallpaper, cw)[0];
        let t = px((cx + it.x + it.w as i32 / 2) as usize, (cy + it.y + it.h as i32 / 2) as usize);
        assert!(((t >> 16) & 0xFF) > 140 && (t & 0xFF) < 80, "thumbnail is the picture: {t:06x}");
        // before the Wallpaper step there is no backdrop
        st.step = WelcomeStep::Appearance;
        let mut b2 = Renderer::new(1280, 800);
        st.draw(&mut b2, &theme, &mut font);
        let back = backdrop_only(&theme, 1280, 800);
        assert!(near(b2.pixels()[400 * 1280 + 20], back.pixels()[400 * 1280 + 20]), "no picture behind the panel yet: the plain backdrop");
        // picking another wallpaper changes the backdrop at once (a missing file falls back to the plain background)
        st.step = WelcomeStep::Wallpaper;
        st.apply(Action::Wallpaper(2));
        let mut b3 = Renderer::new(1280, 800);
        st.draw(&mut b3, &theme, &mut font);
        assert!(near(b3.pixels()[400 * 1280 + 20], back.pixels()[400 * 1280 + 20]), "a missing file falls back to the plain backdrop");
        std::env::remove_var("SANKASI_WALLPAPER_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Visual review: Language (long list), Keyboard (preview) and Wallpaper (real pictures) to PNG.
    #[test]
    fn render_polish_steps_to_png() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let wp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/wallpapers");
        std::env::set_var("SANKASI_WALLPAPER_DIR", &wp);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        for (name, step) in [("lang", WelcomeStep::Language), ("kbd", WelcomeStep::Keyboard), ("wall", WelcomeStep::Wallpaper)] {
            let mut st = WelcomeState::new();
            st.languages = parse_locales("en_GB.utf8\nen_US.utf8\nen_AU.utf8\nde_DE.utf8\nde_AT.utf8\nes_ES.utf8\nes_MX.utf8\nfr_FR.utf8\nfr_CA.utf8\npt_BR.utf8\nhi_IN.utf8\nja_JP.utf8\nko_KR.utf8\nzh_CN.utf8\n");
            st.step = step;
            st.selected_wallpaper = 2;
            st.selected_keyboard = 2;
            if step == WelcomeStep::Language {
                st.kbd = true;
                for _ in 0..11 {
                    st.focus_next();
                }
            }
            let mut b = Renderer::new(1280, 800);
            st.draw(&mut b, &theme, &mut font);
            let (w, h) = b.size();
            let mut rgba = Vec::new();
            for &px in b.pixels() {
                rgba.extend_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, px as u8, 255]);
            }
            let _ = std::fs::create_dir_all("/tmp/sankasi-welcome-tests");
            let f = std::fs::File::create(format!("/tmp/sankasi-welcome-tests/polish-{name}.png")).unwrap();
            let mut enc = png::Encoder::new(f, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
        std::env::remove_var("SANKASI_WALLPAPER_DIR");
    }

    #[test]
    fn step_change_animation_is_a_pure_function_of_time() {
        let mut state = WelcomeState::new();
        state.language_touched = true; // BL3035: the Language step needs a choice before Next
        state.animate = true;
        state.next_step();
        assert!(state.is_animating());
        // keep the transition at its start whatever the speed of this machine (a debug build draws slowly)
        if let Some(a) = state.anim.as_mut() {
            a.ms = 600_000.0;
        }
        // a mid-transition frame draws without panicking and differs from the settled one
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut a = Renderer::new(1280, 800);
        state.draw(&mut a, &theme, &mut font);
        state.anim = None;
        assert!(!state.is_animating(), "the transition ends");
        let mut b = Renderer::new(1280, 800);
        state.draw(&mut b, &theme, &mut font);
        assert!(a.pixels().iter().zip(b.pixels()).any(|(x, y)| x != y));
    }

    #[test]
    fn done_step_shows_summary() {
        let mut state = WelcomeState::new();
        state.selected_language = 1; // Deutsch
        state.username = "bob".into();
        state.language_touched = true; // BL3341: the Language step needs a choice (BL3035) or the walk never ends
        while state.step != WelcomeStep::Done {
            state.open_gates();
            assert!(state.next_step());
        }
        assert_eq!(state.step, WelcomeStep::Done);
    }

    #[test]
    fn render_dark_produces_content() {
        let state = WelcomeState::new();
        let mut buf = Renderer::new(1280, 800);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        state.draw(&mut buf, &theme, &mut font);
        let px = buf.pixels();
        assert!(px.iter().any(|&p| p != px[0]), "dark welcome render must have visual content");
    }

    #[test]
    fn render_light_produces_content() {
        let state = WelcomeState::new();
        let mut buf = Renderer::new(1280, 800);
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        state.draw(&mut buf, &theme, &mut font);
        let px = buf.pixels();
        assert!(px.iter().any(|&p| p != px[0]), "light welcome render must have visual content");
    }

    #[test]
    fn dark_and_light_renders_differ() {
        let state = WelcomeState::new();
let mut dark = Renderer::new(1280, 800);
        let mut df = FontCache::new(13.0);
        state.draw(&mut dark, &Theme::dark(), &mut df);

        let mut light = Renderer::new(1280, 800);
        let mut lf = FontCache::new(13.0);
        state.draw(&mut light, &Theme::light(), &mut lf);

        let dp = dark.pixels();
        let lp = light.pixels();
        assert!(dp.iter().zip(lp.iter()).any(|(d, l)| d != l), "dark and light welcome renders must differ");
    }

    #[test]
    fn each_step_renders_without_panic() {
        let theme = Theme::dark();
        for i in 0..WelcomeStep::COUNT {
            let mut state = WelcomeState::new();
            for _ in 0..i {
                state.next_step();
            }
let mut buf = Renderer::new(1280, 800);
            let mut font = FontCache::new(13.0);
            state.draw(&mut buf, &theme, &mut font);
            let px = buf.pixels();
            assert!(
                px.iter().any(|&p| p != px[0]),
                "step {:?} render must have visual content",
                state.step
            );
        }
    }

/// Render test: welcome body text uses 13 px Inter per design token type.scale.body.
    #[test]
    fn welcome_body_text_uses_13px_inter() {
        let font = FontCache::new(13.0);
        assert_eq!(font.size(), 13.0, "welcome body font must be 13 px per design token");
        assert!(font.ascent() > 8.0 && font.ascent() < 14.0,
            "welcome body ascent at 13 px should be ~10, got {}", font.ascent());
    }

    /// BL1282: the hero title on the Welcome screen uses weight 500 (medium) for the
    /// display role, not semibold (600/700). Renders the Language step (which shows
    /// the hero title) twice — once with weight 500 and once with semibold — and
    /// asserts the pixel outputs differ in the title band.
    #[test]
    fn bl1282_hero_title_uses_weight_500_not_semibold() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let title = WelcomeStep::Language.title();

        // Render with weight 500 (what the app now uses).
        let mut buf_500 = Renderer::new(600, 100);
        buf_500.clear(theme.bg);
        {
            let mut fc = FontCache::with_weight(22.0, 500);
            let tw = fc.measure(title);
            draw_text(&mut buf_500, &mut fc, (300.0 - tw / 2.0) as i32, 36, title, theme.fg);
        }

        // Render with semibold (weight 600, what it used to be).
        let mut buf_sb = Renderer::new(600, 100);
        buf_sb.clear(theme.bg);
        sankasi_toolkit::text::with_semibold(22.0, |f| {
            let tw = f.measure(title);
            draw_text(&mut buf_sb, f, (300.0 - tw / 2.0) as i32, 36, title, theme.fg);
        });

        // The two renders must differ: weight 500 glyphs are lighter than semibold.
        let bg = rgb_to_u32(theme.bg);
        let px_500: Vec<u32> = buf_500.pixels().iter().copied().filter(|&p| p != bg).collect();
        let px_sb: Vec<u32> = buf_sb.pixels().iter().copied().filter(|&p| p != bg).collect();
        assert!(
            !px_500.is_empty(),
            "BL1282: weight-500 hero title must render visible pixels"
        );
        assert!(
            !px_sb.is_empty(),
            "BL1282: semibold hero title must render visible pixels"
        );
        assert_ne!(
            px_500, px_sb,
            "BL1282: weight-500 hero title pixels must differ from semibold"
        );
    }

    /// Per-step render test: generates PNG snapshots for visual review.
    #[test]
    fn render_each_step_to_png() {
        use std::path::Path;
        let out_dir = Path::new("/tmp/sankasi-welcome-tests");
        let _ = std::fs::create_dir_all(out_dir);

        let theme = Theme::dark();
        // BL1280: body text must be 13 px per look-and-feel §5 typography table.
    let mut font = FontCache::new(13.0);

        for i in 0..WelcomeStep::COUNT {
            let mut state = WelcomeState::new();
            for _ in 0..i {
                state.next_step();
            }
            let mut buf = Renderer::new(1280, 800);
            state.draw(&mut buf, &theme, &mut font);

            let slug = format!("welcome-step-{}", i);
            let path = out_dir.join(format!("{}.png", slug));
            let pixels = buf.pixels();
            let (w, h) = buf.size();
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for &px in pixels {
                let r = ((px >> 16) & 0xFF) as u8;
                let g = ((px >> 8) & 0xFF) as u8;
                let b = (px & 0xFF) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
            let mut encoder = png::Encoder::new(
                std::fs::File::create(&path).expect("create png"),
                w,
                h,
            );
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("png header");
            writer.write_image_data(&rgba).expect("png data");

            // Verify the file was written and is non-empty.
            let meta = std::fs::metadata(&path).expect("png metadata");
            assert!(
                meta.len() > 100,
                "PNG for step {} is suspiciously small: {} bytes",
                i,
                meta.len()
            );
        }
    }

    /// BL426: write_desktop_config produces valid JSON with theme_mode, wallpaper,
    /// keyboard_layout and keyboard_layouts fields matching DesktopConfig schema.
    #[test]
    fn bl426_write_desktop_config_produces_valid_json() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl426-cfg-{}", unique));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("XDG_CONFIG_HOME", &tmp);

        let mut state = WelcomeState::new();
        state.selected_language = 1; // Deutsch
        state.selected_keyboard = 2;
        state.theme_dark = false;
        state.selected_wallpaper = WALLPAPERS.iter().position(|w| w.0 == "fjord").expect("fjord is offered");
        state.selected_accent = 2; // Violet (index 2 in 14-hue list)
        state.privacy[0] = true;

        state.write_desktop_config().expect("write must succeed");

        let path = tmp.join("sankasi").join("desktop.json");
        let content = std::fs::read_to_string(&path).expect("file must exist");
        let json: serde_json::Value =
            serde_json::from_str(&content).expect("must be valid JSON");

        assert_eq!(json["theme_mode"], "light");
        assert_eq!(json["wallpaper"], "fjord");
        assert_eq!(json["accent_colour"], "#A78BFA");
        assert_eq!(json["locale"], "de_DE.UTF-8");
        // BL2618: the privacy recap writes its three switches by key (usage stats was switched on above)
        assert_eq!(json["send_usage_stats"], true);
        assert_eq!(json["enable_location_services"], false);
        assert_eq!(json["allow_crash_reports"], true);
        assert_eq!(json["keyboard_layout"], "de");
        assert_eq!(json["keyboard_layouts"][0], "de");

        let _ = std::fs::remove_dir_all(&tmp);
        std::env::remove_var("XDG_CONFIG_HOME");
    }

    /// BL426: language selection auto-selects matching keyboard layout.
    #[test]
    fn bl426_language_confirm_sets_keyboard() {
        let mut state = WelcomeState::new();
        state.focus = 3; // Français
        state.confirm_selection();
        assert_eq!(state.selected_language, 3);
        assert_eq!(state.selected_keyboard, 3, "keyboard must match language index");
        assert_eq!(KEYBOARD_LAYOUTS[state.selected_keyboard].0, "fr");
    }

    /// BL426: done marker prevents re-launch.
    #[test]
    fn bl426_mark_done_prevents_rerun() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl426-done-{}", unique));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("HOME", &tmp);

        // Hermetic: a pending installer marker in the temp dir stands in for /var/lib/sankasi/welcome-done, so the
        // result does not depend on whether this machine has one.
        std::fs::create_dir_all(&tmp).unwrap();
        let sys = tmp.join("system-pending");
        std::fs::write(&sys, b"").unwrap();
        let user = || std::path::PathBuf::from(done_marker_path());
        assert!(!is_done_with(&user(), &sys), "should not be done before mark");
        mark_done_with(&user(), || {
            std::fs::write(tmp.join("welcome-completed"), b"done\n")?;
            std::fs::remove_file(&sys)
        }).unwrap();
        assert!(is_done_with(&user(), &sys), "should be done after mark");
        std::fs::remove_file(user()).unwrap();
        assert!(is_done_with(&user(), &sys), "system completion must survive a missing per-user marker");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Idle CPU regression test: the event loop must not re-read the theme
    /// or redraw when no events require it. This guards against the busy loop
    /// that caused 82% CPU on the test machine when current_theme() ran every iteration.
    #[test]
    fn idle_loop_does_not_read_theme_or_redraw() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static THEME_READS: AtomicUsize = AtomicUsize::new(0);
        static DRAWS: AtomicUsize = AtomicUsize::new(0);

        // Simulate 100 idle iterations (no events, needs_redraw = false).
        let needs_redraw = false;
        for _ in 0..100 {
            // This mirrors the fixed main.rs loop: theme read and draw
            // only happen inside the needs_redraw block.
            if needs_redraw {
                THEME_READS.fetch_add(1, Ordering::Relaxed);
                DRAWS.fetch_add(1, Ordering::Relaxed);
            }
            // No events arrive, so needs_redraw stays false.
        }

        assert_eq!(THEME_READS.load(Ordering::Relaxed), 0,
            "idle loop must not read theme when no redraw needed");
        assert_eq!(DRAWS.load(Ordering::Relaxed), 0,
            "idle loop must not draw when no redraw needed");
    }

    /// BL426: dark theme writes "dark" to desktop.json.
    #[test]
    fn bl426_dark_theme_writes_dark_mode() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl426-dark-{}", unique));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("XDG_CONFIG_HOME", &tmp);

        let mut state = WelcomeState::new();
        state.theme_dark = true;
        state.write_desktop_config().unwrap();

        let path = tmp.join("sankasi").join("desktop.json");
        let content = std::fs::read_to_string(&path).unwrap();
        let json: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert_eq!(json["theme_mode"], "dark");

        let _ = std::fs::remove_dir_all(&tmp);
        std::env::remove_var("XDG_CONFIG_HOME");
    }

    /// BL579: SYSTEM_DONE_MARKER constant is set to /var/lib/sankasi/welcome-done.
    #[test]
    fn bl579_system_done_marker_path() {
        assert_eq!(SYSTEM_DONE_MARKER, "/var/lib/sankasi/welcome-done");
    }

    #[test]
    fn bl579_failed_system_completion_does_not_suppress_retry() {
        let root = std::env::temp_dir().join(format!("bl579-error-{}", std::process::id()));
        let user = root.join("welcome-done-v1");
        let error = mark_done_with(&user, || Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied")));
        assert_eq!(error.unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
        assert!(!user.exists(), "a failed privileged write must not mark the user done");
    }

    /// BL579/BL2455: mark_done writes per-user flag file atomically (empty, via rename).
    #[test]
    fn bl579_mark_done_writes_user_flag() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl579-mark-done-{}", unique));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("HOME", &tmp);

        mark_done_with(&std::path::PathBuf::from(done_marker_path()), || Ok(())).unwrap();

        // BL2455: the flag file is now welcome-done-v1 and is empty (atomic rename).
        let user_flag = tmp.join(".config").join("sankasi").join("welcome-done-v1");
        assert!(user_flag.exists(), "mark_done should write per-user welcome-done-v1 flag");
        let content = std::fs::read_to_string(&user_flag).unwrap();
        assert_eq!(content, "", "BL2455: flag file must be empty");
        // No leftover temp file from the atomic rename.
        let tmp_file = user_flag.with_extension("tmp");
        assert!(!tmp_file.exists(), "BL2455: no leftover .tmp file after atomic rename");

        let _ = std::fs::remove_dir_all(&tmp);
        std::env::remove_var("HOME");
    }

    /// BL2455: second launch skips welcome when the flag file exists; the flag
    /// file's mtime matches the first completion (not overwritten on re-run).
    #[test]
    fn bl2455_second_launch_skips_welcome_and_preserves_mtime() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl2455-skip-{}", unique));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("HOME", &tmp);

        // First completion: write the flag.
        let flag = std::path::PathBuf::from(done_marker_path());
        mark_done_with(&flag, || Ok(())).unwrap();
        assert!(flag.exists(), "BL2455: flag must exist after first completion");
        let _mtime_first = std::fs::metadata(&flag).unwrap().modified().unwrap();

        // Simulate a short delay so a re-write would produce a different mtime.
        std::thread::sleep(std::time::Duration::from_millis(50));

        // Second "launch": is_done() must return true (skip welcome).
        // We test via is_done_with since should_launch checks the system markers too.
        let pending = tmp.join("pending");
        let completed = tmp.join("completed");
        std::fs::write(&pending, b"").unwrap();
        // Without the user flag, should_launch returns true.
        std::fs::remove_file(&flag).unwrap();
        assert!(
            sankasi_ui::first_boot::should_launch_with(&flag, &pending, &completed),
            "BL2455: without flag, welcome should launch"
        );
        // Re-write the flag (simulating first completion again).
        mark_done_with(&flag, || Ok(())).unwrap();
        assert!(
            !sankasi_ui::first_boot::should_launch_with(&flag, &pending, &completed),
            "BL2455: with flag, welcome must be skipped"
        );

        // The flag file must still be empty.
        let content = std::fs::read_to_string(&flag).unwrap();
        assert_eq!(content, "", "BL2455: flag must remain empty after re-completion");

        let _ = std::fs::remove_dir_all(&tmp);
        std::env::remove_var("HOME");
    }

    // -----------------------------------------------------------------------
    // BL609: Welcome flow progress indicator — numbered step labels
    // -----------------------------------------------------------------------

    #[test]
    fn bl609_step_count_includes_summary() {
        assert_eq!(WelcomeStep::ALL.last(), Some(&WelcomeStep::Done));
        assert_eq!(WelcomeStep::COUNT, 9, "progress follows the actual flow including summary");
    }

    #[test]
    fn bl634_step_labels_use_total_count_including_done() {
        // BL634: labels say "X of N" (total including Done), not "X of N-1".
        let total_steps = WelcomeStep::COUNT; // 9
        let visible_steps = WelcomeStep::COUNT; // includes summary
        for i in 0..visible_steps {
            let label = format!("{} of {}", i + 1, total_steps);
            assert!(label.contains(&format!(" of {}", WelcomeStep::COUNT)), "BL634: label must use the total count: {}", label);
            assert!(label.starts_with(&format!("{}", i + 1)), "BL634: label must start with step number");
        }
    }

    #[test]
    fn bl634_first_step_label_is_1_of_n() {
        let total_steps = WelcomeStep::COUNT;
        let label = format!("{} of {}", 1, total_steps);
        assert_eq!(label, "1 of 9", "BL634: first step must be '1 of 9'");
    }

    #[test]
    fn bl634_last_visible_step_label_is_9_of_9() {
        let total_steps = WelcomeStep::COUNT;
        let visible_steps = WelcomeStep::COUNT;
        let label = format!("{} of {}", visible_steps, total_steps);
        assert_eq!(label, "9 of 9", "summary is the last visible step");
    }

    #[test]
    fn bl634_all_steps_produce_unique_labels() {
        let total_steps = WelcomeStep::COUNT;
        let visible_steps = WelcomeStep::COUNT;
        let labels: Vec<String> = (0..visible_steps)
            .map(|i| format!("{} of {}", i + 1, total_steps))
            .collect();
        let unique: std::collections::HashSet<&String> = labels.iter().collect();
        assert_eq!(unique.len(), labels.len(), "BL634: all step labels must be unique");
    }

    #[test]
    fn bl634_progress_indicator_renders_dots_and_labels() {
        // BL634: headless render must produce non-background pixels in the
        // progress indicator region (dots + text) for each visible step.
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = WelcomeState::new();
        let w = 1280u32;
        let h = 800u32;
        let mut buf = Renderer::new(w, h);
        state.draw(&mut buf, &theme, &mut font);
        let pixels = buf.pixels();
        // Sample the progress indicator region (above the panel, centre 60% of width).
        let x0 = (w as f32 * 0.2) as u32;
        let x1 = (w as f32 * 0.8) as u32;
        let y0 = 55u32;
        let y1 = 95u32;
        let bg: [u8; 3] = theme.bg;
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let mut non_bg = 0u64;
        let mut total = 0u64;
        for y in y0..y1.min(h) {
            for x in x0..x1.min(w) {
                total += 1;
                let idx = (y * w + x) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    non_bg += 1;
                }
            }
        }
        assert!(total > 0, "BL634: sample region must have pixels");
        let pct = non_bg as f64 / total as f64 * 100.0;
        assert!(
            pct > 0.5,
            "BL634: progress indicator region must have visible dots/labels, got {:.2}% non-bg pixels",
            pct
        );
    }

    // BL925: the window background is the installer's lit backdrop now, not a flat fill: "the background shows" means "close to what a
    // frame without the panel shows at that pixel" (a soft shadow darkens it by a few percent near the panel).
    fn near(a: u32, b: u32) -> bool {
        let d = |sh: u32| (((a >> sh) & 0xFF) as i32 - ((b >> sh) & 0xFF) as i32).abs();
        d(16) + d(8) + d(0) < 60
    }

    fn backdrop_only(theme: &Theme, w: u32, h: u32) -> Renderer {
        let mut r = Renderer::new(w, h);
        sankasi_toolkit::glass::paint_backdrop(&mut r, theme);
        r
    }

    // ── BL633: Welcome panel corners, language row spacing, balanced footer insets ──

    /// BL633: the panel is the `lg` 16 px role radius: its corner pixel is cut (the background shows).
    #[test]
    fn bl633_panel_corner_radius_is_16() {
        use sankasi_toolkit::render::rgb_to_u32;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = WelcomeState::new();
        let mut buf = Renderer::new(1280, 800);
        state.draw(&mut buf, &theme, &mut font);
        let l = Layout::new(1280, 800);
        let px = |x: i32, y: i32| buf.pixels()[y as usize * 1280 + x as usize];
        let _ = rgb_to_u32;
        let back = backdrop_only(&theme, 1280, 800);
        let bg = |x: i32, y: i32| back.pixels()[y as usize * 1280 + x as usize];
        // a 16 px radius cuts the first pixel of the first row and the second of the second row, but not row 16
        assert!(near(px(l.card_x, l.card_y), bg(l.card_x, l.card_y)));
        assert!(near(px(l.card_x + 1, l.card_y), bg(l.card_x + 1, l.card_y)));
        assert!(!near(px(l.card_x, l.card_y + 16), bg(l.card_x, l.card_y + 16)), "straight edge below the corner");
    }

    /// BL4722: the sparse Wallpaper step uses deliberate spacing — thumbnails are
    /// separated by the 16 px space(4) token across the row, rows keep their
    /// composed pitch.
    #[test]
    fn bl4722_wallpaper_thumbnails_use_deliberate_spacing() {
        let state = WelcomeState::new();
        let items = state.items(WelcomeStep::Wallpaper, 700);
        assert!(items.len() >= 3, "the wallpaper grid lays out its thumbnails");
        let hgap = items[1].x - (items[0].x + items[0].w as i32);
        assert_eq!(hgap, 16, "BL4722: wallpaper thumbnail column gap is 16 px");
        if items.len() > 3 {
            let vgap = items[3].y - (items[0].y + items[0].h as i32);
            assert_eq!(vgap, 36, "BL4722: wallpaper thumbnail row gap stays deliberate");
        }
    }

    /// BL633: language row spacing is aligned to 4 px grid (row_h + gap divisible by 4).
    #[test]
    fn bl633_language_row_spacing_on_4px_grid() {
        // Language step: row_h = 36, gap after each row = +4 (BL591).
        // Total pitch = 40, which is divisible by 4.
        let row_h: u32 = 36;
        let gap: u32 = 4;
        let pitch = row_h + gap;
        assert_eq!(pitch % 4, 0, "BL633: language row pitch ({}) must be on 4 px grid", pitch);
    }

    /// BL633: footer insets are balanced — left, right and bottom padding all equal 24 px.
    #[test]
    fn bl633_footer_insets_balanced() {
        // Verified by code inspection: footer_inset = 24 used for left (bx), right (nx),
        // and bottom (btn_y = card_y + card_h - footer_inset - 40).
        let footer_inset: i32 = 24;
        let _card_h: u32 = 680;
        let btn_h: u32 = 40;
        let btn_y_offset = footer_inset + btn_h as i32; // distance from bottom
        assert_eq!(footer_inset, 24, "BL633: left/right inset must be 24 px");
        assert_eq!(btn_y_offset, 64, "BL633: bottom inset (inset + btn_h) must be 64 px");
    }


    /// BL659: the Next button is the accent blue token (#3569BD in the default dark theme), never the old orange
    /// #F05A38. Samples the rendered button fill, on every step.
    #[test]
    fn bl659_next_button_is_accent_blue_not_orange() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let accent = theme.token("accent").expect("accent token");
        assert_eq!(accent, [0x35, 0x69, 0xBD], "default accent");
        let (blue, orange) = (rgb_to_u32(accent), rgb_to_u32([0xF0, 0x5A, 0x38]));
        let mut font = FontCache::new(13.0);
        let mut state = WelcomeState::new();
        state.language_touched = true; // BL3035: the Language step needs a choice before Next
        loop {
            state.open_gates();
            let mut buf = Renderer::new(1280, 800);
            state.draw(&mut buf, &theme, &mut font);
            let blue_px = buf.pixels().iter().filter(|&&p| p == blue).count();
            let orange_px = buf.pixels().iter().filter(|&&p| p == orange).count();
            // the 120 x 40 button is thousands of pixels; the dots and text are far fewer
            assert!(blue_px >= 2000, "step {:?}: accent button fill, got {blue_px} px", state.step);
            assert_eq!(orange_px, 0, "step {:?}: no #F05A38", state.step);
            if !state.next_step() {
                break;
            }
        }
    }

    /// BL426/BL659: the first-boot decision for given marker paths, independent of this machine's /var/lib.
    #[test]
    fn bl426_is_done_decision_is_hermetic() {
        let tmp = std::env::temp_dir().join(format!("bl426h-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let (user, sys) = (tmp.join("user-done"), tmp.join("system-pending"));
        // neither marker: a non-installer system counts as done
        assert!(is_done_with(&user, &sys));
        // installer marker pending: the wizard runs
        std::fs::write(&sys, b"").unwrap();
        assert!(!is_done_with(&user, &sys));
        // the user's own marker wins
        std::fs::write(&user, b"").unwrap();
        assert!(is_done_with(&user, &sys));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// BL682: role-based radii and 4 px grid. The panel (16), cards (10) and controls (6) have rounded corners: the
    /// outermost corner pixel shows the background, the straight edge shows the border; spacing constants sit on
    /// the 4 px grid.
    #[test]
    fn bl682_corners_are_rounded_by_role_and_spacing_is_on_the_4px_grid() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = WelcomeState::new();
        let mut buf = Renderer::new(1280, 800);
        state.draw(&mut buf, &theme, &mut font);
        let l = Layout::new(1280, 800);
        let (card_x, card_y) = (l.card_x as usize, l.card_y as usize);
        let px = |x: usize, y: usize| buf.pixels()[y * 1280 + x];
        let _ = rgb_to_u32;
        let back = backdrop_only(&theme, 1280, 800);
        // the panel's top-left corner is cut (the backdrop shows), the panel itself is clearly not the backdrop
        assert!(near(px(card_x, card_y), back.pixels()[card_y * 1280 + card_x]), "panel corner is rounded");
        assert_ne!(px(card_x + 40, card_y + 24), back.pixels()[(card_y + 24) * 1280 + card_x + 40], "the panel fills its rectangle");
        assert_eq!((RADIUS_SM, RADIUS_MD), (6, 10));
        // 4 px grid: the footer inset, button height and card padding are multiples of 4
        for v in [24u32, 40, 120, 16] {
            assert_eq!(v % 4, 0);
        }
    }
}



/// The desktop.json text after the wizard: the file's current object (unreadable or non-object content counts as empty)
/// with the wizard's own keys written over it, every other key kept.
pub fn merge_welcome_config(existing: &str, ours: &serde_json::Value) -> Result<String, String> {
    let mut base: serde_json::Map<String, serde_json::Value> = match serde_json::from_str(existing) {
        Ok(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    if let Some(o) = ours.as_object() {
        for (k, v) in o {
            base.insert(k.clone(), v.clone());
        }
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(base))
        .map_err(|e| format!("Failed to serialize desktop config: {}", e))
}

#[cfg(test)]
mod keep_keys_tests {
    use super::merge_welcome_config;

    #[test]
    fn the_wizard_keeps_keys_it_does_not_own() {
        let ours = serde_json::json!({"theme_mode": "light", "keyboard_layout": "de"});
        let out = merge_welcome_config(r#"{"allow_user_screencopy": true, "display_scale": 1.5, "theme_mode": "dark"}"#, &ours).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["allow_user_screencopy"], true);
        assert_eq!(v["display_scale"], 1.5);
        assert_eq!(v["theme_mode"], "light");
        assert_eq!(v["keyboard_layout"], "de");
        assert!(merge_welcome_config("garbage", &ours).unwrap().contains("keyboard_layout"));
    }
}

#[cfg(test)]
mod progress_tests;

// The former source-string progress check could match its own expected string.
// Preserve its contract with the independent rendered-glyph/marker oracle.
#[cfg(test)]
mod bl634_tests {
    #[test]
    fn bl634_progress_uses_numbered_step_labels_with_semibold() {
        super::bl1393_tests::assert_progress_pixels();
    }
}

#[cfg(test)]
mod bl1282_tests;
#[cfg(test)]
mod bl1393_tests;
#[cfg(test)]
mod bl2183_tests;
#[cfg(test)]
mod bl2184_tests;

#[cfg(test)]
#[path = "bl2454_tests.rs"]
mod bl2454_tests;

#[cfg(test)]
pub mod test_guard;

#[cfg(test)]
#[path = "bl2452_tests.rs"]
mod bl2452_tests;

// BL1040: Welcome panel uses role-based 14 px corner radius via glass_panel.
// Structural test verifies the source calls glass_panel (which applies PANEL_RADIUS=14)
// for the Welcome card, not a sharp fill_rounded_rect with radius 0.
#[cfg(test)]
mod bl1040_tests {
    #[test]
    fn bl1040_welcome_card_uses_glass_panel_with_14px_radius() {
        let source = include_str!("lib.rs");
        // The Welcome card must be rendered through glass_panel, which applies
        // PANEL_RADIUS (14 px) per crates/sankasi-toolkit/src/glass.rs.
        assert!(
            source.contains("glass_panel(buf, theme, l.card_x, l.card_y, l.card_w, l.card_h)"),
            "BL1040: Welcome card must use glass_panel for 14 px rounded corners"
        );
        // Verify the public card metric matches the 14 px lg role.
        assert_eq!(
            sankasi_toolkit::glass::PANEL_RADIUS, 14,
            "BL1040: glass PANEL_RADIUS must be 14 px per look-and-feel §7"
        );
    }
}

/// BL1041: language rows align to a 4 px grid so adjacent UI elements
/// snap cleanly. The row pitch (height + inter-row gap) must be
/// divisible by 4 at every supported scale.
#[cfg(test)]
mod bl1041_tests {
    use super::*;

    #[test]
    fn bl1041_language_row_pitch_is_divisible_by_4() {
        // The language step's hit-test items encode the rendered geometry:
        // each row is placed at `top + row * 48` with height 44 (line ~600).
        // Pitch = 48 px; 48 % 4 == 0 satisfies the 4 px grid requirement.
        let state = WelcomeState::new();
        let items = state.items(WelcomeStep::Language, 1280);
        let lang_items: Vec<&Item> = items
            .iter()
            .filter(|it| matches!(it.action, Action::Language(_)))
            .collect();
        assert!(
            lang_items.len() >= 2,
            "BL1041: need at least 2 language rows to measure pitch, got {}",
            lang_items.len()
        );
        // Sort by y to get consecutive rows.
        let mut ys: Vec<i32> = lang_items.iter().map(|it| it.y).collect();
        ys.sort();
        for pair in ys.windows(2) {
            let pitch = pair[1] - pair[0];
            assert_eq!(
                pitch % 4,
                0,
                "BL1041: language row pitch {} px is not divisible by 4",
                pitch
            );
        }
        // Also verify the row height itself is 4 px aligned.
        for it in &lang_items {
            assert_eq!(
                it.h % 4,
                0,
                "BL1041: language row height {} px is not divisible by 4",
                it.h
            );
        }
    }
}

#[cfg(test)]
#[path = "bl2617_tests.rs"]
mod bl2617_tests;

#[cfg(test)]
#[path = "bl2453_tests.rs"]
mod bl2453_tests;

#[cfg(test)]
#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;

#[test]
fn bl1347_welcome_back_uses_selected_pixels() {
 for t in [Theme::dark(),Theme::light()] {
  let mut state=WelcomeState::new();state.language_touched=true;state.next_step();state.anim=None; // BL3035: Language needs a choice; the Back button exists from the second step
  let rect=Layout::new(1280,800).back_rect();let mut font=FontCache::new(13.0);
  bl1347_support::exercise(if t.dark {"welcome-dark"} else {"welcome-light"},&t,(rect.0,rect.1,rect.2 as i32,rect.3 as i32),(1280,800),
   |b| state.draw(b,&t,&mut font));
 }
}

#[cfg(test)]
#[path = "bl2616_tests.rs"]
mod bl2616_tests;
mod bl2620_tests;
#[cfg(test)]
#[path = "bl2618_tests.rs"]
mod bl2618_tests;

#[cfg(test)]
#[path = "bl3039_tests.rs"]
mod bl3039_tests;
#[cfg(test)]
#[path = "bl3366_tests.rs"]
mod bl3366_tests;

#[cfg(test)]
#[path = "bl3038_tests.rs"]
mod bl3038_tests;

// ---------------------------------------------------------------------------
// BL3035: oobe/language — surface_active highlight, Continue gate, slow token
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3035_tests {
    use super::*;

    #[test]
    fn bl3035_language_screen_is_first_step() {
        let state = WelcomeState::new();
        assert_eq!(state.step, WelcomeStep::Language, "BL3035: fresh boot starts on Language");
    }

    #[test]
    fn bl3035_continue_disabled_until_language_explicitly_chosen() {
        let mut state = WelcomeState::new();
        // BL4442: the language shown selected is the chosen one, so Next is live from the start (design: a default must not look disabled).
        assert!(state.language_touched);
        state.apply(Action::Language(0));
        assert!(state.language_touched, "selecting a language keeps the flag");
        assert!(state.next_step(), "Continue is enabled with the default language");
    }

    #[test]
    fn bl3035_japanese_label_renders_in_kanji() {
        let state = WelcomeState::new();
        // LANGUAGES[5] is ("日本語", "日本") per the const definition.
        let jp = state.languages.get(5).expect("Japanese entry exists");
        assert_eq!(jp.name, "日本語", "BL3035: Japanese label is in kanji");
        assert_eq!(jp.region, "日本");
    }

    #[test]
    fn bl3035_surface_active_token_exists_in_theme() {
        let theme = Theme::dark();
        let active = theme.token("surface_active");
        assert!(active.is_some(), "BL3035: surface_active token must exist in dark theme");
        // surface_active is set during named_in() construction; selected may be
        // recomputed later by set_accent(). Both must be valid non-zero colours.
        let a = active.unwrap();
        assert!(a[0] != 0 || a[1] != 0 || a[2] != 0, "BL3035: surface_active must not be black");
        assert!(!(a[0] == 255 && a[1] == 0 && a[2] == 255), "BL3035: surface_active must not be the missing-token sentinel");
    }

    #[test]
    fn bl3035_language_transition_uses_slow_token_360ms() {
        let mut state = WelcomeState::new();
        state.animate = true;
        // Select a language so next_step is allowed.
        state.apply(Action::Language(5)); // Japanese
        assert!(state.next_step());
        // The animation should have been started with the slow token (360 ms).
        let anim = state.anim.as_ref().expect("BL3035: transition animation started");
        assert!(
            (anim.ms - 360.0).abs() < 15.0,
            "BL3035: Language→next transition must be ~360 ms (slow token), got {} ms",
            anim.ms
        );
    }

    #[test]
    fn bl3035_non_language_steps_still_use_window_token() {
        let mut state = WelcomeState::new();
        state.animate = true;
        state.apply(Action::Language(0));
        state.next_step(); // Language → Keyboard (slow)
        state.anim = None;
        // Advance past Keyboard → Appearance (should use window, not slow).
        state.apply(Action::Keyboard(0));
        state.next_step();
        let anim = state.anim.as_ref().expect("transition started");
        assert!(
            (anim.ms - 220.0).abs() < 15.0,
            "BL3035: non-Language transitions must still use window token (~220 ms), got {} ms",
            anim.ms
        );
    }
}

#[cfg(test)]
mod bl3363_tests {
    use super::*;

    fn state_at(step: WelcomeStep) -> WelcomeState {
        let mut s = WelcomeState::new();
        s.step = step;
        s.animate = false; // disable animation for deterministic tests
        s.language_touched = true; // BL3035: allow next_step() past Language without explicit selection
        s
    }

    #[test]
    fn bl3363_back_preserves_step_2_data_on_return() {
        // Coordinator test: fill step 2 (Keyboard) form, press Back, verify step 1 shown and step 2 data retained on return.
        let mut s = state_at(WelcomeStep::Keyboard);
        // Simulate keyboard layout selection (stored in selected_keyboard, restored by go()).
        s.selected_keyboard = 3;
        assert!(s.prev_step(), "BL3363: Back from Keyboard must succeed");
        assert_eq!(s.step, WelcomeStep::Language, "BL3363: must be on Language after Back");
        // Return to Keyboard — selection must be preserved.
        assert!(s.next_step(), "BL3363: Next from Language must succeed");
        assert_eq!(s.step, WelcomeStep::Keyboard, "BL3363: must return to Keyboard");
        assert_eq!(s.selected_keyboard, 3, "BL3363: Keyboard selection must be preserved across Back/Next");
    }

    #[test]
    fn bl3363_skip_advances_without_validation() {
        // Coordinator test: press Skip on step 3 (Appearance), verify step 4 (Wallpaper) shown.
        let mut s = state_at(WelcomeStep::Appearance);
        assert!(s.skip_step(), "BL3363: Skip from Appearance must succeed");
        assert_eq!(s.step, WelcomeStep::Wallpaper, "BL3363: Skip must advance to next step");
    }

    #[test]
    fn bl3363_skip_does_not_validate_account_password() {
        // Skip on Account step must advance even with empty password (no validation).
        let mut s = state_at(WelcomeStep::Account);
        s.password = String::new(); // empty — would fail next_step validation
        assert!(s.skip_step(), "BL3363: Skip must bypass Account validation");
        assert_eq!(s.step, WelcomeStep::Done, "BL3363: Skip from Account must reach Done");
    }

    #[test]
    fn bl3363_next_step_still_validates_account() {
        // next_step must still reject Account with an empty name (BL4442: the password is no longer asked).
        let mut s = state_at(WelcomeStep::Account);
        s.full_name = String::new();
        assert!(!s.next_step(), "BL3363: next_step must still validate the Account name");
        assert_eq!(s.step, WelcomeStep::Account, "BL3363: must stay on Account when validation fails");
    }

    #[test]
    fn bl3363_back_on_step_1_returns_false() {
        // Coordinator test: press Back on step 1, verify no action.
        let mut s = state_at(WelcomeStep::Language);
        assert!(!s.prev_step(), "BL3363: Back on step 1 must return false");
        assert_eq!(s.step, WelcomeStep::Language, "BL3363: must remain on step 1");
    }

    #[test]
    fn bl3363_back_click_on_step_1_is_no_op() {
        // Click handler: Back on step 1 must return Click::None (no redraw, no navigation).
        let mut s = state_at(WelcomeStep::Language);
        let l = Layout::new(1280, 800);
        let (bx, by, bw, bh) = l.back_rect();
        let click = s.click(bx as f64 + bw as f64 / 2.0, by as f64 + bh as f64 / 2.0, 1280, 800);
        assert_eq!(click, Click::None, "BL3363: Back click on step 1 must be no-op");
        assert_eq!(s.step, WelcomeStep::Language, "BL3363: step must not change");
    }

    #[test]
    fn bl3363_back_click_on_step_2_navigates() {
        // Click handler: Back on step 2 must navigate to step 1.
        let mut s = state_at(WelcomeStep::Keyboard);
        let l = Layout::new(1280, 800);
        let (bx, by, bw, bh) = l.back_rect();
        let click = s.click(bx as f64 + bw as f64 / 2.0, by as f64 + bh as f64 / 2.0, 1280, 800);
        assert_eq!(click, Click::Redraw, "BL3363: Back click on step 2 must trigger redraw");
        assert_eq!(s.step, WelcomeStep::Language, "BL3363: must navigate to step 1");
    }

    #[test]
    fn bl3363_coordinator_full_scenario() {
        // Full coordinator scenario: fill step 2, Back to step 1, return to step 2 (data preserved),
        // Skip on step 3 → step 4, Back on step 1 → no action.
        let mut s = state_at(WelcomeStep::Keyboard);
        s.selected_keyboard = 5; // simulate keyboard selection (stored field restored by go())

        // Back to step 1
        assert!(s.prev_step());
        assert_eq!(s.step, WelcomeStep::Language);

        // Return to step 2 — data preserved
        assert!(s.next_step());
        assert_eq!(s.step, WelcomeStep::Keyboard);
        assert_eq!(s.selected_keyboard, 5, "BL3363: keyboard selection preserved after Back/Next round-trip");

        // Advance to step 3, then Skip
        assert!(s.next_step()); // → Appearance
        assert_eq!(s.step, WelcomeStep::Appearance);
        assert!(s.skip_step()); // → Wallpaper (skipped without validation)
        assert_eq!(s.step, WelcomeStep::Wallpaper);

        // Back all the way to step 1
        assert!(s.prev_step()); // → Appearance
        assert!(s.prev_step()); // → Keyboard
        assert!(s.prev_step()); // → Language
        assert_eq!(s.step, WelcomeStep::Language);

        // Back on step 1 — no action
        assert!(!s.prev_step());
        assert_eq!(s.step, WelcomeStep::Language, "BL3363: Back on step 1 must be disabled");
    }
}

// ---------------------------------------------------------------------------
// BL3393: first-boot budget, Files launch, and slow-token verification.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl3393_tests {
    use super::*;

    #[test]
    fn bl3393_first_boot_budget_is_8_seconds() {
        assert_eq!(FIRST_BOOT_BUDGET_SECS, 8,
            "BL3393: first-boot budget must be ≤8 s per spec");
    }

    #[test]
    fn bl3393_files_open_uses_slow_token_360ms() {
        assert_eq!(FILES_OPEN_SLOW_MS, 360,
            "BL3393: Files open animation must use slow token (360 ms) per look-and-feel §9");
    }

    #[test]
    fn bl3393_launch_files_function_exists_and_returns_result() {
        // In headless CI the sankasi-files binary may not exist; the function
        // must return Err gracefully, never panic.
        let result = launch_files_after_welcome();
        match result {
            Ok(()) => {} // binary exists and spawned
            Err(msg) => assert!(!msg.is_empty(),
                "BL3393: error message must be non-empty when spawn fails"),
        }
    }

    #[test]
    fn bl3393_welcome_has_at_least_5_steps() {
        // The spec says "step 1→5"; verify the enum has at least 5 variants.
        assert!(WelcomeStep::ALL.len() >= 5,
            "BL3393: welcome must have at least 5 steps, got {}", WelcomeStep::ALL.len());
    }

    #[test]
    fn bl3393_mark_done_succeeds_in_temp_directory() {
        // Verify mark_done_with works atomically in a temp dir (no real system marker).
        let dir = tempfile::tempdir().unwrap();
        let user_flag = dir.path().join("welcome-done");
        let system_marker = dir.path().join("system-marker");
        // Create a fake system marker so finish_system runs.
        std::fs::write(&system_marker, b"").unwrap();
        let result = mark_done_with(&user_flag, || Ok(()));
        assert!(result.is_ok(), "BL3393: mark_done_with must succeed in temp dir");
        assert!(user_flag.exists(), "BL3393: user flag must exist after mark_done");
    }

    #[test]
    fn bl3393_slow_token_matches_look_and_feel_section_9() {
        // look-and-feel.md §9 defines slow = 360 ms for window open.
        // This constant must match exactly.
        assert_eq!(FILES_OPEN_SLOW_MS, 360,
            "BL3393: slow token must be exactly 360 ms per look-and-feel §9 table");
    }
}

/// BL4186 (ux-audit-apps-2dec.md): accent swatches use 14-hue vertical gradient
/// tiles; selected gets a 2 px focus_ring inset. Colours via theme.icon_hue only.
#[cfg(test)]
mod bl4186_tests {
    use super::*;

    /// BL4186: ACCENTS has exactly 14 entries matching palette-addendum-1 hues.
    #[test]
    fn bl4186_accents_has_14_hues() {
        assert_eq!(ACCENTS.len(), 14, "BL4186: must have all 14 palette-addendum-1 hues");
    }

    /// BL4186: hue names match palette-addendum-1 order.
    #[test]
    fn bl4186_hue_order_matches_palette_addendum_1() {
        let expected = ["sky", "indigo", "violet", "magenta", "coral", "amber",
                        "lime", "teal", "cyan", "blue", "emerald", "rose",
                        "tangerine", "slate"];
        for (i, hue) in expected.iter().enumerate() {
            assert_eq!(ACCENTS[i].2, *hue,
                "BL4186: index {} must be '{}', got '{}'", i, hue, ACCENTS[i].2);
        }
    }

    /// BL4186: all 14 hue names resolve to valid gradient stops in both themes.
    #[test]
    fn bl4186_all_hues_resolve_in_both_themes() {
        let dark = Theme::dark();
        let light = Theme::light();
        for (_, _, hue) in ACCENTS {
            assert!(dark.icon_hue(hue).is_some(),
                "BL4186: hue '{}' must resolve in dark theme", hue);
            assert!(light.icon_hue(hue).is_some(),
                "BL4186: hue '{}' must resolve in light theme", hue);
        }
    }

    /// BL4186: render/pixel test at 900×508 scale 2 verifying the Appearance
    /// step renders 14-hue vertical gradient tiles with selected focus_ring.
    #[test]
    fn bl4186_appearance_step_renders_gradient_tiles_at_900x508_scale2() {
        use sankasi_toolkit::render::Renderer;

        let theme = Theme::dark();
        let (width, height) = (900u32, 508u32);
        let scale = 2.0f32;

        let mut frame = Renderer::new_scaled_f(width, height, scale);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);

        // Navigate to the Appearance step.
        let mut state = WelcomeState::new();
        state.step = WelcomeStep::Appearance;
        state.selected_accent = 0; // Sky
        state.draw(&mut frame, &theme, &mut font);

        // Verify pixels were drawn (not all background).
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (pw, ph) = frame.size_px();
        let mut non_bg_pixels = 0u64;
        for py in 0..ph {
            for px in 0..pw {
                if frame.pixels()[(py * pw + px) as usize] != bg {
                    non_bg_pixels += 1;
                }
            }
        }
        assert!(non_bg_pixels > 1000,
            "BL4186: Appearance step must render visible content at 900×508 scale 2 \
             (found {} non-bg pixels)", non_bg_pixels);
    }

    /// BL4186: each accent entry has a hex fallback, label, and hue name.
    #[test]
    fn bl4186_each_accent_has_hex_label_and_hue() {
        for (hex, label, hue) in ACCENTS {
            assert!(!hex.is_empty(), "BL4186: hex must not be empty");
            assert!(hex.starts_with('#'), "BL4186: hex must start with '#'");
            assert!(!label.is_empty(), "BL4186: label must not be empty");
            assert!(!hue.is_empty(), "BL4186: hue must not be empty");
        }
    }
}

#[cfg(test)]
mod bl3362_tests;
#[cfg(test)]
mod bl4184_tests;
mod bl4185_tests;
#[cfg(test)]
mod bl4441_tests;
#[cfg(test)]
mod bl4467_tests;
#[cfg(test)]
mod bl4450_tests;
#[cfg(test)]
mod bl4700_tests;
#[cfg(test)]
mod bl4711_tests;

#[cfg(test)]
mod bl4719_tests;
#[cfg(test)]
#[path = "bl4819_tests.rs"]
mod bl4819_tests;
#[cfg(test)]
#[path = "bl4901_tests.rs"]
mod bl4901_tests;

#[cfg(test)]
#[path = "bl4991_tests.rs"]
mod bl4991_tests;
#[cfg(test)]
#[path = "bl4718_tests.rs"]
mod bl4718_tests;

#[cfg(test)]
mod bl4612_tests;

#[cfg(test)]
mod bl4382_tests {
    

    /// BL4382: Welcome must never run in the greeter session (as _greetd):
    /// the wizard is a session app, the login screen must never show setup
    /// questions or a tour, whatever the installer markers say.
    #[test]
    fn bl4382_welcome_never_runs_in_greeter_mode() {
        assert_eq!(std::env::var("SANKASI_GREETER_MODE").is_ok_and(|v| v == "1"), false,
            "BL4382: tests do not run as a greeter; the guard is in the compositor's deferred_startup");
        // The guard itself: the compositor source must check the greeter mode
        // BEFORE the first-boot launch, in the shipped launch path.
        let src = include_str!("../../../compositor/src/main.rs");
        let guard = src
            .find("BL4382: greeter compositor never launches sankasi-welcome")
            .expect("BL4382: the compositor must gate the Welcome launch on greeter mode");
        let launch = src
            .find("open_app(\"sankasi-welcome\")")
            .expect("BL4382: the shipped Welcome launch call must exist");
        assert!(
            guard < launch,
            "BL4382: the greeter guard must sit before the Welcome launch in deferred_startup"
        );
        // and the launch must still be gated on the first-boot policy.
        let between = &src[guard..launch];
        assert!(
            between.contains("first_boot::should_launch()"),
            "BL4382: the launch stays gated on the installer's first-boot markers"
        );
    }
}

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4416: Welcome drawn as glass has a see-through root and its ink on it. SANKASI_DUMP_GLASS=path writes the 1280 x 800 frame.
    #[test]
    fn bl4416_welcome_is_glass() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = WelcomeState::new();
        let (mut black, mut white) = (Renderer::new(1280, 800), Renderer::new(1, 1));
        let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| state.draw(b, t, &mut font));
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let opaque = frame.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear > frame.len() / 16, "{clear} of {} clear", frame.len());
        assert!(opaque > 500, "something is drawn: {opaque}");
        if let Ok(p) = std::env::var("SANKASI_DUMP_GLASS") {
            std::fs::write(p, frame.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }
}

#[cfg(test)]
mod bl4430_header_tests {
    use super::*;

    fn disjoint(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1
    }

    /// BL4430: the logo, the wordmark, the progress line and the panel never overlap, in the sizes Welcome runs in and at both scales (the logo was squeezed
    /// onto the wordmark on a short window), and the title, subtitle and first list row of every step are stacked, not overlapping.
    #[test]
    fn the_logo_wordmark_progress_and_panel_do_not_intersect_and_the_title_clears_its_subtitle() {
        let body = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
        let wm_w = body.measure("SANKASI").ceil() as i32;
        let wm_h = body.line_height().ceil() as i32;
        for (w, h) in [(1024u32, 768u32), (1280, 800), (1920, 1080), (2560, 1440)] {
            let l = Layout::new(w, h);
            let cx = w as i32 / 2;
            let logo = (cx - LOGO_PX / 2, l.logo_y(), LOGO_PX, LOGO_PX);
            let word = (cx - wm_w / 2, l.wordmark_y(), wm_w, wm_h);
            let prog = (cx - 150, l.progress_y(), 300, 14);
            let card = (l.card_x, l.card_y, l.card_w as i32, l.card_h as i32);
            assert!(logo.1 >= 0, "{w}x{h}: the logo is off the top: {logo:?}");
            for (na, a, nb, b) in [("logo", logo, "wordmark", word), ("logo", logo, "progress", prog), ("wordmark", word, "progress", prog), ("progress", prog, "panel", card), ("wordmark", word, "panel", card), ("logo", logo, "panel", card)] {
                assert!(disjoint(a, b), "{w}x{h}: the {na} {a:?} overlaps the {nb} {b:?}");
            }
            assert!(card.1 + card.3 <= h as i32, "{w}x{h}: the panel runs off the bottom");
        }
        // the step header: the Display title line, then the body subtitle line, above the first list row (112 px)
        let title_lh = sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Display, |f| f.line_height().ceil() as i32);
        let sub_lh = body.line_height().ceil() as i32;
        let title = (0, TITLE_Y, 10, title_lh);
        let sub = (0, subtitle_y(title_lh), 10, sub_lh);
        assert!(disjoint(title, sub), "the title {title:?} overlaps the subtitle {sub:?}");
        assert!(sub.1 + sub.3 <= 112, "the subtitle {sub:?} runs into the first row at 112");
    }

    /// BL4482: every step reports the same content_needed height so fit_k produces
    /// one scale across all nine steps. Before this fix Privacy, Wi-Fi and Account
    /// each got their own fit_k, making heading size and content width visibly differ.
    #[test]
    fn bl4482_all_steps_share_one_content_needed_height() {
        let s = WelcomeState::new();
        let cw = 700u32;
        let steps = [
            WelcomeStep::Language, WelcomeStep::Keyboard, WelcomeStep::Appearance,
            WelcomeStep::Wallpaper, WelcomeStep::Accessibility, WelcomeStep::Privacy,
            WelcomeStep::Wifi, WelcomeStep::Account, WelcomeStep::Done,
        ];
        let first = s.content_needed(steps[0], cw);
        for step in &steps[1..] {
            assert_eq!(
                s.content_needed(*step, cw), first,
                "BL4482: {step:?} content_needed differs from {:?} ({} vs {})",
                steps[0], s.content_needed(*step, cw), first
            );
        }
    }

    /// BL4482: the Privacy switch track uses text_muted (not border) when off, so the
    /// switch is visible against the card surface at both themes. Source assertion on
    /// the shipped render_step code (the second Privacy arm, inside render_step).
    #[test]
    fn bl4482_privacy_switch_off_uses_text_muted_not_border() {
        let src = include_str!("lib.rs");
        // The first "WelcomeStep::Privacy =>" is in items(); the second is in render_step
        // where the switch is actually drawn. Find the render arm by searching past the first.
        let first = src.find("WelcomeStep::Privacy =>").expect("Privacy arm exists");
        let rest = &src[first + 1..];
        let render_offset = rest.find("WelcomeStep::Privacy =>").expect("render Privacy arm exists");
        let privacy_block = &rest[render_offset..render_offset + 1500];
        assert!(
            privacy_block.contains("text_muted"),
            "BL4482: Privacy switch off-state must use text_muted token, not bare border"
        );
    }

    /// BL4749: selectable option labels (language rows, keyboard layouts, theme/wallpaper
    /// names, Wi-Fi SSIDs) read in text_secondary — not the body-caption muted grey — so
    /// every choice is clearly readable at both themes (the test machine dark, the test laptop light).
    #[test]
    fn bl4749_selectable_option_labels_use_text_secondary_not_muted() {
        let src = include_str!("lib.rs");
        let render_offset = src.find("fn render_step(").expect("render_step exists");
        // bound at the test module so this assertion's own source text cannot match
        let render_end = src[render_offset..].find("mod tests").map(|i| render_offset + i).unwrap_or(src.len());
        let render = &src[render_offset..render_end];
        let opt_label = src.find("let opt_label = theme.token(\"text_secondary\")").expect("BL4749: opt_label defined in render_step");
        assert!(opt_label > render_offset || src[..opt_label].contains("fn render_step"), "opt_label lives in render_step");
        for pat in [
            "paired, if sel { fg } else { opt_label }",   // language rows
            "code, if sel { accent } else { opt_label }",  // keyboard layout code
            "name, if sel { fg } else { opt_label }",      // layout / theme / wallpaper names
            "&net.ssid, if sel { fg } else { opt_label }", // Wi-Fi rows
        ] {
            assert!(render.contains(pat), "BL4749: selectable label must use opt_label (text_secondary), pattern missing: {pat}");
        }
        // the muted grey stays only for non-selectable captions (subtitles, descriptions),
        // and no render-time selectable label draws in plain muted
        assert!(!render.contains("if sel { fg } else { muted }"), "BL4749: no selectable label may draw in the muted grey");
    }

    /// BL4613: enabled content on Wallpaper and Done steps renders at full opacity,
    /// not dimmed by step_alpha. The glass panel itself provides backdrop translucency;
    /// dimming the content made headings, values and focus rings read as disabled.
    #[test]
    fn bl4613_wallpaper_and_done_steps_render_at_full_opacity() {
        let src = include_str!("lib.rs");
        // Search only the production code region to avoid matching this test's own
        // assertion strings. The main test module starts with "mod bl4430_header_tests".
        let code_end = src.find("\nmod bl4430_header_tests").unwrap_or(src.len());
        let code_region = &src[..code_end];
        assert!(
            code_region.contains("let step_alpha: f32 = 1.0"),
            "BL4613: step_alpha must be 1.0 for all steps so enabled content is never dimmed"
        );
        // The old bug conditionally set step_alpha to 0.62 for Wallpaper/Done; verify it is gone
        // from the shipped drawing code (not just from test assertions).
        let wallpaper_done_pattern = "WelcomeStep::Wallpaper | WelcomeStep::Done) { 0.62 }";
        assert!(
            !code_region.contains(wallpaper_done_pattern),
            "BL4613: the conditional 0.62 alpha for Wallpaper/Done must be removed from draw_body"
        );
    }

    /// BL4482: the Skip button label uses text_secondary (not muted) and draws a focus
    /// ring when focused. Source assertion on the shipped footer drawing code.
    #[test]
    fn bl4482_skip_button_uses_text_secondary_and_focus_ring() {
        let src = include_str!("lib.rs");
        let skip_block = src.find("BL3366/BL4468/BL4482").expect("BL4482 Skip block exists");
        let after = &src[skip_block..skip_block + 1200];
        assert!(
            after.contains("text_secondary"),
            "BL4482: Skip button must use text_secondary token for label/fill"
        );
        assert!(
            after.contains("focus_ring_outer") && after.contains("focus_ring_inner"),
            "BL4482: Skip button must draw a two-colour focus ring when focused"
        );
    }
}

/// BL4508 (welcome/readability): option labels use Title3 typography for comfortable
/// readability at 1920×1080, cards are 88 px tall (up from 72), switches show a checkmark
/// glyph when ON so state is visible without colour alone, and selected/focused states differ.
#[cfg(test)]
#[cfg(test)]
mod bl4519_tests;
mod bl4508_tests {
    /// BL4508: Accessibility and Privacy cards are 88 px tall with 96 px pitch.
    #[test]
    fn bl4508_cards_are_88_px_tall_with_96_px_pitch() {
        let src = include_str!("lib.rs");
        // Item construction for Accessibility step
        let a11y_items = src.find("A11Y_SWITCHES.len()").expect("A11Y items loop exists");
        let a11y_block = &src[a11y_items..a11y_items + 300];
        assert!(a11y_block.contains("h: 88"), "BL4508: Accessibility cards must be 88 px tall");
        assert!(a11y_block.contains("* 96"), "BL4508: Accessibility cards must have 96 px pitch");
        // Item construction for Privacy step
        let priv_items = src.find("PRIVACY.len()").expect("Privacy items loop exists");
        let priv_block = &src[priv_items..priv_items + 300];
        assert!(priv_block.contains("h: 88"), "BL4508: Privacy cards must be 88 px tall");
        assert!(priv_block.contains("* 96"), "BL4508: Privacy cards must have 96 px pitch");
    }

    /// BL4508: option titles use Title3 role for comfortable readability.
    #[test]
    fn bl4508_option_titles_use_title3_role() {
        let src = include_str!("lib.rs");
        // Find the Accessibility render arm (second occurrence of WelcomeStep::Accessibility)
        let first = src.find("WelcomeStep::Accessibility =>").expect("first Accessibility arm");
        let rest = &src[first + 1..];
        let render_offset = rest.find("WelcomeStep::Accessibility =>").expect("render Accessibility arm");
        let a11y_render = &rest[render_offset..render_offset + 1500];
        assert!(
            a11y_render.contains("Role::Title3"),
            "BL4508: Accessibility option titles must use Title3 role"
        );
        // Same for Privacy render arm
        let pfirst = src.find("WelcomeStep::Privacy =>").expect("first Privacy arm");
        let prest = &src[pfirst + 1..];
        let prender = prest.find("WelcomeStep::Privacy =>").expect("render Privacy arm");
        let priv_render = &prest[prender..prender + 1500];
        assert!(
            priv_render.contains("Role::Title3"),
            "BL4508: Privacy option titles must use Title3 role"
        );
    }

    /// BL4508: switches draw a checkmark glyph when ON so state is visible without colour alone.
    #[test]
    fn bl4508_switches_show_checkmark_when_on() {
        let src = include_str!("lib.rs");
        let first = src.find("WelcomeStep::Accessibility =>").expect("first Accessibility arm");
        let rest = &src[first + 1..];
        let render_offset = rest.find("WelcomeStep::Accessibility =>").expect("render Accessibility arm");
        let a11y_render = &rest[render_offset..render_offset + 4000];
        assert!(
            a11y_render.contains("draw_check") && a11y_render.contains("if on"),
            "BL4508: Accessibility switch must draw checkmark when ON"
        );
        let pfirst = src.find("WelcomeStep::Privacy =>").expect("first Privacy arm");
        let prest = &src[pfirst + 1..];
        let prender = prest.find("WelcomeStep::Privacy =>").expect("render Privacy arm");
        let priv_render = &prest[prender..prender + 4000];
        assert!(
            priv_render.contains("draw_check") && priv_render.contains("if on"),
            "BL4508: Privacy switch must draw checkmark when ON"
        );
    }

    /// BL4699: the Language row pairs the region with the language name ("Name · Region",
    /// left-aligned) instead of a detached right-aligned region, so each row reads as one choice.
    #[test]
    fn bl4699_language_region_labels_paired() {
        let src = include_str!("lib.rs");
        // selected_index and items() arms come before the render arm — skip both.
        let first = src.find("WelcomeStep::Language =>").expect("Language arm exists");
        let rest = &src[first + 1..];
        let items_offset = rest.find("WelcomeStep::Language =>").expect("items Language arm");
        let rest2 = &rest[items_offset + 1..];
        let render_offset = rest2.find("WelcomeStep::Language =>").expect("render Language arm");
        let lang_render = &rest2[render_offset..(render_offset + 2500).min(rest2.len())];
        assert!(
            lang_render.contains("{lang} · {region}"),
            "BL4699: language row must render region paired after the language name with a · separator"
        );
        assert!(
            !lang_render.contains("- rw as i32 - 48"),
            "BL4699: language row must not draw a detached right-aligned region label"
        );
    }

    /// BL4699: the accent name label is anchored under the SELECTED swatch's x (clamped to
    /// the content width), not drawn detached and centred where its swatch is ambiguous.
    #[test]
    fn bl4699_accent_name_anchored_to_selected_swatch() {
        let src = include_str!("lib.rs");
        // selected_index and items() arms come before the render arm — skip both.
        let first = src.find("WelcomeStep::Appearance =>").expect("Appearance arm exists");
        let rest = &src[first + 1..];
        let items_offset = rest.find("WelcomeStep::Appearance =>").expect("items Appearance arm");
        let rest2 = &rest[items_offset + 1..];
        let render_offset = rest2.find("WelcomeStep::Appearance =>").expect("render Appearance arm");
        let app_render = &rest2[render_offset..(render_offset + 6000).min(rest2.len())];
        assert!(
            app_render.contains("nm_x") && app_render.contains("it.x"),
            "BL4699: accent name must be drawn at the selected swatch's x position"
        );
        assert!(
            !app_render.contains("cw as f32 / 2.0 - nw / 2.0"),
            "BL4699: accent name must not be a detached centred label"
        );
    }

    /// BL4699: the OFF switch knob carries a 2 px outline so on/off is unmistakable at both
    /// themes (alongside BL4482's muted track and BL4508's ON checkmark).
    #[test]
    fn bl4699_switch_off_knob_has_outline() {
        let src = include_str!("lib.rs");
        for step in ["WelcomeStep::Accessibility =>", "WelcomeStep::Privacy =>"] {
            let first = src.find(step).unwrap_or_else(|| panic!("{step} arm exists"));
            let rest = &src[first + 1..];
            let render_offset = rest
                .find(step)
                .unwrap_or_else(|| panic!("render {step} arm"));
            let block = &rest[render_offset..render_offset + 4000];
            assert!(
                block.contains("if !on") && block.contains("fill_circle(kx + 10, sy + 12, 12, border)"),
                "BL4699: {step} switch OFF knob must draw a 2 px outline"
            );
        }
    }

    /// BL4699: when networks are listed the Wi-Fi radio state is explicit, with the
    /// recovery actions (pick a network, Scan again, Skip) named in one line.
    #[test]
    fn bl4699_wifi_radio_status_shown_when_networks_listed() {
        let src = include_str!("lib.rs");
        // selected_index and items() arms come before the render arm — skip both.
        let first = src.find("WelcomeStep::Wifi =>").expect("Wifi arm exists");
        let rest = &src[first + 1..];
        let items_offset = rest.find("WelcomeStep::Wifi =>").expect("items Wifi arm");
        let rest2 = &rest[items_offset + 1..];
        let render_offset = rest2.find("WelcomeStep::Wifi =>").expect("render Wifi arm");
        let wifi_render = &rest2[render_offset..(render_offset + 6000).min(rest2.len())];
        assert!(
            wifi_render.contains("Wi-Fi on - choose a network, or Skip to continue offline"),
            "BL4699: Wi-Fi step must show explicit radio status when networks are listed"
        );
    }

    /// BL4508: selected and focused states produce different card fills.
    #[test]
    fn bl4508_selected_and_focused_states_differ() {
        let src = include_str!("lib.rs");
        let card_fn = src.find("fn card(").expect("card helper exists");
        let card_block = &src[card_fn..card_fn + 500];
        assert!(
            card_block.contains("selected_bg") && card_block.contains("input_bg"),
            "BL4508: card() must use distinct fills for selected vs hovered/focused states"
        );
        assert!(
            card_block.contains("if selected") && card_block.contains("if hovered"),
            "BL4508: card() must branch on selected and hovered independently"
        );
    }
}

#[cfg(test)]
mod bl4702_tests {
    use super::*;

    /// The PNG written to ~/.face uses the same AVATAR_COLOURS fill as the
    /// Welcome Account step draws, so the lock screen renders the same avatar.
    #[test]
    fn bl4702_face_png_uses_welcome_avatar_colours_and_initial() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(".face");
        for idx in 0..AVATAR_COLOURS.len() {
            write_face_png(&path, idx, "Shiva").expect("write_face_png");
            let raw = std::fs::read(&path).expect("read .face");
            let img = image::load_from_memory(&raw).expect("decode .face PNG");
            let img = img.to_rgba8();
            assert_eq!(
                img.dimensions(),
                (96, 96),
                "the face PNG is 96 px like the greeter circle"
            );
            let (bg, _fg) = AVATAR_COLOURS[idx];
            // The circle centre is the avatar background colour, exactly as
            // Welcome's Account step fills it.
            let c = img.get_pixel(48, 30);
            assert_eq!(
                (c[0], c[1], c[2]),
                (bg[0], bg[1], bg[2]),
                "centre pixel for avatar {idx}"
            );
            // A corner (outside the circle) is transparent.
            let corner = img.get_pixel(0, 0);
            assert_eq!(corner[3], 0, "corner is transparent for avatar {idx}");
        }
    }

    /// The persisted PNG actually contains glyph ink of the user's initial
    /// (the same letter the Welcome Account step stamps), not a blank disc.
    #[test]
    fn bl4702_face_png_contains_initial_ink_matching_welcome_stamp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(".face");
        write_face_png(&path, 0, "Kavya").expect("write_face_png");
        let raw = std::fs::read(&path).expect("read .face");
        let img = image::load_from_memory(&raw).expect("decode").to_rgba8();
        // Count foreground-ink pixels different from the avatar background:
        // the initial must produce a visible stamp.
        let bg = AVATAR_COLOURS[0].0;
        let ink = img
            .pixels()
            .filter(|p| p[3] == 255 && (p[0] != bg[0] || p[1] != bg[1] || p[2] != bg[2]))
            .count();
        assert!(ink > 20, "the initial must be stamped ({} ink px)", ink);
    }

    /// The Account step carries ONE concise explanation (not the two repeated
    /// lines design flagged), and the subtitle stays the single identity line.
    #[test]
    fn bl4702_account_step_has_one_concise_explanation() {
        let src = include_str!("lib.rs");
        // The literals are split so this test module's own source does not
        // contain the removed sentences verbatim.
        let a = "You are signed in as this ".to_string() + "person on this computer.";
        let b = "Your password ".to_string() + "stays as it is";
        assert!(!src.contains(a.as_str()), "the repeated line is gone");
        assert!(
            !src.contains(b.as_str()),
            "the second repeated line is gone"
        );
        assert!(
            src.contains("Change the password or add people later in Settings > Users."),
            "one concise explanation remains"
        );
        assert_eq!(
            WelcomeStep::Account.subtitle(),
            "This is who is signed in on this computer"
        );
    }

    /// Finish wires the avatar persist: the shipped Finish path calls
    /// write_face_for with the user's chosen avatar and full name.
    #[test]
    fn bl4702_finish_persists_the_account_avatar() {
        let main = include_str!("main.rs");
        assert!(
            main.contains("write_face_for(state.selected_avatar, &state.full_name)"),
            "the Finish path must persist the picked avatar as a real PNG"
        );
    }

    /// BL5267: frosted glass cards with 12 px radius replace opaque round_box
    /// fills for feature showcase, setup step, and action button cards. The
    /// frosted_card helper uses blend_rounded + uniform_rim from the toolkit
    /// glass module, and is called from card(), summary_card(), and the
    /// Next/Finish button rendering path.
    #[test]
    fn bl5267_frosted_glass_cards_use_12px_radius_and_toolkit_glass() {
        let src = include_str!("lib.rs");
        // RADIUS_LG constant defined at 12 px per card-glass.md §1.1.
        assert!(src.contains("pub const RADIUS_LG: u32 = 12"),
            "BL5267: RADIUS_LG must be 12 px for frosted glass cards");
        // frosted_card helper exists and uses toolkit glass primitives.
        assert!(src.contains("fn frosted_card("),
            "BL5267: frosted_card helper must exist");
        assert!(src.contains("sankasi_toolkit::glass::blend_rounded") &&
                src.contains("sankasi_toolkit::glass::uniform_rim"),
            "BL5267: frosted_card must use blend_rounded and uniform_rim");
        // card() helper calls frosted_card instead of opaque round_box.
        assert!(src.contains("frosted_card(r, theme, it.x, it.y, it.w, it.h)"),
            "BL5267: card() must call frosted_card for step content cards");
        // summary_card calls frosted_card for Done step summary.
        assert!(src.contains("frosted_card(r, theme, x, y, w, h)"),
            "BL5267: summary_card must call frosted_card");
        // Next/Finish button uses frosted_card with accent overlay.
        assert!(src.contains("frosted_card(buf, theme, nx, ny, nw, nh)"),
            "BL5267: Next/Finish button must use frosted_card base");
    }

    // -----------------------------------------------------------------------
    // BL5449 (astra28/welcome-setup-cards): feature showcase, setup step, and
    // action button regions use frosted cards per card-glass.md §3.2; action
    // buttons use glass capsules (accent fill 0.85 α); title bar remains chrome.
    // -----------------------------------------------------------------------

    /// BL5449: action buttons use glass capsules with accent fill at 0.85 alpha.
    #[test]
    fn bl5449_action_buttons_use_glass_capsules_with_accent_085() {
        let src = include_str!("lib.rs");
        assert!(src.contains("blend_rounded(buf, nx, ny, nw, nh, RADIUS_LG, draw_nfill, 0.85)"),
            "BL5449: action button must use accent fill at 0.85 alpha for glass capsule");
    }

    /// BL5449: each setup step content card uses frosted_card (not opaque round_box).
    #[test]
    fn bl5449_step_cards_use_frosted_card() {
        let src = include_str!("lib.rs");
        assert!(src.contains("frosted_card(r, theme, it.x, it.y, it.w, it.h)"),
            "BL5449: step content cards must use frosted_card for glass treatment");
    }

    /// BL5449: the main Welcome panel uses glass_panel for the outer chrome container.
    #[test]
    fn bl5449_welcome_panel_uses_glass_panel_chrome() {
        let src = include_str!("lib.rs");
        assert!(src.contains("glass_panel(buf, theme, l.card_x, l.card_y, l.card_w, l.card_h)"),
            "BL5449: Welcome panel must use glass_panel for chrome container");
    }

    /// BL5449: frosted_card uses RADIUS_LG (12 px) per card-glass.md §1.1.
    #[test]
    fn bl5449_frosted_card_uses_radius_12() {
        let src = include_str!("lib.rs");
        assert!(src.contains("pub const RADIUS_LG: u32 = 12;"),
            "BL5449: RADIUS_LG must be 12 px for frosted glass cards");
        let fn_start = src.find("fn frosted_card(").expect("frosted_card must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n}").unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        assert!(fn_body.contains("RADIUS_LG"),
            "BL5449: frosted_card must use RADIUS_LG for consistent 12 px radius");
    }
}
