//! BL1985: the local rule planner. A small grammar of requests (move, copy, delete, find, group by type or date) becomes an
//! [`OperationPlan`] with no model and no network. Text it cannot map is the named error `NoPlan`, and no plan.

use crate::{Backend, BackendError, BackendInput, Kind, OperationPlan, Overwrite, PlanGroup, SearchSpec};
use std::path::{Path, PathBuf};

pub struct RulePlanner {
    /// What `~` means.
    pub home: PathBuf,
}

fn no_plan(why: &str) -> BackendError {
    BackendError::new("NoPlan", why)
}

const FILLER: [&str; 8] = ["please", "can you", "could you", "would you", "i want to", "i'd like to", "go ahead and", "just"];

fn number_word(w: &str) -> Option<u32> {
    Some(match w {
        "a" | "an" | "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "twelve" => 12,
        w => w.parse().ok()?,
    })
}

fn unit_days(u: &str) -> Option<u32> {
    match u.trim_end_matches('s') {
        "day" => Some(1),
        "week" => Some(7),
        "month" => Some(30),
        "year" => Some(365),
        _ => None,
    }
}

fn size_bytes(n: f64, unit: &str) -> Option<u64> {
    let m: f64 = match unit.trim_end_matches('s') {
        "b" | "byte" => 1.0,
        "kb" | "k" | "kilobyte" => 1024.0,
        "mb" | "m" | "megabyte" => 1024.0 * 1024.0,
        "gb" | "g" | "gigabyte" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((n * m) as u64)
}

fn type_of(word: &str) -> Option<&'static str> {
    Some(match word.trim_end_matches('s') {
        "pdf" => "PDF",
        "image" | "photo" | "picture" => "Images",
        "video" | "movie" => "Video",
        "audio" | "music" | "song" => "Audio",
        "document" | "doc" => "Documents",
        "spreadsheet" => "Spreadsheets",
        "archive" | "zip" => "Archives",
        _ => return None,
    })
}

/// The folder a file of this name belongs in when grouped by type.
pub fn category_of(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "heic" | "tiff" => "Images",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "Video",
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" => "Audio",
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "epub" => "Documents",
        "xls" | "xlsx" | "ods" | "csv" => "Spreadsheets",
        "zip" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "7z" | "rar" => "Archives",
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "go" | "java" | "sh" | "toml" | "json" | "yaml" | "yml" | "html" | "css" => "Code",
        _ => "Other",
    }
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// "2026-11" for the month the file was last modified, or "Undated".
pub fn month_of(path: &Path) -> String {
    match std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
        Some(d) => {
            let (y, m, _) = civil_from_days((d.as_secs() / 86_400) as i64);
            format!("{y}-{m:02}")
        }
        None => "Undated".into(),
    }
}

impl RulePlanner {
    pub fn new(home: PathBuf) -> RulePlanner {
        RulePlanner { home }
    }

    pub fn from_env() -> RulePlanner {
        RulePlanner { home: std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/")) }
    }

    fn resolve_folder(&self, name: &str, location: &Path) -> PathBuf {
        let n = name.trim().trim_matches(|c| c == '"' || c == '\'').trim_end_matches('/');
        if let Some(rest) = n.strip_prefix("~/") {
            self.home.join(rest)
        } else if n == "~" {
            self.home.clone()
        } else if n.starts_with('/') {
            PathBuf::from(n)
        } else {
            let n = n.strip_prefix("the ").unwrap_or(n);
            let n = n.strip_prefix("folder ").unwrap_or(n);
            let n = n.strip_suffix(" folder").unwrap_or(n);
            location.join(n.trim())
        }
    }

    /// The files a request is about: files it names that are in the selection or the folder, else the selection.
    fn subject(&self, original: &str, input: &BackendInput) -> Result<Vec<PathBuf>, BackendError> {
        let mut named = Vec::new();
        for tok in original.split_whitespace() {
            let t = tok.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | '?' | '!')).trim_end_matches('.');
            if !t.contains('.') || t.starts_with('.') || t.ends_with('.') { continue; }
            if let Some(p) = input.selection.iter().find(|p| p.file_name().is_some_and(|n| n == t)) {
                named.push(p.clone());
            } else if input.location.join(t).exists() {
                named.push(input.location.join(t));
            }
        }
        if !named.is_empty() {
            return Ok(named);
        }
        if input.selection.is_empty() {
            return Err(no_plan("Select the files first, or name them in the request."));
        }
        Ok(input.selection.clone())
    }

    fn overwrite_of(low: &str) -> Overwrite {
        if low.contains("keep both") {
            Overwrite::KeepBoth
        } else if low.contains("replace") || low.contains("overwrite") {
            Overwrite::Replace
        } else {
            Overwrite::Skip
        }
    }

    fn folder_after<'a>(&self, original: &'a str, low: &str) -> Option<&'a str> {
        for sep in [" into ", " to ", " in "] {
            if let Some(i) = low.rfind(sep) {
                let rest = original[i + sep.len()..].trim().trim_end_matches(|c| c == '.' || c == '!' || c == '?');
                // a trailing policy phrase is not part of the folder name
                let cut = ["replace existing", "keep both", "overwrite"].iter().filter_map(|p| rest.to_lowercase().find(p)).min().unwrap_or(rest.len());
                let r = rest[..cut].trim().trim_end_matches(',').trim();
                let r = r.strip_suffix(" and").unwrap_or(r).trim();
                if !r.is_empty() {
                    return Some(r);
                }
            }
        }
        None
    }

    pub fn plan(&self, input: &BackendInput) -> Result<OperationPlan, BackendError> {
        let original = input.request.trim();
        let mut low = original.to_lowercase();
        for f in FILLER {
            if let Some(r) = low.strip_prefix(f) { low = r.trim_start().to_string(); }
        }
        let skip = original.len() - low.len().min(original.len());
        let original = &original[skip.min(original.len())..];
        let first = low.split_whitespace().next().unwrap_or("");
        let plan = |kind, sources: Vec<PathBuf>, target: Option<PathBuf>, overwrite, explanation: String| OperationPlan { id: String::new(), kind, sources, target, overwrite, required_rights: vec![], explanation, query: None, groups: vec![] };
        match first {
            "move" | "put" | "relocate" | "copy" | "duplicate" => {
                let kind = if matches!(first, "copy" | "duplicate") { Kind::Copy } else { Kind::Move };
                let verb = if kind == Kind::Copy { "Copy" } else { "Move" };
                let sources = self.subject(original, input)?;
                let Some(folder) = self.folder_after(original, &low) else { return Err(no_plan(&format!("Say where to {}: for example \"{} these to Archive\".", verb.to_lowercase(), verb.to_lowercase()))) };
                let target = self.resolve_folder(folder, &input.location);
                let n = sources.len();
                let ex = format!("{verb} {n} file{} to {}.", if n == 1 { "" } else { "s" }, target.display());
                Ok(plan(kind, sources, Some(target), Self::overwrite_of(&low), ex))
            }
            "delete" | "trash" | "remove" | "erase" => {
                let sources = self.subject(original, input)?;
                let n = sources.len();
                Ok(plan(Kind::Delete, sources, None, Overwrite::Skip, format!("Move {n} file{} to the Trash.", if n == 1 { "" } else { "s" })))
            }
            "find" | "search" | "show" | "look" => {
                let q = Self::search_of(&low);
                if q.keyword.is_empty() && q.type_label.is_none() && q.modified_days.is_none() && q.min_size.is_none() && q.max_size.is_none() {
                    return Err(no_plan("Say what to find: a word, a type, a date range or a size."));
                }
                let ex = Self::describe(&q);
                let mut p = plan(Kind::Find, vec![], None, Overwrite::Skip, ex);
                p.query = Some(q);
                Ok(p)
            }
            "group" | "organize" | "organise" | "sort" | "arrange" => {
                let by_type = low.contains("by type") || low.contains("by kind") || low.contains("by extension");
                let by_date = low.contains("by date") || low.contains("by month");
                if !by_type && !by_date {
                    return Err(no_plan("Say how to group them: by type or by date."));
                }
                let sources = self.subject(original, input)?;
                let mut groups: Vec<PlanGroup> = Vec::new();
                for s in &sources {
                    let name = if by_type { category_of(s).to_string() } else { month_of(s) };
                    let target = input.location.join(&name);
                    match groups.iter_mut().find(|g| g.target == target) {
                        Some(g) => g.sources.push(s.clone()),
                        None => groups.push(PlanGroup { target, sources: vec![s.clone()] }),
                    }
                }
                let ex = format!("Group {} files into {} folder{} by {}.", sources.len(), groups.len(), if groups.len() == 1 { "" } else { "s" }, if by_type { "type" } else { "date" });
                let mut p = plan(Kind::Group, sources, None, Overwrite::Skip, ex);
                p.groups = groups;
                Ok(p)
            }
            _ => Err(no_plan("Ask Sankasi can move, copy or delete the selected files, find files, or group them by type or date.")),
        }
    }

    fn search_of(low: &str) -> SearchSpec {
        let toks: Vec<&str> = low.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).collect();
        let mut q = SearchSpec::default();
        let mut kw: Vec<String> = Vec::new();
        let stop = ["find", "search", "show", "look", "me", "for", "all", "my", "the", "files", "file", "from", "in", "of", "that", "are", "is", "with", "a", "an", "than", "and", "modified", "within", "over", "past", "last"];
        let mut i = 1;
        while i < toks.len() {
            let t = toks[i];
            // "last two months", "past 7 days", "from the last week"
            if matches!(t, "last" | "past") {
                let n = toks.get(i + 1).and_then(|w| number_word(w));
                let u = toks.get(i + 2).and_then(|w| unit_days(w));
                if let (Some(n), Some(u)) = (n, u) { q.modified_days = Some(n * u); i += 3; continue; }
                if let Some(u) = toks.get(i + 1).and_then(|w| unit_days(w)) { q.modified_days = Some(u); i += 2; continue; }
            }
            if matches!(t, "larger" | "bigger" | "over" | "above" | "more" | "smaller" | "under" | "below" | "less") {
                let mut j = i + 1;
                if toks.get(j) == Some(&"than") { j += 1; }
                let n = toks.get(j).and_then(|w| w.parse::<f64>().ok());
                // "1mb" or "1 mb"
                let (n, unit, used) = match (n, toks.get(j)) {
                    (Some(n), _) => (Some(n), toks.get(j + 1).copied(), 2),
                    (None, Some(w)) => {
                        let split = w.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(w.len());
                        (w[..split].parse::<f64>().ok(), Some(&w[split..]), 1)
                    }
                    _ => (None, None, 0),
                };
                if let (Some(n), Some(unit)) = (n, unit) {
                    if let Some(u) = size_bytes(n, unit) {
                        if matches!(t, "larger" | "bigger" | "over" | "above" | "more") { q.min_size = Some(u); } else { q.max_size = Some(u); }
                        i = j + used;
                        continue;
                    }
                }
            }
            if let Some(ty) = type_of(t) { q.type_label = Some(ty.to_string()); i += 1; continue; }
            if !stop.contains(&t) {
                let w = if t.len() > 3 { t.trim_end_matches('s') } else { t };
                kw.push(w.to_string());
            }
            i += 1;
        }
        q.keyword = kw.join(" ");
        q
    }

    fn describe(q: &SearchSpec) -> String {
        let mut parts = vec![format!("Find {}", if q.keyword.is_empty() { "files".to_string() } else { q.keyword.clone() })];
        if let Some(t) = &q.type_label { parts.push(format!("type {t}")); }
        if let Some(d) = q.modified_days { parts.push(format!("modified in the last {d} days")); }
        if let Some(n) = q.min_size { parts.push(format!("larger than {n} bytes")); }
        if let Some(n) = q.max_size { parts.push(format!("smaller than {n} bytes")); }
        format!("{}.", parts.join(", "))
    }
}

impl Backend for RulePlanner {
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError> {
        let plan = self.plan(input)?;
        serde_json::to_string(&plan).map_err(|e| BackendError::new("BackendFailed", &e.to_string()))
    }
    fn cancel(&self, _id: &str) {}
}
