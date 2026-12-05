//! FX15: visible filter chips. While the search field is open (or a chip is on) a strip of chips sits under the toolbar:
//! one kind (All, Folders, Documents, Images, Audio, Video, Archives, Code) plus the toggles "Last 7 days" and
//! "Over 1 MB". They narrow what the folder (and the search text) lists; the filter is the model's `ChipFilter`.

use crate::controls::{add, Act};
use crate::model::Entry;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, SystemTime};

pub const HEIGHT: i32 = 38;
const PILL_H: u32 = 26;
const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
const LARGE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Any,
    Folders,
    Documents,
    Images,
    Audio,
    Video,
    Archives,
    Code,
}

pub const KINDS: [(Kind, &str); 8] = [
    (Kind::Any, "All"),
    (Kind::Folders, "Folders"),
    (Kind::Documents, "Documents"),
    (Kind::Images, "Images"),
    (Kind::Audio, "Audio"),
    (Kind::Video, "Video"),
    (Kind::Archives, "Archives"),
    (Kind::Code, "Code"),
];

/// A chip as a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    Kind(Kind),
    Recent,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChipFilter {
    pub kind: Kind,
    /// Modified within the last 7 days.
    pub recent: bool,
    /// At least 1 MB.
    pub large: bool,
}

impl Default for ChipFilter {
    fn default() -> Self {
        Self { kind: Kind::Any, recent: false, large: false }
    }
}

fn ext(e: &Entry) -> String {
    e.path.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase()
}

impl ChipFilter {
    pub fn active(&self) -> bool {
        *self != Self::default()
    }

    pub fn toggle(&mut self, chip: Chip) {
        match chip {
            Chip::Kind(k) => self.kind = k,
            Chip::Recent => self.recent = !self.recent,
            Chip::Large => self.large = !self.large,
        }
    }

    /// Whether `e` stays listed. Folders stay (so navigation works) unless the Folders kind is chosen, which lists only
    /// folders; the other kinds and the toggles narrow files.
    pub fn matches(&self, e: &Entry) -> bool {
        if self.kind == Kind::Folders {
            return e.is_dir;
        }
        if e.is_dir {
            return true;
        }
        let kind_ok = match self.kind {
            Kind::Any | Kind::Folders => true,
            Kind::Images => e.mime.starts_with("image/"),
            Kind::Audio => e.mime.starts_with("audio/"),
            Kind::Video => e.mime.starts_with("video/"),
            Kind::Archives => {
                matches!(e.mime.as_str(), "application/zip" | "application/gzip" | "application/x-tar" | "application/x-compressed-tar" | "application/x-7z-compressed" | "application/vnd.rar")
                    || matches!(ext(e).as_str(), "zip" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "7z" | "rar" | "deb" | "cpkg")
            }
            Kind::Code => {
                matches!(ext(e).as_str(), "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "go" | "java" | "sh" | "toml" | "json" | "yaml" | "yml" | "html" | "css" | "qml")
            }
            Kind::Documents => {
                e.mime == "application/pdf"
                    || e.mime.starts_with("application/vnd.")
                    || e.mime == "application/msword"
                    || matches!(ext(e).as_str(), "txt" | "md" | "pdf" | "doc" | "docx" | "odt" | "rtf" | "xls" | "xlsx" | "ods" | "ppt" | "pptx" | "odp" | "csv")
            }
        };
        let recent_ok = !self.recent || SystemTime::now().duration_since(e.modified).map(|d| d <= WEEK).unwrap_or(true);
        let large_ok = !self.large || e.size >= LARGE;
        kind_ok && recent_ok && large_ok
    }
}

pub fn height(show: bool) -> i32 {
    if show { HEIGHT } else { 0 }
}

fn pills(filter: &ChipFilter) -> Vec<(Chip, &'static str, bool)> {
    let mut v: Vec<(Chip, &'static str, bool)> = KINDS.iter().map(|(k, l)| (Chip::Kind(*k), *l, filter.kind == *k)).collect();
    v.push((Chip::Recent, "Last 7 days", filter.recent));
    v.push((Chip::Large, "Over 1 MB", filter.large));
    v
}

/// Draw the strip at (x, y, w) and register one control per chip.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, filter: &ChipFilter) {
    let surface = theme.token("surface").unwrap_or(theme.bg);
    let selected = theme.token("selected").unwrap_or([39, 58, 86]);
    let input = crate::layout::input_fill(theme, surface);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    // BL3793: the band's own surface; the one divider is drawn under the whole band by the frame
    buf.fill_rect(x, y, w, HEIGHT as u32, crate::layout::band_bg(theme));
    let py = y + (HEIGHT - PILL_H as i32) / 2;
    let mut px = x + 16;
    for (chip, label, on) in pills(filter) {
        let tw = font.measure(label).ceil() as u32;
        let pw = tw + 24;
        if px + pw as i32 > x + w as i32 - 8 {
            break;
        }
        buf.fill_rounded_rect(px, py, pw, PILL_H, 13, if on { selected } else { input });
        let base = sankasi_toolkit::text::baseline_for_row(font, py, PILL_H);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 12, base, label, if on { theme.fg } else { muted });
        add(px, py, pw, PILL_H, Act::Chip(chip));
        px += pw as i32 + 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, mime: &str, size: u64, age_days: u64, is_dir: bool) -> Entry {
        Entry {
            name: name.into(),
            path: name.into(),
            is_dir,
            size,
            modified: SystemTime::now() - Duration::from_secs(age_days * 86400),
            mime: mime.into(),
        }
    }

    #[test]
    fn kinds_pick_the_right_files_and_keep_folders_except_for_folders() {
        let (img, doc, code, zip, dir) = (e("a.png", "image/png", 5, 0, false), e("b.pdf", "application/pdf", 5, 0, false), e("c.rs", "text/x-rust", 5, 0, false), e("d.zip", "application/zip", 5, 0, false), e("sub", "inode/directory", 0, 0, true));
        let mut f = ChipFilter::default();
        assert!(!f.active() && f.matches(&img) && f.matches(&dir));
        f.toggle(Chip::Kind(Kind::Images));
        assert!(f.active() && f.matches(&img) && !f.matches(&doc) && f.matches(&dir), "images: folders stay for navigation");
        f.toggle(Chip::Kind(Kind::Documents));
        assert!(f.matches(&doc) && !f.matches(&img));
        f.toggle(Chip::Kind(Kind::Code));
        assert!(f.matches(&code) && !f.matches(&doc));
        f.toggle(Chip::Kind(Kind::Archives));
        assert!(f.matches(&zip) && !f.matches(&code));
        f.toggle(Chip::Kind(Kind::Folders));
        assert!(f.matches(&dir) && !f.matches(&img), "Folders lists only folders");
        f.toggle(Chip::Kind(Kind::Any));
        assert!(!f.active());
    }

    #[test]
    fn recent_and_large_narrow_files_and_combine() {
        let new_small = e("n.txt", "text/plain", 10, 1, false);
        let old_big = e("o.bin", "application/octet-stream", 5 << 20, 30, false);
        let new_big = e("nb.bin", "application/octet-stream", 5 << 20, 2, false);
        let mut f = ChipFilter::default();
        f.toggle(Chip::Recent);
        assert!(f.matches(&new_small) && f.matches(&new_big) && !f.matches(&old_big));
        f.toggle(Chip::Large);
        assert!(!f.matches(&new_small) && f.matches(&new_big) && !f.matches(&old_big), "both together");
        f.toggle(Chip::Recent);
        assert!(f.matches(&old_big), "only Over 1 MB now");
    }
}
