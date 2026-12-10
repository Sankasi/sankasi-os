//! BL2631: Quick Look. The engine behind the preview overlay Space opens for the selected file: what kind of file it is, how the overlay and
//! the picture are sized (80 % of the viewport; images up to 1920 x 1080, scaled to fit, never enlarged), the syntax highlighting of text
//! with line numbers, and the preview generated off the UI thread while a spinner stands in. Images and PDFs are decoded in the confined
//! worker (`thumb_worker`), the PDF's first page at 150 DPI.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Instant;

/// BL2667: Display rotation for images. Non-destructive — only affects how the
/// image is drawn, never the file on disk. Resets to `Identity` when the next
/// image loads. Manual rotations stack (four CW clicks = identity).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    /// No rotation applied.
    Identity,
    /// 90° clockwise.
    Cw90,
    /// 180°.
    Cw180,
    /// 270° clockwise (= 90° counter-clockwise).
    Cw270,
}

impl Rotation {
    /// Stack one clockwise 90° rotation on top of the current one.
    pub fn rotate_cw(self) -> Self {
        match self {
            Rotation::Identity => Rotation::Cw90,
            Rotation::Cw90 => Rotation::Cw180,
            Rotation::Cw180 => Rotation::Cw270,
            Rotation::Cw270 => Rotation::Identity,
        }
    }

    /// Stack one counter-clockwise 90° rotation on top of the current one.
    pub fn rotate_ccw(self) -> Self {
        match self {
            Rotation::Identity => Rotation::Cw270,
            Rotation::Cw90 => Rotation::Identity,
            Rotation::Cw180 => Rotation::Cw90,
            Rotation::Cw270 => Rotation::Cw180,
        }
    }

    /// The number of clockwise 90° turns this rotation represents (0..4).
    pub fn quarter_turns(self) -> u32 {
        match self {
            Rotation::Identity => 0,
            Rotation::Cw90 => 1,
            Rotation::Cw180 => 2,
            Rotation::Cw270 => 3,
        }
    }

    /// Whether width and height are swapped relative to the source image.
    pub fn swaps_dimensions(self) -> bool {
        matches!(self, Rotation::Cw90 | Rotation::Cw270)
    }
}

impl Default for Rotation {
    fn default() -> Self {
        Rotation::Identity
    }
}

/// BL2667: Read the EXIF Orientation tag from an image file and return the
/// corresponding display rotation. Returns `Identity` if the tag is absent,
/// unreadable, or the file is not JPEG/TIFF (the only formats that carry EXIF).
pub fn exif_orientation(path: &Path) -> Rotation {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "tif" | "tiff") {
        return Rotation::Identity;
    }
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Rotation::Identity,
    };
    let mut bufreader = std::io::BufReader::new(file);
    let exif = match exif::Reader::new().read_from_container(&mut bufreader) {
        Ok(e) => e,
        Err(_) => return Rotation::Identity,
    };
    let orientation = match exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
        Some(field) => field.value.get_uint(0).unwrap_or(1),
        None => return Rotation::Identity,
    };
    // EXIF Orientation values: 1=normal, 2=mirror-h, 3=180, 4=mirror-v,
    // 5=mirror-h+270cw, 6=90cw, 7=mirror-h+90cw, 8=270cw.
    // We ignore mirror transforms (they require pixel-level flipping which
    // the compositor doesn't support yet) and map pure rotations only.
    match orientation {
        3 => Rotation::Cw180,
        6 => Rotation::Cw90,
        8 => Rotation::Cw270,
        _ => Rotation::Identity,
    }
}

/// What a file is, for the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Pdf,
    Text(Lang),
    /// video or audio: the thumbnail with a play button over it
    Media(MediaKind),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Python,
    Rust,
    JavaScript,
    Json,
    Shell,
    Toml,
    C,
    Plain,
}

pub fn lang_of(ext: &str) -> Option<Lang> {
    Some(match ext.to_lowercase().as_str() {
        "py" | "pyw" => Lang::Python,
        "rs" => Lang::Rust,
        "js" | "mjs" | "ts" | "jsx" | "tsx" => Lang::JavaScript,
        "json" => Lang::Json,
        "sh" | "bash" | "zsh" => Lang::Shell,
        "toml" => Lang::Toml,
        "c" | "h" | "cc" | "cpp" | "hpp" => Lang::C,
        "txt" | "md" | "log" | "csv" | "ini" | "conf" | "cfg" | "yml" | "yaml" | "xml" | "html" | "css" | "desktop" => Lang::Plain,
        _ => return None,
    })
}

pub fn classify(path: &Path) -> Kind {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" => Kind::Image,
        "pdf" => Kind::Pdf,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => Kind::Media(MediaKind::Video),
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" => Kind::Media(MediaKind::Audio),
        _ => lang_of(&ext).map(Kind::Text).unwrap_or(Kind::Other),
    }
}

// --- sizes -------------------------------------------------------------------------------------------------------------------------

/// Quick Look's most: an image shows at its own size up to this, larger ones are scaled to fit it.
pub const IMAGE_MAX: (u32, u32) = (1920, 1080);
/// BL3218: maximum raster dimensions for PDF preview rendering (4096×4096 px).
/// Larger pages are downscaled preserving aspect ratio.
pub const PDF_MAX_RENDER: (u32, u32) = (4096, 4096);
/// The PDF's first page base resolution; display-scale DPI is computed from
/// the overlay content area via [`pdf_display_dpi`].
pub const PDF_DPI: u32 = 150;

/// BL3218: compute the DPI at which to rasterise a PDF page so that its
/// longest dimension fills `content_w` × `content_h` logical pixels at the
/// given display `scale`, capped at [`PDF_MAX_RENDER`]. Returns at least
/// [`PDF_DPI`] so small pages are never upscaled below the baseline.
pub fn pdf_display_dpi(page_w_pt: f64, page_h_pt: f64, content_w: u32, content_h: u32, scale: f32) -> u32 {
    if page_w_pt <= 0.0 || page_h_pt <= 0.0 || content_w == 0 || content_h == 0 {
        return PDF_DPI;
    }
    // points → pixels at 72 dpi baseline; we want `target_px` pixels for the
    // longest side after applying the display scale.
    let target_w = (content_w as f64 * scale as f64).min(PDF_MAX_RENDER.0 as f64);
    let target_h = (content_h as f64 * scale as f64).min(PDF_MAX_RENDER.1 as f64);
    let dpi_w = target_w * 72.0 / page_w_pt;
    let dpi_h = target_h * 72.0 / page_h_pt;
    let dpi = dpi_w.min(dpi_h).round() as u32;
    dpi.max(PDF_DPI)
}
/// The overlay is this share of the viewport in each direction.
pub const OVERLAY_SHARE: f32 = 0.8;
/// The overlay's corner radius (`lg`) and the text size of the code view.
pub const OVERLAY_RADIUS: u32 = 12;
pub const CODE_PX: f32 = 13.0;

/// The overlay's rectangle in a `vw` x `vh` viewport: 80 % of it each way, centred.
pub fn overlay_rect(vw: u32, vh: u32) -> (i32, i32, u32, u32) {
    let (w, h) = ((vw as f32 * OVERLAY_SHARE).round() as u32, (vh as f32 * OVERLAY_SHARE).round() as u32);
    (((vw - w) / 2) as i32, ((vh - h) / 2) as i32, w, h)
}

/// `(w, h)` fitted inside `max_w` x `max_h`, aspect kept, never enlarged.
pub fn fit_within(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (0, 0);
    }
    let s = (max_w as f64 / w as f64).min(max_h as f64 / h as f64).min(1.0);
    (((w as f64 * s).round() as u32).max(1), ((h as f64 * s).round() as u32).max(1))
}

/// How big the picture of an `iw` x `ih` image is drawn in an overlay `ow` x `oh`: up to 1920 x 1080 at its own size, scaled down to fit
/// the overlay's room.
pub fn image_size_in(iw: u32, ih: u32, ow: u32, oh: u32) -> (u32, u32) {
    let (cw, ch) = fit_within(iw, ih, IMAGE_MAX.0, IMAGE_MAX.1);
    fit_within(cw, ch, ow, oh)
}

// --- syntax highlighting --------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    Plain,
    Keyword,
    String,
    Comment,
    Number,
    Function,
    Type,
    /// a JSON object key
    Key,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub token: Token,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub number: usize,
    pub spans: Vec<Span>,
}

/// The keywords of a language: its token set.
pub fn keywords(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::Python => &["and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "False", "try", "while", "with", "yield"],
        Lang::Rust => &["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while"],
        Lang::JavaScript => &["async", "await", "break", "case", "catch", "class", "const", "continue", "default", "else", "export", "extends", "false", "finally", "for", "function", "if", "import", "in", "instanceof", "let", "new", "null", "return", "super", "switch", "this", "throw", "true", "try", "typeof", "undefined", "var", "while", "yield"],
        Lang::Json => &["true", "false", "null"],
        Lang::Shell => &["case", "do", "done", "elif", "else", "esac", "fi", "for", "function", "if", "in", "local", "return", "then", "until", "while", "export"],
        Lang::Toml => &["true", "false"],
        Lang::C => &["break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for", "goto", "if", "return", "sizeof", "static", "struct", "switch", "typedef", "union", "volatile", "while", "void", "int", "char", "long", "short", "unsigned", "float", "double"],
        Lang::Plain => &[],
    }
}

fn line_comment(lang: Lang) -> Option<&'static str> {
    match lang {
        Lang::Python | Lang::Shell | Lang::Toml => Some("#"),
        Lang::Rust | Lang::JavaScript | Lang::C => Some("//"),
        Lang::Json | Lang::Plain => None,
    }
}

fn has_block_comments(lang: Lang) -> bool {
    matches!(lang, Lang::Rust | Lang::JavaScript | Lang::C)
}

/// Carried from one line to the next: inside a block comment or a Python triple-quoted string.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    block_comment: bool,
    triple: Option<char>,
}

fn push(spans: &mut Vec<Span>, token: Token, text: &str) {
    if text.is_empty() {
        return;
    }
    match spans.last_mut() {
        Some(s) if s.token == token => s.text.push_str(text),
        _ => spans.push(Span { token, text: text.to_string() }),
    }
}

/// The spans of one line.
pub fn highlight_line(lang: Lang, line: &str, carry: &mut Carry) -> Vec<Span> {
    let mut spans = Vec::new();
    if lang == Lang::Plain {
        push(&mut spans, Token::Plain, line);
        return spans;
    }
    let chars: Vec<char> = line.chars().collect();
    let kw = keywords(lang);
    let mut i = 0;
    let s = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
    while i < chars.len() {
        if let Some(q) = carry.triple {
            let start = i;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == q && i + 2 < chars.len() + 0 && chars.get(i + 1) == Some(&q) && chars.get(i + 2) == Some(&q) {
                    i += 3;
                    closed = true;
                    break;
                }
                i += 1;
            }
            push(&mut spans, Token::String, &s(start, i));
            if closed {
                carry.triple = None;
            }
            continue;
        }
        if carry.block_comment {
            let start = i;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            push(&mut spans, Token::Comment, &s(start, i));
            if closed {
                carry.block_comment = false;
            }
            continue;
        }
        let c = chars[i];
        let rest: String = chars[i..].iter().take(2).collect();
        if let Some(lc) = line_comment(lang) {
            if line[line.char_indices().nth(i).map_or(line.len(), |(b, _)| b)..].starts_with(lc) {
                push(&mut spans, Token::Comment, &s(i, chars.len()));
                break;
            }
        }
        if has_block_comments(lang) && rest == "/*" {
            carry.block_comment = true;
            push(&mut spans, Token::Comment, "/*");
            i += 2;
            continue;
        }
        if c == '"' || c == '\'' || (c == '`' && lang == Lang::JavaScript) {
            if lang == Lang::Python && chars.get(i + 1) == Some(&c) && chars.get(i + 2) == Some(&c) {
                carry.triple = Some(c);
                push(&mut spans, Token::String, &s(i, i + 3));
                i += 3;
                continue;
            }
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != c {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            // a JSON string followed by a colon is a key
            let is_key = lang == Lang::Json && chars[i..].iter().find(|ch| !ch.is_whitespace()) == Some(&':');
            push(&mut spans, if is_key { Token::Key } else { Token::String }, &s(start, i));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_') {
                i += 1;
            }
            push(&mut spans, Token::Number, &s(start, i));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word = s(start, i);
            let next = chars[i..].iter().find(|ch| !ch.is_whitespace());
            let token = if kw.contains(&word.as_str()) {
                Token::Keyword
            } else if next == Some(&'(') {
                Token::Function
            } else if word.chars().next().is_some_and(|f| f.is_uppercase()) && lang != Lang::Shell {
                Token::Type
            } else {
                Token::Plain
            };
            push(&mut spans, token, &word);
            continue;
        }
        push(&mut spans, Token::Plain, &c.to_string());
        i += 1;
    }
    spans
}

/// The numbered, highlighted lines of `text` (at most `max_lines`).
pub fn highlight(lang: Lang, text: &str, max_lines: usize) -> Vec<Line> {
    let mut carry = Carry::default();
    text.lines().take(max_lines).enumerate().map(|(i, l)| Line { number: i + 1, spans: highlight_line(lang, l, &mut carry) }).collect()
}

/// The width in digits of the line-number column for `lines` lines.
pub fn gutter_digits(lines: usize) -> usize {
    lines.max(1).to_string().len().max(2)
}

// --- generation -----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// the picture (a PNG made by the worker) and its size
    Image { path: PathBuf, w: u32, h: u32 },
    Text { lang: Lang, lines: Vec<Line>, truncated: bool },
    /// a thumbnail (when there is one) with the play button drawn over it
    Media { kind: MediaKind, thumb: Option<PathBuf> },
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// being made: the spinner shows
    Pending,
    Ready(Content),
    Failed(String),
}

/// The text read for a preview, and the lines shown.
pub const TEXT_BYTES: usize = 256 * 1024;
pub const TEXT_LINES: usize = 5000;

/// A preview being generated off the UI thread.
pub struct Preview {
    pub path: PathBuf,
    pub kind: Kind,
    pub started: Instant,
    rx: Receiver<Result<Content, String>>,
    status: Status,
}

impl Preview {
    /// Start making the preview of `path`; pictures go into `cache_dir`.
    pub fn start(path: &Path, cache_dir: &Path) -> Preview {
        let kind = classify(path);
        let (tx, rx) = channel();
        let (p, dir) = (path.to_path_buf(), cache_dir.to_path_buf());
        std::thread::spawn(move || {
            let _ = tx.send(generate(&p, kind, &dir));
        });
        Preview { path: path.to_path_buf(), kind, started: Instant::now(), rx, status: Status::Pending }
    }

    /// The status now (a finished preview is picked up here).
    pub fn poll(&mut self) -> &Status {
        if self.status == Status::Pending {
            match self.rx.try_recv() {
                Ok(Ok(c)) => self.status = Status::Ready(c),
                Ok(Err(e)) => self.status = Status::Failed(e),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.status = Status::Failed("the preview stopped".into()),
            }
        }
        &self.status
    }

    /// A preview in a given state, for tests of the overlay's drawing.
    #[cfg(test)]
    pub(crate) fn fixture(path: &Path, status: Status, age: std::time::Duration) -> Preview {
        let (_tx, rx) = channel();
        Preview { path: path.to_path_buf(), kind: classify(path), started: Instant::now() - age, rx, status }
    }

    /// The status as last polled (drawing reads this; the window loop polls).
    pub fn is_pending_now(&self) -> bool {
        self.status == Status::Pending
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn is_pending(&mut self) -> bool {
        *self.poll() == Status::Pending
    }
}

/// Make the preview (blocking: the thread of a `Preview` calls this).
pub fn generate(path: &Path, kind: Kind, cache_dir: &Path) -> Result<Content, String> {
    let limits = crate::thumb_worker::WorkerLimits::standard();
    let name = format!("quicklook-{}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let picture = |r: crate::thumb_worker::Report| match r.verdict {
        crate::thumb_worker::Verdict::Thumbnail(p) => {
            let (w, h) = image::ImageReader::open(&p).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string()).and_then(|r| r.into_dimensions().map_err(|e| e.to_string()))?;
            Ok(Content::Image { path: p, w, h })
        }
        other => Err(format!("no preview: {other:?}; {}", r.log.join("; "))),
    };
    match kind {
        Kind::Image => picture(crate::thumb_worker::image_fit(path, cache_dir, &name, IMAGE_MAX.0, IMAGE_MAX.1, &limits)),
        // BL3218: render PDF at display scale (2× HiDPI default) capped at PDF_MAX_RENDER.
        // The overlay content area is IMAGE_MAX at most; at 2× scale that is 3840×2160 px,
        // well within the 4096×4096 cap. A standard US Letter page (612×792 pt) at 288 DPI
        // yields 2448×3168 px — sharp on HiDPI without exceeding the render budget.
        Kind::Pdf => {
            let display_dpi = pdf_display_dpi(612.0, 792.0, IMAGE_MAX.0, IMAGE_MAX.1, 2.0);
            picture(crate::thumb_worker::run(path, cache_dir, &name, &crate::thumb_worker::Extractor::PdfPage { dpi: display_dpi }, &limits))
        }
        Kind::Text(lang) => {
            use std::io::Read;
            let mut buf = Vec::new();
            std::fs::File::open(path).and_then(|f| f.take(TEXT_BYTES as u64 + 1).read_to_end(&mut buf)).map_err(|e| e.to_string())?;
            let truncated = buf.len() > TEXT_BYTES;
            buf.truncate(TEXT_BYTES);
            if buf.contains(&0) {
                return Ok(Content::Unsupported("this file is binary".into()));
            }
            let text = String::from_utf8_lossy(&buf).into_owned();
            let lines = highlight(lang, &text, TEXT_LINES);
            Ok(Content::Text { lang, truncated: truncated || text.lines().count() > TEXT_LINES, lines })
        }
        Kind::Media(kind) => Ok(Content::Media { kind, thumb: None }),
        Kind::Other => Ok(Content::Unsupported("no preview for this kind of file".into())),
    }
}

#[cfg(test)]
#[path = "quicklook_tests.rs"]
mod quicklook_tests;
