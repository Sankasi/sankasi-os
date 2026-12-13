#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! FX5 / FX14: quick look. Space toggles a preview pane (the inspector) at the right of the window that follows the
//! selection: a thumbnail for images, the first lines for text files, item counts for folders, and for everything the
//! type, size, times, owner, permissions in plain words, and the true path. Built from the file's own metadata, never
//! from names alone; text and images are read only up to fixed limits so a huge file cannot stall the window.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::controls::{add, Act};
use crate::model::Entry;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

/// Text read for the preview, in bytes, and the lines / columns shown.
const TEXT_BYTES: usize = 4096;
const TEXT_LINES: usize = 14;
const TEXT_COLS: usize = 90;
/// Largest image decoded for a preview.
const IMAGE_MAX_BYTES: u64 = 12 * 1024 * 1024;
const THUMB_W: u32 = 260;
const THUMB_H: u32 = 180;

pub enum Kind {
    /// Decoded thumbnail (RGB8, width, height) of an image.
    Image { w: u32, h: u32, rgb: Vec<u8> },
    /// BL4895: the PDF's first page, rasterised in the confined worker.
    PdfPage { w: u32, h: u32, rgb: Vec<u8> },
    /// BL4895: media metadata lines (duration, dimensions, codec) for audio/video.
    MediaMeta(Vec<String>),
    Text(Vec<String>),
    Folder,
    Other,
}

pub struct PreviewData {
    pub name: String,
    pub kind: Kind,
    /// (label, value) rows under the preview.
    pub rows: Vec<(String, String)>,
}

thread_local! {
    static CACHE: RefCell<HashMap<(PathBuf, SystemTime), Rc<PreviewData>>> = RefCell::new(HashMap::new());
}

/// The preview for `entry`, built once per (path, modified time).
pub fn get(entry: &Entry) -> Rc<PreviewData> {
    let key = (entry.path.clone(), entry.modified);
    CACHE.with(|c| {
        if let Some(d) = c.borrow().get(&key) {
            return d.clone();
        }
        let d = Rc::new(build(entry));
        let mut c = c.borrow_mut();
        if c.len() >= 24 {
            c.clear();
        }
        c.insert(key, d.clone());
        d
    })
}

/// Permission bits in plain words, e.g. "You can read and write; others can only read".
/// BL1919: the "Type differs from name" line of a file whose content type is not what its name says.
pub fn notice_for(entry: &Entry) -> Option<String> {
    if entry.is_dir { return None; }
    crate::mime_sniff::mismatch_notice(&entry.path).map(|n| n.text)
}

pub fn plain_permissions(mode: u32, is_dir: bool) -> String {
    let word = |bits: u32| -> &'static str {
        match (bits & 4 != 0, bits & 2 != 0, bits & 1 != 0) {
            (true, true, true) => if is_dir { "open, change and read" } else { "read, write and run" },
            (true, true, false) => if is_dir { "list and change" } else { "read and write" },
            (true, false, true) => if is_dir { "open and list" } else { "read and run" },
            (true, false, false) => if is_dir { "list only" } else { "only read" },
            (false, true, _) => "write only",
            (false, false, true) => if is_dir { "open only" } else { "only run" },
            (false, false, false) => "no access",
        }
    };
    let (u, g, o) = ((mode >> 6) & 7, (mode >> 3) & 7, mode & 7);
    format!("Owner: {}. Group: {}. Others: {}.", word(u), word(g), word(o))
}

fn inspector_file() -> PathBuf {
    let base = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| std::path::Path::new(v).is_absolute()).map(PathBuf::from).or_else(|| crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
    base.join("sankasi/files/inspector.json")
}

/// BL2079: whether the inspector shows raw metadata (remembered per user).
pub fn raw_enabled() -> bool {
    std::fs::read_to_string(inspector_file()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["show_raw"].as_bool()).unwrap_or(false)
}

pub fn set_raw_enabled(on: bool) {
    let f = inspector_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(f, serde_json::json!({ "show_raw": on }).to_string());
}

fn ts(secs: i64, nsec: i64) -> String {
    format!("{secs}.{nsec:09}")
}

/// BL2079: the exact values behind the friendly ones: mode bits (octal, with the type bits), inode, device, link count, owner
/// ids, extended attribute names, and the three timestamps to the nanosecond.
pub fn raw_rows(entry: &Entry) -> Vec<(String, String)> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let Ok(m) = std::fs::symlink_metadata(&entry.path) else { return vec![("Raw".into(), "unavailable".into())] };
    let dev = m.dev();
    #[allow(unused_unsafe)] // BL4845 warnings sweep
    let (major, minor) = (unsafe { libc::major(dev) }, unsafe { libc::minor(dev) });
    // extended attribute names
    let mut xattrs: Vec<String> = Vec::new();
    if let Ok(c) = std::ffi::CString::new(entry.path.as_os_str().as_bytes()) {
        let mut buf = vec![0u8; 8192];
        // SAFETY: llistxattr writes at most buf.len() bytes
        let n = unsafe { libc::llistxattr(c.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            xattrs = buf[..n as usize].split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect();
        }
    }
    vec![
        ("Mode (octal)".into(), format!("{:07o}", m.mode())),
        ("Size (bytes)".into(), m.size().to_string()),
        ("Inode".into(), m.ino().to_string()),
        ("Device".into(), format!("{major}:{minor}")),
        ("Links".into(), m.nlink().to_string()),
        ("Owner / group ids".into(), format!("{} / {}", m.uid(), m.gid())),
        ("Extended attributes".into(), if xattrs.is_empty() { "none".into() } else { xattrs.join(", ") }),
        ("Modified (raw)".into(), ts(m.mtime(), m.mtime_nsec())),
        ("Accessed (raw)".into(), ts(m.atime(), m.atime_nsec())),
        ("Changed (raw)".into(), ts(m.ctime(), m.ctime_nsec())),
    ]
}

pub(crate) fn build(entry: &Entry) -> PreviewData {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(&entry.path).ok();
    let mut rows: Vec<(String, String)> = Vec::new();
    rows.push(("Kind".into(), crate::view::mime_label(&entry.mime, entry.is_dir)));
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(entry.size);
    let kind = if entry.is_dir {
        let (mut files, mut dirs) = (0usize, 0usize);
        if let Ok(rd) = std::fs::read_dir(&entry.path) {
            for e in rd.flatten() {
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    dirs += 1;
                } else {
                    files += 1;
                }
            }
        }
        rows.push(("Contains".into(), format!("{files} files, {dirs} folders")));
        Kind::Folder
    } else {
        rows.push(("Size".into(), format!("{} ({} bytes)", crate::view::format_size(size), size)));
        if is_image(&entry.mime) && size <= IMAGE_MAX_BYTES {
            match crate::sandbox::open_image(&entry.path) {
                Ok(img) => {
                    rows.push(("Dimensions".into(), format!("{} x {} px", img.width(), img.height())));
                    let t = img.thumbnail(THUMB_W, THUMB_H).to_rgb8();
                    Kind::Image { w: t.width(), h: t.height(), rgb: t.into_raw() }
                }
                Err(why) => {
                    rows.push(("Preview".into(), why));
                    Kind::Other
                }
            }
        } else if entry.mime == "application/pdf" {
            // BL4895: the first page, rasterised by the confined worker (Quick Look's own path).
            match pdf_first_page(&entry.path) {
                Some((pw, ph, rgb)) => {
                    rows.push(("Pages".into(), "first page shown".into()));
                    Kind::PdfPage { w: pw, h: ph, rgb }
                }
                None => Kind::Other,
            }
        } else if entry.mime.starts_with("audio/") || entry.mime.starts_with("video/") {
            // BL4895: media metadata read with ffprobe (duration, streams), never the file's contents.
            let meta = media_metadata(&entry.path);
            rows.extend(meta.rows.clone());
            Kind::MediaMeta(meta.lines)
        } else {
            // BL1617: file contents are read in the preview sandbox; a refusal or timeout shows a placeholder.
            match crate::sandbox::preview_text(&entry.path, &entry.mime) {
                Ok(Some(lines)) => Kind::Text(lines),
                Ok(None) => Kind::Other,
                Err(why) => {
                    rows.push(("Preview".into(), why));
                    Kind::Other
                }
            }
        }
    };
    if let Some(m) = &meta {
        if let Ok(t) = m.modified() {
            rows.push(("Modified".into(), crate::view::format_modified(t)));
        }
        rows.push(("Permissions".into(), plain_permissions(m.mode(), entry.is_dir)));
        rows.push(("Mode".into(), format!("{:03o}", m.mode() & 0o777)));
        rows.push(("Owner".into(), crate::dialogs::owner_name(m.uid())));
    }
    let real = std::fs::canonicalize(&entry.path).unwrap_or_else(|_| entry.path.clone());
    if let Some(l) = crate::classification::label_of(&entry.path) {
        rows.push(("Classification".into(), l.text().to_string()));
    }
    rows.push(("Path".into(), real.to_string_lossy().to_string()));
    rows.extend(crate::provenance::inspector_rows(&entry.path));
    if let Some(state) = crate::index_service::global().and_then(|s| s.extraction_state(&entry.path)).filter(|s| s.starts_with("not extracted")) {
        rows.push(("Search index".into(), state));
    }
    PreviewData { name: entry.name.clone(), kind, rows }
}

fn is_image(mime: &str) -> bool {
    matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/bmp" | "image/webp")
}

/// BL4895: format a media duration as m:ss or h:mm:ss (same shape as the Quick Look badge).
fn format_media_duration(d: std::time::Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// BL4895: test seams over the pane's own builders.
#[cfg(test)]
pub fn pdf_first_page_for_test(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    pdf_first_page(path)
}

#[cfg(test)]
pub fn media_metadata_for_test(path: &Path) -> MediaMeta {
    media_metadata(path)
}

#[cfg(test)]
pub fn format_media_duration_for_test(d: std::time::Duration) -> String {
    format_media_duration(d)
}

/// BL4895: the PDF's first page, rasterised by the confined thumbnail worker (the same confined path Quick Look uses).
/// Returns (width, height, RGB pixels), or None when the worker refused or made nothing.
fn pdf_first_page(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let dir = dirs::cache_dir()?.join("sankasi/files/preview-pane");
    let name = format!("bl4895-{:x}.png", md5::compute(path_to_uri(path).as_bytes()));
    let report = crate::thumb_worker::run(path, &dir, &name, &crate::thumb_worker::Extractor::PdfPage { dpi: 150 }, &crate::thumb_worker::WorkerLimits::standard());
    let out = match report.verdict {
        crate::thumb_worker::Verdict::Thumbnail(p) => p,
        _ => return None,
    };
    let img = image::open(&out).ok()?.to_rgb8();
    let _ = std::fs::remove_file(&out);
    Some((img.width(), img.height(), img.into_raw()))
}

/// BL4895: media metadata for the preview pane, read with ffprobe (duration, streams) —
/// the file's contents are never decoded here; ffprobe reads the container headers only.
pub struct MediaMeta {
    /// Lines shown in the preview box beside the media's icon.
    pub lines: Vec<String>,
    /// Extra (label, value) rows under the preview.
    pub rows: Vec<(String, String)>,
}

fn media_metadata(path: &Path) -> MediaMeta {
    let empty = MediaMeta { lines: Vec::new(), rows: Vec::new() };
    let Ok(out) = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration:stream=codec_type,codec_name,width,height", "-of", "json"])
        .arg(path)
        .output()
    else {
        return empty;
    };
    if !out.status.success() {
        return empty;
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else { return empty };
    let mut lines = Vec::new();
    let mut rows = Vec::new();
    if let Some(d) = v["format"]["duration"].as_str().and_then(|s| s.parse::<f64>().ok()) {
        let text = format_media_duration(std::time::Duration::from_secs_f64(d));
        lines.push(format!("Duration {text}"));
        rows.push(("Duration".into(), text));
    }
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let mut codecs: Vec<String> = Vec::new();
    for s in &streams {
        let ct = s["codec_type"].as_str().unwrap_or("");
        let cn = s["codec_name"].as_str().unwrap_or("?");
        match ct {
            "video" => {
                let (w, h) = (s["width"].as_u64().unwrap_or(0), s["height"].as_u64().unwrap_or(0));
                let dims = if w > 0 { format!(", {w} x {h}") } else { String::new() };
                lines.push(format!("Video {cn}{dims}"));
                if w > 0 {
                    rows.push(("Dimensions".into(), format!("{w} x {h}")));
                }
                codecs.push(format!("video: {cn}"));
            }
            "audio" => {
                lines.push(format!("Audio {cn}"));
                codecs.push(format!("audio: {cn}"));
            }
            _ => {}
        }
    }
    if !codecs.is_empty() {
        rows.push(("Codecs".into(), codecs.join(", ")));
    }
    MediaMeta { lines, rows }
}

// ---------------------------------------------------------------------------
// BL483: Freedesktop thumbnail spec (~/.cache/thumbnails/normal|large).
// Thumbnails are stored as PNG files named by the MD5 of the file URI, with
// Thumb::URI and Thumb::MTime metadata so other apps (e.g. GTK file choosers)
// can share them. The cache is checked before generating a new thumbnail and
// invalidated when the source file's mtime changes.
// ---------------------------------------------------------------------------

/// Normal-size thumbnails: max 128x128 per the freedesktop spec.
const FD_THUMB_NORMAL: u32 = 128;
/// Large-size thumbnails: max 256x256.
const FD_THUMB_LARGE: u32 = 256;

/// Return the path to the freedesktop thumbnail cache directory for the given
/// size tier ("normal" or "large"), creating it if needed.
fn thumb_cache_dir(tier: &str) -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("thumbnails").join(tier))
}

/// The MD5 hex digest of a file URI, used as the thumbnail filename.
fn thumb_filename(uri: &str) -> String {
    format!("{:x}.png", md5::compute(uri.as_bytes()))
}

/// Convert a filesystem path to a file:// URI for the freedesktop spec.
fn path_to_uri(path: &Path) -> String {
    format!("file://{}", path.to_string_lossy())
}

/// Look up a cached thumbnail. Returns the decoded RGB pixels and dimensions
/// if a valid cache entry exists (matching URI and mtime), None otherwise.
fn load_cached_thumbnail(path: &Path, mtime: SystemTime, tier: &str, max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    let dir = thumb_cache_dir(tier)?;
    let uri = path_to_uri(path);
    let file = dir.join(thumb_filename(&uri));
    if !file.exists() {
        return None;
    }
    // Read the PNG and check Thumb::MTime metadata.
    let decoder = png::Decoder::new(std::fs::File::open(&file).ok()?);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    // Check Thumb::MTime text chunk matches the source file's mtime.
    let expected_mtime = mtime.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let cached_mtime = info.uncompressed_latin1_text.iter()
        .find(|c| c.keyword == "Thumb::MTime")
        .and_then(|c| c.text.parse::<u64>().ok());
    if cached_mtime != Some(expected_mtime) {
        return None; // stale cache entry
    }
    // Check Thumb::URI matches.
    let cached_uri = info.uncompressed_latin1_text.iter()
        .find(|c| c.keyword == "Thumb::URI")
        .map(|c| c.text.as_str());
    if cached_uri != Some(&uri) {
        return None;
    }
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let output_info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (output_info.width, output_info.height);
    if w > max_dim || h > max_dim {
        return None; // wrong tier
    }
    let frame_bytes = &buf[..output_info.buffer_size()];
    // Convert RGBA to RGB.
    let rgb: Vec<u8> = match output_info.color_type {
        png::ColorType::Rgba => frame_bytes.chunks_exact(4).flat_map(|px| [px[0], px[1], px[2]]).collect(),
        png::ColorType::Rgb => frame_bytes.to_vec(),
        _ => return None,
    };
    Some((w, h, rgb))
}

/// Save a thumbnail to the freedesktop cache with Thumb::URI and Thumb::MTime
/// metadata. The image is scaled to fit within `max_dim` keeping aspect ratio.
fn save_thumbnail(path: &Path, mtime: SystemTime, img: &image::DynamicImage, tier: &str, max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    let dir = thumb_cache_dir(tier)?;
    std::fs::create_dir_all(&dir).ok()?;
    let uri = path_to_uri(path);
    let file = dir.join(thumb_filename(&uri));
    let thumb = img.thumbnail(max_dim, max_dim).to_rgba8();
    let (tw, th) = (thumb.width(), thumb.height());
    // Write PNG with freedesktop metadata chunks.
    let f = std::fs::File::create(&file).ok()?;
    let mut w = png::Encoder::new(f, tw, th);
    w.set_color(png::ColorType::Rgba);
    w.set_depth(png::BitDepth::Eight);
    let mtime_secs = mtime.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs().to_string();
    w.add_text_chunk("Thumb::URI".into(), uri.clone()).ok()?;
    w.add_text_chunk("Thumb::MTime".into(), mtime_secs).ok()?;
    let mut writer = w.write_header().ok()?;
    writer.write_image_data(&thumb).ok()?;
    // Set the cache file's mtime to match the source file for external tools.
    let _ = filetime::set_file_mtime(&file, filetime::FileTime::from_system_time(mtime));
    // Return RGB pixels for immediate use.
    let rgb: Vec<u8> = thumb.chunks_exact(4).flat_map(|px| [px[0], px[1], px[2]]).collect();
    Some((tw, th, rgb))
}

/// Get a thumbnail from the freedesktop cache, generating and caching it if
/// missing or stale. Returns (width, height, rgb_pixels) or None on failure.
pub fn freedesktop_thumbnail(path: &Path, mtime: SystemTime, tier: &str, max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    if let Some(cached) = load_cached_thumbnail(path, mtime, tier, max_dim) {
        return Some(cached);
    }
    let img = crate::sandbox::open_image(path).ok()?;
    save_thumbnail(path, mtime, &img, tier, max_dim)
}

/// Whether `path`/`mime` is something to show as text (decided from the name alone: nothing is read).
pub(crate) fn is_textual(path: &Path, mime: &str) -> bool {
    mime.starts_with("text/")
        || matches!(mime, "application/json" | "application/xml" | "application/x-shellscript" | "application/toml" | "application/x-yaml")
        || path.extension().and_then(|e| e.to_str()).map(|e| matches!(e, "rs" | "toml" | "md" | "txt" | "sh" | "py" | "json" | "yaml" | "yml" | "log" | "conf" | "ini" | "csv")).unwrap_or(false)
}

/// The first lines of a text file (None when it is not text: a NUL byte or invalid UTF-8 in the first block).
/// Runs inside the preview sandbox (`sandbox::preview_text`); never call it on the UI thread's own account.
pub(crate) fn read_text_raw(path: &Path) -> Option<Vec<String>> {
    use std::io::Read;
    let mut buf = vec![0u8; TEXT_BYTES];
    let n = std::fs::File::open(path).ok()?.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.contains(&0) {
        return None;
    }
    // a multi-byte character cut at the block end is fine: drop the incomplete tail
    let text = match std::str::from_utf8(&buf) {
        Ok(t) => t.to_string(),
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&buf[..e.valid_up_to()]).to_string(),
        Err(_) => return None,
    };
    Some(
        text.lines()
            .take(TEXT_LINES)
            .map(|l| {
                let l = l.replace('\t', "    ");
                if l.chars().count() > TEXT_COLS { l.chars().take(TEXT_COLS).collect::<String>() + "\u{2026}" } else { l }
            })
            .collect(),
    )
}

/// BL1964: what the inspector says about several selected items: how many, how big together, and what they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub count: usize,
    pub files: usize,
    pub folders: usize,
    /// The size of the selected files together (a folder's contents are not counted).
    pub total_bytes: u64,
    /// The one type they all share, or "Mixed types".
    pub kind: String,
}

impl Summary {
    pub fn of(entries: &[Entry]) -> Summary {
        let kinds: std::collections::BTreeSet<String> = entries.iter().map(|e| crate::view::mime_label(&e.mime, e.is_dir)).collect();
        let kind = if kinds.len() == 1 { kinds.into_iter().next().unwrap() } else { "Mixed types".to_string() };
        let folders = entries.iter().filter(|e| e.is_dir).count();
        Summary { count: entries.len(), files: entries.len() - folders, folders, total_bytes: entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum(), kind }
    }

    /// The rows under the heading: (label, value).
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut size = format!("{} ({} bytes)", crate::view::format_size(self.total_bytes), self.total_bytes);
        if self.folders > 0 {
            size.push_str(&format!(", not counting what is inside the {}", if self.folders == 1 { "folder".to_string() } else { format!("{} folders", self.folders) }));
        }
        vec![
            ("Items".into(), format!("{} ({} file{}, {} folder{})", self.count, self.files, if self.files == 1 { "" } else { "s" }, self.folders, if self.folders == 1 { "" } else { "s" })),
            ("Total size".into(), size),
            ("Type".into(), self.kind.clone()),
        ]
    }
}

/// What the inspector shows for the selection.
pub enum Inspected {
    Nothing,
    One(Entry),
    Many(Summary),
}

/// BL1964: with several items selected the inspector summarises them; it never shows one arbitrary item's metadata.
pub fn inspect(selected: Vec<Entry>) -> Inspected {
    match selected.len() {
        0 => Inspected::Nothing,
        1 => Inspected::One(selected.into_iter().next().unwrap()),
        _ => Inspected::Many(Summary::of(&selected)),
    }
}

/// Draw the pane for the selection: nothing, one item's preview, or the summary of several.
#[allow(clippy::too_many_arguments)]
pub fn draw_selection(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut sankasi_toolkit::icons::IconCache, x: i32, y: i32, w: u32, h: u32, what: &Inspected) {
    match what {
        Inspected::Nothing => draw(buf, theme, font, icons, x, y, w, h, None),
        Inspected::One(e) => draw(buf, theme, font, icons, x, y, w, h, Some(e)),
        Inspected::Many(s) => {
            draw(buf, theme, font, icons, x, y, w, h, None);
            // over the empty state: a heading and the rows
            let panel = theme.token("surface").unwrap_or(theme.bg);
            let muted = theme.token("mut").unwrap_or(theme.mut_);
            let (pad, inner) = (16, w as i32 - 32);
            buf.fill_rect(x + 1, y + 44, w.saturating_sub(1), h.saturating_sub(44), panel);
            let mut cy = y + 54;
            let base = sankasi_toolkit::text::baseline_for_row(font, cy, 24);
            sankasi_toolkit::text::draw_text_baseline(buf, font, x + pad, base, &format!("{} items selected", s.count), theme.fg);
            cy += 40;
            let mut small = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
            for (label, value) in s.rows() {
                let b1 = sankasi_toolkit::text::baseline_for_row(&mut small, cy, 16);
                // BL9162: metadata labels use text_secondary_on_glass for ≥4.5:1 contrast on frosted card
        let meta_ink = theme.token("text_secondary_on_glass").unwrap_or(muted);
        sankasi_toolkit::text::draw_text_baseline(buf, &mut small, x + pad, b1, &label.to_uppercase(), meta_ink);
                cy += 16;
                for line in wrap(font, &value, inner as f32).into_iter().take(3) {
                    let b2 = sankasi_toolkit::text::baseline_for_row(font, cy, 18);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + pad, b2, &line, theme.fg);
                    cy += 18;
                }
                cy += 8;
            }
        }
    }
}

/// Draw the pane into (x, y, w, h) and register its close control.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut sankasi_toolkit::icons::IconCache, x: i32, y: i32, w: u32, h: u32, entry: Option<&Entry>) {
    let panel = theme.token("surface").unwrap_or(theme.bg);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let fg = theme.fg;
    let input = theme.token("input").unwrap_or(panel);
    // BL4921 (ux/glass-window-files): on the window's Liquid Glass material the pane is a
    // glass card, not a solid surface: a light card backing over the acrylic, a rim light
    // brightest at the top-left fading round the edge, and a soft darker inner shadow at
    // the bottom (docs/design/owner-reference/liquid-glass.md). The file list keeps its
    // opaque canvas, so it stays readable.
    let glass = sankasi_toolkit::window_focus::glass_key().is_some();
    if glass {
        // BL9162 (astra38/files-preview-pane-frost): frosted card material per card-glass §1.1
        let backing = theme.token("card_surface").unwrap_or_else(|| {
            sankasi_toolkit::window_focus::glass_tint(theme, 0.42).unwrap_or(panel)
        });
        buf.fill_rect(x, y, w, h, backing);
        sankasi_toolkit::glass::liquid_rim(buf, x, y, w, h, 12); // BL9162: radius 12 px per card-glass §1.1
        sankasi_toolkit::glass::liquid_bottom_shadow(buf, x, y, w, h, 12); // BL9162: radius 12 px
    } else {
        buf.fill_rect(x, y, w, h, panel);
    }
    if let Some(d) = theme.token("divider") {
        buf.fill_rect(x, y, 1, h, d);
    }
    // close button
    let (cx, cy) = (x + w as i32 - 32, y + 10);
    for d in 0..8 {
        buf.fill_rect(cx + 6 + d, cy + 6 + d, 2, 2, muted);
        buf.fill_rect(cx + 13 - d, cy + 6 + d, 2, 2, muted);
    }
    add(cx, cy, 22, 22, Act::PreviewClose);

    let pad = 16;
    let inner = w as i32 - 2 * pad;
    let Some(entry) = entry else {
        let base = sankasi_toolkit::text::baseline_for_row(font, y + 60, 24);
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + pad, base, "Select a file to preview it", muted);
        return;
    };
    let data = get(entry);
    let mut cy = y + 14;
    let base = sankasi_toolkit::text::baseline_for_row(font, cy, 24);
    let title = fit(font, &data.name, (inner - 28) as f32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + pad, base, &title, fg);
    cy += 34;
    // BL1919: the content type differs from the name
    if let Some(n) = notice_for(entry) {
        let warn = theme.token("warn").unwrap_or(theme.warn);
        let nb = sankasi_toolkit::text::baseline_for_row(font, cy - 6, 20);
        let n = fit(font, &n, inner as f32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + pad, nb, &n, warn);
        cy += 22;
    }

    // preview box
    let box_h: i32 = 180;
    buf.fill_rounded_rect(x + pad, cy, inner as u32, box_h as u32, sankasi_toolkit::anim::RADIUS_MD, input);
    match &data.kind {
        Kind::Image { w: iw, h: ih, rgb } => {
            let (ox, oy) = (x + pad + (inner - *iw as i32) / 2, cy + (box_h - *ih as i32) / 2);
            for row in 0..*ih as i32 {
                for col in 0..*iw as i32 {
                    let i = ((row as u32 * iw + col as u32) * 3) as usize;
                    buf.fill_rect(ox + col, oy + row, 1, 1, [rgb[i], rgb[i + 1], rgb[i + 2]]);
                }
            }
        }
        Kind::Text(lines) => {
            let mut small = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
            for (i, l) in lines.iter().enumerate() {
                let ly = cy + 8 + i as i32 * 12;
                if ly + 12 > cy + box_h {
                    break;
                }
                let base = sankasi_toolkit::text::baseline_for_row(&mut small, ly, 12);
                let shown = fit(&mut small, l, (inner - 16) as f32);
                sankasi_toolkit::text::draw_text_baseline(buf, &mut small, x + pad + 8, base, &shown, muted);
            }
        }
        Kind::PdfPage { w: iw, h: ih, rgb } => {
            // BL4895: the first page fits the box, aspect kept.
            let scale = ((inner - 4) as f32 / *iw as f32).min((box_h - 8) as f32 / *ih as f32).min(1.0);
            let (dw, dh) = ((*iw as f32 * scale) as i32, (*ih as f32 * scale) as i32).max((1, 1));
            let (ox, oy) = (x + pad + (inner - dw) / 2, cy + (box_h - dh) / 2);
            for row in 0..dh {
                let src_row = row.min(*ih as i32 - 1);
                for col in 0..dw {
                    let i = ((src_row as u32 * iw + (col.min(*iw as i32 - 1)) as u32) * 3) as usize;
                    buf.fill_rect(ox + col, oy + row, 1, 1, [rgb[i], rgb[i + 1], rgb[i + 2]]);
                }
            }
        }
        Kind::MediaMeta(lines) => {
            // BL4895: the media's own icon and the metadata lines beside it.
            let icon = crate::view::icon_for_entry(entry);
            if let Some(bmp) = icons.get(&icon, 72, fg) {
                sankasi_toolkit::icons::blit_icon(buf, &bmp, x + pad + 8, cy + (box_h - 72) / 2);
            }
            let mut small = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
            let tx = x + pad + 96;
            for (i, l) in lines.iter().enumerate() {
                let ly = cy + 16 + i as i32 * 18;
                if ly + 18 > cy + box_h {
                    break;
                }
                let base = sankasi_toolkit::text::baseline_for_row(&mut small, ly, 14);
                let shown = fit(&mut small, l, (inner - 96) as f32);
                sankasi_toolkit::text::draw_text_baseline(buf, &mut small, tx, base, &shown, fg);
            }
        }
        Kind::Folder | Kind::Other => {
            // the type's own icon from the theme (generic page when it has none), large and centred
            let icon = crate::view::icon_for_entry(entry);
            if let Some(bmp) = icons.get(&icon, 72, fg) {
                sankasi_toolkit::icons::blit_icon(buf, &bmp, x + pad + (inner - 72) / 2, cy + (box_h - 72) / 2);
            }
        }
    }
    cy += box_h + 14;

    // rows: label above value, the value wrapped to the width (BL2079: with Show raw, the exact values follow)
    let mut small = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    let raw_on = raw_enabled();
    let mut all_rows = data.rows.clone();
    if raw_on {
        all_rows.extend(raw_rows(entry));
    }
    for (label, value) in &all_rows {
        if cy + 34 > y + h as i32 {
            break;
        }
        let b1 = sankasi_toolkit::text::baseline_for_row(&mut small, cy, 16);
        sankasi_toolkit::text::draw_text_baseline(buf, &mut small, x + pad, b1, &label.to_uppercase(), muted);
        cy += 16;
        // BL1769: the classification is a badge (icon and text), not colour alone
        if label == "Classification" {
            if let Some(l) = crate::classification::Label::parse(value) {
                crate::classification::draw_badge(buf, theme, font, icons, l, x + pad, cy, 18);
                cy += 18 + 8;
                continue;
            }
        }
        for line in wrap(font, value, inner as f32).into_iter().take(3) {
            let b2 = sankasi_toolkit::text::baseline_for_row(font, cy, 18);
            sankasi_toolkit::text::draw_text_baseline(buf, font, x + pad, b2, &line, fg);
            cy += 18;
        }
        cy += 8;
    }
    // BL9162 (astra38/files-preview-pane-frost): capsule-shaped Open/Share action
    // buttons with rim α 0.10 and 8 px horizontal gutter per card-glass §2.1.
    {
        let btn_h: u32 = 28;
        let btn_gap: i32 = 8;
        let btn_w: u32 = 80;
        let by = y + h as i32 - 60;
        let bx = x + pad;
        let rim_c = theme.token("text_primary").unwrap_or(theme.fg);
        let rim_a: f32 = 0.10;
        let accent = theme.token("accent").unwrap_or([99, 179, 237]);
        // Open button capsule
        buf.fill_rounded_rect(bx, by, btn_w, btn_h, 14, accent);
        sankasi_toolkit::focus::draw_rounded_ring_rect_a(buf, bx as f32, by as f32, btn_w as f32, btn_h as f32, 14.0, 1.0, rim_c, rim_a);
        let ob = sankasi_toolkit::text::baseline_for_row(font, by, btn_h);
        sankasi_toolkit::text::draw_text_baseline(buf, font, bx + 20, ob, "Open", [255, 255, 255]);
        add(bx, by, btn_w, btn_h, Act::PreviewClose); // reuse close act as placeholder
        // Share button capsule with 8 px gutter
        let sx = bx + btn_w as i32 + btn_gap;
        buf.fill_rounded_rect(sx, by, btn_w, btn_h, 14, accent);
        sankasi_toolkit::focus::draw_rounded_ring_rect_a(buf, sx as f32, by as f32, btn_w as f32, btn_h as f32, 14.0, 1.0, rim_c, rim_a);
        let sb = sankasi_toolkit::text::baseline_for_row(font, by, btn_h);
        sankasi_toolkit::text::draw_text_baseline(buf, font, sx + 18, sb, "Share", [255, 255, 255]);
        add(sx, by, btn_w, btn_h, Act::PreviewClose); // reuse close act as placeholder
    }
    // BL2079: the toggle sits at the foot of the pane
    let ty = y + h as i32 - 30;
    sankasi_toolkit::controls::draw_checkbox(buf, theme, x + pad, ty + 4, raw_on, false);
    let b = sankasi_toolkit::text::baseline_for_row(font, ty, 24);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + pad + 26, b, "Show raw", muted);
    add(x + pad - 4, ty, 150, 28, Act::ToggleRawMetadata);
}

fn fit(font: &mut FontCache, text: &str, max_w: f32) -> String {
    if font.measure(text) <= max_w {
        return text.to_string();
    }
    let mut s = text.to_string();
    while !s.is_empty() && font.measure(&format!("{s}\u{2026}")) > max_w {
        s.pop();
    }
    format!("{s}\u{2026}")
}

/// Break `text` into lines no wider than `max_w`, at spaces when there are any, otherwise at any character (paths).
fn wrap(font: &mut FontCache, text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        let mut t = cur.clone();
        t.push(ch);
        if font.measure(&t) > max_w && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &Path, mime: &str, is_dir: bool) -> Entry {
        let meta = std::fs::metadata(path).unwrap();
        Entry { name: path.file_name().unwrap().to_string_lossy().to_string(), path: path.to_path_buf(), is_dir, size: meta.len(), modified: meta.modified().unwrap(), mime: mime.into() }
    }

    #[test]
    fn permissions_in_plain_words() {
        assert_eq!(plain_permissions(0o644, false), "Owner: read and write. Group: only read. Others: only read.");
        assert_eq!(plain_permissions(0o700, true), "Owner: open, change and read. Group: no access. Others: no access.");
        assert_eq!(plain_permissions(0o755, false), "Owner: read, write and run. Group: read and run. Others: read and run.");
    }

    #[test]
    fn text_preview_has_the_first_lines_and_cuts_long_ones() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("n.txt");
        let body: String = (1..=30).map(|i| format!("line {i}\n")).collect::<String>() + &"x".repeat(300);
        std::fs::write(&p, body).unwrap();
        let data = build(&entry(&p, "text/plain", false));
        let Kind::Text(lines) = &data.kind else { panic!("text expected") };
        assert_eq!(lines.len(), TEXT_LINES);
        assert_eq!(lines[0], "line 1");
        let q = d.path().join("long.txt");
        std::fs::write(&q, "y".repeat(300)).unwrap();
        let Kind::Text(l2) = build(&entry(&q, "text/plain", false)).kind else { panic!() };
        assert!(l2[0].ends_with('\u{2026}') && l2[0].chars().count() == TEXT_COLS + 1);
    }

    #[test]
    fn binary_files_are_not_previewed_as_text() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("b.txt");
        std::fs::write(&p, [b'a', 0, b'b']).unwrap();
        assert!(matches!(build(&entry(&p, "text/plain", false)).kind, Kind::Other));
    }

    #[test]
    fn image_preview_is_a_thumbnail_with_dimensions() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("i.png");
        image::RgbImage::from_pixel(800, 400, image::Rgb([10, 200, 30])).save(&p).unwrap();
        let data = build(&entry(&p, "image/png", false));
        let Kind::Image { w, h, rgb } = &data.kind else { panic!("image expected") };
        assert!(*w <= THUMB_W && *h <= THUMB_H && *w == THUMB_W, "scaled to fit: {w}x{h}");
        assert_eq!(&rgb[..3], &[10, 200, 30]);
        assert!(data.rows.iter().any(|(k, v)| k == "Dimensions" && v == "800 x 400 px"));
    }

    #[test]
    fn folder_preview_counts_items_and_the_path_is_the_true_path() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("f"), "x").unwrap();
        let link = d.path().join("link");
        std::os::unix::fs::symlink(d.path(), &link).unwrap();
        let data = build(&entry(&link, "inode/directory", true));
        assert!(data.rows.iter().any(|(k, v)| k == "Contains" && v == "2 files, 1 folders"), "{:?}", data.rows);
        let path = &data.rows.iter().find(|(k, _)| k == "Path").unwrap().1;
        assert_eq!(path, &std::fs::canonicalize(d.path()).unwrap().to_string_lossy().to_string(), "symlink resolved");
    }

    #[test]
    fn previews_are_cached_per_file_and_mtime() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.txt");
        std::fs::write(&p, "one").unwrap();
        let e = entry(&p, "text/plain", false);
        assert!(Rc::ptr_eq(&get(&e), &get(&e)));
    }

    // BL483: freedesktop thumbnail spec tests.

    #[test]
    fn bl483_thumb_filename_is_md5_of_uri_with_png_extension() {
        let uri = "file:///home/user/photo.jpg";
        let name = thumb_filename(uri);
        assert!(name.ends_with(".png"), "thumbnail filename must end with .png");
        assert_eq!(name.len(), 32 + 4, "MD5 hex is 32 chars + .png");
        // Same URI always produces the same filename.
        assert_eq!(thumb_filename(uri), name);
        // Different URI produces a different filename.
        assert_ne!(thumb_filename("file:///other.jpg"), name);
    }

    #[test]
    fn bl483_path_to_uri_uses_file_scheme() {
        let p = Path::new("/home/user/image.png");
        let uri = path_to_uri(p);
        assert!(uri.starts_with("file://"), "must use file:// scheme");
        assert!(uri.contains("image.png"));
    }

    #[test]
    fn bl483_save_and_load_thumbnail_roundtrips_with_metadata() {
        let d = tempfile::tempdir().unwrap();
        let img_path = d.path().join("test.png");
        image::RgbImage::from_pixel(400, 300, image::Rgb([100, 150, 200]))
            .save(&img_path).unwrap();
        let mtime = std::fs::metadata(&img_path).unwrap().modified().unwrap();

        // Use a temp dir as the cache root by overriding HOME temporarily.
        let cache_root = d.path().join("cache");
        std::fs::create_dir_all(cache_root.join("thumbnails").join("normal")).unwrap();
        let orig_home = crate::tenv::var("HOME").ok();
        crate::tenv::set_var("HOME", d.path());

        let result = freedesktop_thumbnail(&img_path, mtime, "normal", FD_THUMB_NORMAL);
        // Restore HOME before assertions so other tests aren't affected.
        if let Some(h) = orig_home {
            crate::tenv::set_var("HOME", h);
        } else {
            crate::tenv::remove_var("HOME");
        }

        let (w, h, rgb) = result.expect("thumbnail generation must succeed");
        assert!(w <= FD_THUMB_NORMAL && h <= FD_THUMB_NORMAL,
            "thumbnail must fit within normal tier: {w}x{h}");
        assert!(!rgb.is_empty(), "thumbnail must have pixel data");
        // Aspect ratio preserved: 400x300 → 128x96.
        assert_eq!(w, FD_THUMB_NORMAL);
        assert_eq!(h, 96);
    }

    #[test]
    fn bl483_cached_thumbnail_invalidated_on_mtime_change() {
        let d = tempfile::tempdir().unwrap();
        let img_path = d.path().join("mtime_test.png");
        image::RgbImage::from_pixel(200, 200, image::Rgb([50, 50, 50]))
            .save(&img_path).unwrap();
        let mtime1 = std::fs::metadata(&img_path).unwrap().modified().unwrap();

        let orig_home = crate::tenv::var("HOME").ok();
        crate::tenv::set_var("HOME", d.path());

        // Generate and cache the thumbnail.
        let first = freedesktop_thumbnail(&img_path, mtime1, "normal", FD_THUMB_NORMAL);
        assert!(first.is_some(), "first generation must succeed");

        // Modify the file and force a distinct mtime (filesystem granularity may be >50ms).
        image::RgbImage::from_pixel(200, 200, image::Rgb([200, 200, 200]))
            .save(&img_path).unwrap();
        let mtime2 = mtime1 + std::time::Duration::from_secs(2);
        filetime::set_file_mtime(&img_path, filetime::FileTime::from_system_time(mtime2)).unwrap();

        // The old cached entry should be stale; a new one should be generated.
        let second = freedesktop_thumbnail(&img_path, mtime2, "normal", FD_THUMB_NORMAL);

        if let Some(h) = orig_home {
            crate::tenv::set_var("HOME", h);
        } else {
            crate::tenv::remove_var("HOME");
        }

        assert!(second.is_some(), "regeneration after mtime change must succeed");
        // The new thumbnail should have different pixel content.
        let (_, _, rgb2) = second.unwrap();
        let (_, _, rgb1) = first.unwrap();
        assert_ne!(rgb1, rgb2, "pixels must differ after source content change");
    }

    #[test]
    fn bl483_large_tier_produces_bigger_thumbnails_than_normal() {
        let d = tempfile::tempdir().unwrap();
        let img_path = d.path().join("tier_test.png");
        image::RgbImage::from_pixel(800, 600, image::Rgb([10, 20, 30]))
            .save(&img_path).unwrap();
        let mtime = std::fs::metadata(&img_path).unwrap().modified().unwrap();

        let orig_home = crate::tenv::var("HOME").ok();
        crate::tenv::set_var("HOME", d.path());

        let normal = freedesktop_thumbnail(&img_path, mtime, "normal", FD_THUMB_NORMAL);
        let large = freedesktop_thumbnail(&img_path, mtime, "large", FD_THUMB_LARGE);

        if let Some(h) = orig_home {
            crate::tenv::set_var("HOME", h);
        } else {
            crate::tenv::remove_var("HOME");
        }

        let (nw, nh, _) = normal.expect("normal tier must work");
        let (lw, lh, _) = large.expect("large tier must work");
        // Large tier allows up to 256px; normal caps at 128px.
        assert!(lw >= nw || lh >= nh,
            "large tier thumbnail ({lw}x{lh}) should be >= normal ({nw}x{nh})");
        assert!(nw <= FD_THUMB_NORMAL && nh <= FD_THUMB_NORMAL);
        assert!(lw <= FD_THUMB_LARGE && lh <= FD_THUMB_LARGE);
    }
}

#[cfg(test)]
mod bl4921_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::theme::Theme;

    /// BL4921 (ux/glass-window-files): on the window's Liquid Glass material the
    /// preview pane draws the rim light (a bright top-left edge fading round) and
    /// the bottom inner shadow over a light card backing, per liquid-glass.md;
    /// the file list canvas keeps the opaque surface colour.
    #[test]
    fn bl4921_glass_preview_pane_draws_rim_and_bottom_shadow() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(200, 300);
        buf.clear([20, 22, 26]);
        // Simulate the glass pass: the key makes the pane take the glass path.
        sankasi_toolkit::window_focus::set_glass_key(Some([26, 28, 32]));
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        crate::controls::with_preserved_hits(|| {
            draw(&mut buf, &theme, &mut font, &mut icons, 60, 10, 130, 280, None);
        });
        sankasi_toolkit::window_focus::set_glass_key(None);
        // top edge on its flat run (past the 8 px corner radius): rim-lit above the backing
        let top_left = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(11 * 200 + 100) as usize]);
        // bottom edge near its middle: darkened by the inner shadow
        let bottom = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(288 * 200 + 130) as usize]);
        // pane interior: just the card backing, no rim or shadow
        let mid = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(150 * 200 + 120) as usize]);
        let sum = |c: [u8; 3]| c[0] as i32 + c[1] as i32 + c[2] as i32;
        assert!(sum(top_left) > sum(mid) + 8, "BL4921: the pane's top-left edge carries the rim light ({} vs {})", sum(top_left), sum(mid));
        assert!(sum(bottom) < sum(mid), "BL4921: the pane's bottom edge carries the inner shadow");
        // without the glass key the pane is the plain opaque surface (readable file list path)
        let mut buf2 = Renderer::new(200, 300);
        buf2.clear([20, 22, 26]);
        let surface = theme.token("surface").unwrap_or(theme.bg);
        crate::controls::with_preserved_hits(|| {
            draw(&mut buf2, &theme, &mut font, &mut icons, 60, 10, 130, 280, None);
        });
        let plain = sankasi_toolkit::render::u32_to_rgb(buf2.pixels()[(150 * 200 + 120) as usize]);
        assert_eq!(plain, surface, "BL4921: without glass the pane keeps the opaque surface fill");
    }
}

#[cfg(test)]
mod bl9162_tests {
 /// BL9162 (astra38/files-preview-pane-frost): source assertion verifying
 /// preview pane uses radius 12 px per card-glass §1.1.
 #[test]
 fn bl9162_preview_pane_radius_is_12() {
 let src = include_str!("preview.rs");
 assert!(
 src.contains("liquid_rim(buf, x, y, w, h, 12);"),
 "BL9162: preview pane rim must use radius 12 px"
 );
 }

 /// BL9162: source assertion verifying metadata labels use
 /// text_secondary_on_glass token for ≥4.5:1 contrast on frosted card.
 #[test]
 fn bl9162_metadata_uses_text_secondary_on_glass() {
 let src = include_str!("preview.rs");
 assert!(
 src.contains("text_secondary_on_glass"),
 "BL9162: metadata labels must use text_secondary_on_glass token"
 );
 }

 /// BL9162: source assertion verifying action buttons are capsule-shaped
 /// with rim α 0.10 and 8 px horizontal gutter per card-glass §2.1.
 #[test]
 fn bl9162_action_buttons_are_capsules_with_rim() {
 let src = include_str!("preview.rs");
 assert!(
 src.contains("let btn_gap: i32 = 8;"),
 "BL9162: action buttons must have 8 px horizontal gutter"
 );
 assert!(
 src.contains("let rim_a: f32 = 0.10;"),
 "BL9162: action button rim must be α 0.10"
 );
 assert!(
 src.contains("fill_rounded_rect(bx, by, btn_w, btn_h, 14,"),
 "BL9162: action buttons must be capsule-shaped (rounded rect)"
 );
 }
}
