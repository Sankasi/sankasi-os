//! BL1670: MIME detection by content (files-browser-ux.txt p.19, MIME detection). The type is read from the file's
//! first bytes with the shared-mime-info magic rules (`/usr/share/mime/magic`, parsed here, never by shelling out to
//! `file`), with a small built-in rule set when that database is missing. Properties shows it beside the type the
//! extension claims and warns on a mismatch (a `.jpg` that is an executable); Open With and the default open use the
//! detected type when the extension is missing or wrong.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// How much of a file the rules may look at.
const SNIFF_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
struct Rule {
    indent: usize,
    start: usize,
    range: usize,
    value: Vec<u8>,
    mask: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
struct Section {
    priority: u32,
    mime: String,
    rules: Vec<Rule>,
}

pub struct MagicDb {
    sections: Vec<Section>,
    /// child -> parents, from shared-mime-info `subclasses` and `aliases`.
    parents: HashMap<String, Vec<String>>,
}

/// shared-mime-info magic format, the rules of the types a file manager meets most.
const BUILTIN: &[u8] = b"MIME-Magic\0\n\
[50:image/png]\n>0=\0\x04\x89PNG\n\
[50:image/jpeg]\n>0=\0\x03\xff\xd8\xff\n\
[50:image/gif]\n>0=\0\x06GIF89a\n>0=\0\x06GIF87a\n\
[50:application/pdf]\n>0=\0\x05%PDF-\n\
[50:application/zip]\n>0=\0\x04PK\x03\x04\n\
[50:application/gzip]\n>0=\0\x02\x1f\x8b\n\
[50:application/x-executable]\n>0=\0\x04\x7fELF\n1>16=\0\x02\x02\0&\xff\xff\n\
[50:application/x-sharedlib]\n>0=\0\x04\x7fELF\n1>16=\0\x02\x03\0&\xff\xff\n\
[40:application/x-shellscript]\n>0=\0\x02#!\n";

impl MagicDb {
    /// Parse the shared-mime-info `magic` file format.
    pub fn from_bytes(b: &[u8]) -> Option<MagicDb> {
        let head = b"MIME-Magic\0\n";
        if !b.starts_with(head) {
            return None;
        }
        let mut sections: Vec<Section> = Vec::new();
        let mut i = head.len();
        while i < b.len() {
            if b[i] == b'[' {
                let end = b[i..].iter().position(|c| *c == b']')? + i;
                let (pri, mime) = std::str::from_utf8(&b[i + 1..end]).ok()?.split_once(':')?;
                sections.push(Section { priority: pri.parse().ok()?, mime: mime.to_string(), rules: vec![] });
                i = end + 2; // "]\n"
                continue;
            }
            // a rule line: [indent]>start=<len be16><value>[&<mask>][~word][+range]\n
            let sec = sections.last_mut()?;
            let mut j = i;
            while b.get(j)?.is_ascii_digit() {
                j += 1;
            }
            let indent = if j > i { std::str::from_utf8(&b[i..j]).ok()?.parse().ok()? } else { 0 };
            if *b.get(j)? != b'>' {
                return None;
            }
            j += 1;
            let eq = b[j..].iter().position(|c| *c == b'=')? + j;
            let start: usize = std::str::from_utf8(&b[j..eq]).ok()?.parse().ok()?;
            j = eq + 1;
            let len = u16::from_be_bytes([*b.get(j)?, *b.get(j + 1)?]) as usize;
            j += 2;
            let value = b.get(j..j + len)?.to_vec();
            j += len;
            let mut mask = None;
            if b.get(j) == Some(&b'&') {
                mask = Some(b.get(j + 1..j + 1 + len)?.to_vec());
                j += 1 + len;
            }
            if b.get(j) == Some(&b'~') {
                j += 1;
                while b.get(j)?.is_ascii_digit() {
                    j += 1;
                }
            }
            let mut range = 1;
            if b.get(j) == Some(&b'+') {
                let s = j + 1;
                j = s;
                while b.get(j)?.is_ascii_digit() {
                    j += 1;
                }
                range = std::str::from_utf8(&b[s..j]).ok()?.parse::<usize>().ok()? ;
            }
            if *b.get(j)? != b'\n' {
                return None;
            }
            sec.rules.push(Rule { indent, start, range: range.max(1), value, mask });
            i = j + 1;
        }
        sections.sort_by(|a, c| c.priority.cmp(&a.priority));
        Some(MagicDb { sections, parents: HashMap::new() })
    }

    /// The system database (and class hierarchy) when installed, the built-in rules otherwise.
    pub fn system() -> MagicDb {
        let dirs = system_mime_dirs();
        let mut db = dirs.iter().find_map(|d| std::fs::read(d.join("magic")).ok().and_then(|b| MagicDb::from_bytes(&b))).unwrap_or_else(|| MagicDb::from_bytes(BUILTIN).expect("built-in rules"));
        for d in &dirs {
            for file in ["subclasses", "aliases"] {
                if let Ok(t) = std::fs::read_to_string(d.join(file)) {
                    for l in t.lines() {
                        if let Some((child, parent)) = l.split_once(' ') {
                            db.parents.entry(child.to_string()).or_default().push(parent.trim().to_string());
                        }
                    }
                }
            }
        }
        db
    }

    pub fn builtin() -> MagicDb {
        MagicDb::from_bytes(BUILTIN).expect("built-in rules")
    }

    /// The type of `data` (the file's first bytes) by the highest-priority matching rule.
    pub fn detect(&self, data: &[u8]) -> Option<&str> {
        self.sections.iter().find(|s| matches_section(s, data)).map(|s| s.mime.as_str())
    }

    /// Whether `a` is `b` or derives from it (subclass or alias chain).
    pub fn is_a(&self, a: &str, b: &str) -> bool {
        let mut seen = vec![a.to_string()];
        let mut i = 0;
        while i < seen.len() {
            if seen[i] == b {
                return true;
            }
            if let Some(ps) = self.parents.get(&seen[i]) {
                for p in ps {
                    if !seen.contains(p) {
                        seen.push(p.clone());
                    }
                }
            }
            i += 1;
        }
        false
    }
}

fn rule_matches(r: &Rule, data: &[u8]) -> bool {
    (r.start..r.start + r.range).any(|off| {
        data.get(off..off + r.value.len()).is_some_and(|w| match &r.mask {
            Some(m) => w.iter().zip(&r.value).zip(m).all(|((d, v), m)| d & m == v & m),
            None => w == r.value.as_slice(),
        })
    })
}

/// A rule matches when its own test does and, if it has indented sub-rules, one of them does too.
fn matches_from(rules: &[Rule], idx: usize, data: &[u8]) -> bool {
    let r = &rules[idx];
    if !rule_matches(r, data) {
        return false;
    }
    let mut children = false;
    let mut k = idx + 1;
    while k < rules.len() && rules[k].indent > r.indent {
        if rules[k].indent == r.indent + 1 {
            children = true;
            if matches_from(rules, k, data) {
                return true;
            }
        }
        k += 1;
    }
    !children
}

fn matches_section(s: &Section, data: &[u8]) -> bool {
    (0..s.rules.len()).filter(|&i| s.rules[i].indent == 0).any(|i| matches_from(&s.rules, i, data))
}

fn system_mime_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(h) = crate::tenv::var("XDG_DATA_HOME") {
        if !h.is_empty() {
            v.push(PathBuf::from(h).join("mime"));
        }
    }
    if let Ok(h) = crate::tenv::var("HOME") {
        v.push(PathBuf::from(h).join(".local/share/mime"));
    }
    let dirs = crate::tenv::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    v.extend(dirs.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join("mime")));
    v
}

thread_local! {
    static DB: std::cell::OnceCell<MagicDb> = const { std::cell::OnceCell::new() };
}

fn with_db<R>(f: impl FnOnce(&MagicDb) -> R) -> R {
    DB.with(|c| f(c.get_or_init(MagicDb::system)))
}

/// The first bytes of a file (None for folders and unreadable files).
fn head(path: &Path) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(path).ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut buf = vec![0u8; SNIFF_BYTES];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(buf)
}

/// Looks like text: no NUL bytes and valid UTF-8 (a cut multi-byte tail is forgiven).
fn looks_like_text(d: &[u8]) -> bool {
    if d.is_empty() || d.contains(&0) {
        return false;
    }
    match std::str::from_utf8(d) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none() && e.valid_up_to() + 4 > d.len(),
    }
}

/// The content-detected MIME type of a file.
pub fn detect_file(path: &Path) -> Option<String> {
    let data = head(path)?;
    if data.is_empty() {
        return Some("application/x-zerosize".into());
    }
    with_db(|db| db.detect(&data).map(String::from)).or_else(|| looks_like_text(&data).then(|| "text/plain".to_string()))
}

/// The type the file's name claims.
pub fn extension_mime(path: &Path) -> Option<String> {
    mime_guess::from_path(path).first().map(|m| m.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Content and name agree (or there is nothing to compare).
    Consistent,
    /// The name says one thing, the content another.
    Mismatch { by_name: String, by_content: String, executable: bool },
}

fn is_executable_type(m: &str) -> bool {
    matches!(m, "application/x-executable" | "application/x-sharedlib" | "application/x-pie-executable" | "application/x-mach-binary" | "application/x-msdownload" | "application/vnd.microsoft.portable-executable" | "application/x-dosexec")
}

pub struct Report {
    pub by_content: Option<String>,
    pub by_name: Option<String>,
    pub verdict: Verdict,
}

/// Compare what the name says with what the content is.
pub fn inspect(path: &Path) -> Report {
    let by_content = detect_file(path);
    let by_name = extension_mime(path);
    let verdict = match (&by_content, &by_name) {
        (Some(c), Some(n)) if n != "application/octet-stream" => {
            let compatible = c == n
                || with_db(|db| db.is_a(n, c) || db.is_a(c, n))
                || (c == "text/plain" && n.starts_with("text/"))
                || (c == "text/plain" && (n.contains("xml") || n.contains("json") || n.contains("javascript") || n.contains("x-")))
                || (c == "application/zip" && (n.contains("zip") || n.contains("opendocument") || n.contains("officedocument") || n.contains("epub") || n.contains("java-archive")))
                || (c == "application/gzip" && n.contains("gzip"));
            if compatible {
                Verdict::Consistent
            } else {
                Verdict::Mismatch { by_name: n.clone(), by_content: c.clone(), executable: is_executable_type(c) }
            }
        }
        _ => Verdict::Consistent,
    };
    Report { by_content, by_name, verdict }
}

/// A human label for a MIME type: "PNG image", else the subtype.
pub fn label(mime: &str) -> String {
    match mime {
        "image/png" => "PNG image".into(),
        "image/jpeg" => "JPEG image".into(),
        "image/gif" => "GIF image".into(),
        "application/pdf" => "PDF document".into(),
        "application/zip" => "ZIP archive".into(),
        "application/gzip" => "gzip archive".into(),
        "text/plain" => "plain text".into(),
        m if is_executable_type(m) => "executable program".into(),
        m => m.to_string(),
    }
}

impl Report {
    /// The warning to show beside the type, if any.
    pub fn warning(&self) -> Option<String> {
        match &self.verdict {
            Verdict::Consistent => None,
            Verdict::Mismatch { by_name, by_content, executable } => Some(if *executable {
                format!("Warning: this file is an executable program, but its name says {}", label(by_name))
            } else {
                format!("Warning: the name says {}, but the content is {}", label(by_name), label(by_content))
            }),
        }
    }
}

/// BL1919: the notice shown when the content type differs from the name: the line, and the detected type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MismatchNotice {
    pub text: String,
    pub detected: String,
}

/// BL1919: "Type differs from name" with the detected type, or None when content and name agree (or there is no name type).
pub fn mismatch_notice(path: &Path) -> Option<MismatchNotice> {
    match inspect(path).verdict {
        Verdict::Mismatch { by_name, by_content, .. } => Some(MismatchNotice {
            text: format!("Type differs from name: detected {} ({}), the name says {}", label(&by_content), by_content, label(&by_name)),
            detected: by_content,
        }),
        Verdict::Consistent => None,
    }
}

/// BL1919: the type whose handlers Open with lists before the person confirms the detected one: the name's, else the content's.
pub fn name_mime(path: &Path) -> String {
    let r = inspect(path);
    match (&r.by_name, &r.by_content) {
        (Some(n), _) if n != "application/octet-stream" => n.clone(),
        (_, Some(c)) => c.clone(),
        _ => "application/octet-stream".into(),
    }
}

/// The type to use when opening: the extension's when it is present and right, the content's when the extension is
/// missing, generic or wrong.
pub fn effective_mime(path: &Path) -> String {
    let r = inspect(path);
    match (&r.by_name, &r.by_content, &r.verdict) {
        (_, Some(c), Verdict::Mismatch { .. }) => c.clone(),
        (Some(n), _, _) if n != "application/octet-stream" => n.clone(),
        (_, Some(c), _) => c.clone(),
        (Some(n), None, _) => n.clone(),
        (None, None, _) => "application/octet-stream".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_with::apps_for_mime;

    fn png_bytes() -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&[0u8; 32]);
        v
    }
    fn elf_bytes() -> Vec<u8> {
        let mut v = b"\x7fELF\x02\x01\x01\0".to_vec();
        v.extend_from_slice(&[0u8; 8]);
        v.extend_from_slice(&[2, 0, 0x3e, 0]); // e_type = EXEC at offset 16
        v.extend_from_slice(&[0u8; 64]);
        v
    }

    fn fixture() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("photo.txt"), png_bytes()).unwrap();
        std::fs::write(d.path().join("report"), b"%PDF-1.7\n1 0 obj\n").unwrap();
        std::fs::write(d.path().join("holiday.jpg"), elf_bytes()).unwrap();
        std::fs::write(d.path().join("notes.txt"), "just text\n").unwrap();
        std::fs::write(d.path().join("real.png"), png_bytes()).unwrap();
        d
    }

    #[test]
    fn parses_the_system_database_format_and_matches_nested_rules() {
        let db = MagicDb::builtin();
        assert_eq!(db.detect(&png_bytes()), Some("image/png"));
        assert_eq!(db.detect(&elf_bytes()), Some("application/x-executable"));
        let mut so = elf_bytes();
        so[16] = 3;
        assert_eq!(db.detect(&so), Some("application/x-sharedlib"), "the masked child rule picks the ELF kind");
        assert_eq!(db.detect(b"#!/bin/sh\n"), Some("application/x-shellscript"));
        assert_eq!(db.detect(b"nothing special"), None);
        // the real database on this machine parses too and agrees on the basics
        let sys = MagicDb::system();
        assert_eq!(sys.detect(&png_bytes()), Some("image/png"));
        assert_eq!(sys.detect(b"%PDF-1.4 x"), Some("application/pdf"));
        assert!(sys.detect(&elf_bytes()).is_some_and(|m| m.contains("executable") || m.contains("sharedlib")));
        assert!(MagicDb::from_bytes(b"not a magic file").is_none());
    }

    #[test]
    fn detects_png_renamed_txt_extensionless_pdf_and_elf_named_jpg() {
        let d = fixture();
        let p = |n: &str| d.path().join(n);
        assert_eq!(detect_file(&p("photo.txt")).as_deref(), Some("image/png"));
        assert_eq!(detect_file(&p("report")).as_deref(), Some("application/pdf"));
        assert!(detect_file(&p("holiday.jpg")).unwrap().contains("executable"));
        assert_eq!(detect_file(&p("notes.txt")).as_deref(), Some("text/plain"));
        // mismatch flags
        let r = inspect(&p("photo.txt"));
        assert_eq!(r.verdict, Verdict::Mismatch { by_name: "text/plain".into(), by_content: "image/png".into(), executable: false });
        assert_eq!(r.warning().unwrap(), "Warning: the name says plain text, but the content is PNG image");
        let r = inspect(&p("holiday.jpg"));
        assert!(matches!(r.verdict, Verdict::Mismatch { executable: true, .. }));
        assert_eq!(r.warning().unwrap(), "Warning: this file is an executable program, but its name says JPEG image");
        assert_eq!(inspect(&p("report")).verdict, Verdict::Consistent, "no extension: nothing to contradict");
        assert_eq!(inspect(&p("real.png")).verdict, Verdict::Consistent);
        assert_eq!(inspect(&p("notes.txt")).verdict, Verdict::Consistent);
        // effective type for opening
        assert_eq!(effective_mime(&p("photo.txt")), "image/png");
        assert_eq!(effective_mime(&p("report")), "application/pdf");
        assert_eq!(effective_mime(&p("notes.txt")), "text/plain");
        assert_eq!(detect_file(d.path()), None, "folders have no content type");
    }

    #[test]
    fn office_documents_are_zip_by_content_without_a_false_alarm() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.docx");
        std::fs::write(&f, b"PK\x03\x04restofzip").unwrap();
        assert_eq!(detect_file(&f).as_deref(), Some("application/zip"));
        assert_eq!(inspect(&f).verdict, Verdict::Consistent);
    }

    /// Two fake applications: a text editor and an image viewer.
    fn apps_dir(root: &Path) {
        let a = root.join("applications");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("editor.desktop"), "[Desktop Entry]\nType=Application\nName=Editor\nExec=editor %f\nMimeType=text/plain;\n").unwrap();
        std::fs::write(a.join("viewer.desktop"), "[Desktop Entry]\nType=Application\nName=Viewer\nExec=viewer %f\nMimeType=image/png;image/jpeg;\n").unwrap();
        std::fs::write(a.join("pdfapp.desktop"), "[Desktop Entry]\nType=Application\nName=PDF Reader\nExec=pdf %f\nMimeType=application/pdf;\n").unwrap();
    }

    #[test]
    fn properties_show_detected_type_and_open_with_uses_it() {
        let d = fixture();
        let data = tempfile::tempdir().unwrap();
        apps_dir(data.path());
        crate::tenv::set_var("XDG_DATA_HOME", data.path());
        crate::tenv::set_var("XDG_DATA_DIRS", data.path());
        let mut model = crate::model::FileModel::new();
        model.navigate_to(d.path().to_str().unwrap());
        let names = |model: &crate::model::FileModel, file: &str| -> Vec<String> {
            model.apps_for_file(&d.path().join(file)).into_iter().map(|a| a.name).collect()
        };
        // PNG renamed .txt: BL1919: Open With starts with the editor (the name's handlers); the viewer (content) is listed only
        // after the person confirms the detected type (bl1919_tests)
        assert_eq!(names(&model, "photo.txt"), ["Editor"]);
        // extensionless PDF: the PDF reader
        assert_eq!(names(&model, "report"), ["PDF Reader"]);
        // an honest text file keeps the editor
        assert_eq!(names(&model, "notes.txt"), ["Editor"]);
        assert!(apps_for_mime("image/png").iter().any(|a| a.name == "Viewer"));
        // the Properties dialog rows show both types and the warning
        let i = model.entries().iter().position(|e| e.name == "photo.txt").unwrap();
        model.select_index(i);
        model.open_properties();
        let crate::dialogs::ActiveDialog::Properties(p) = model.active_dialog.as_ref().unwrap() else { panic!() };
        let rows = crate::view::properties_general_fields(p);
        let get = |k: &str| rows.iter().find(|r| r.0 == k).map(|r| r.1.clone());
        assert_eq!(get("DETECTED").as_deref(), Some("PNG image (image/png)"));
        assert!(get("WARNING").unwrap().contains("the name says plain text, but the content is PNG image"));
        // and the dialog paints them
        crate::controls::clear();
        let theme = sankasi_ui::theme::Theme::dark();
        let mut f = sankasi_toolkit::render::Renderer::new_scaled_f(900, 700, 1.0);
        f.clear(theme.bg);
        crate::view::draw_active_dialog(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), model.active_dialog.as_ref().unwrap(), 900, 700);
        // a consistent file shows the type but no warning
        model.close_dialog();
        let j = model.entries().iter().position(|e| e.name == "real.png").unwrap();
        model.select_index(j);
        model.open_properties();
        let crate::dialogs::ActiveDialog::Properties(p) = model.active_dialog.as_ref().unwrap() else { panic!() };
        assert!(crate::view::properties_general_fields(p).iter().all(|r| r.0 != "WARNING"));
    }
}
