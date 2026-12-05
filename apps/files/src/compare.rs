//! BL1669: compare two files, read-only. Text files get a line diff in unified form with line numbers; binary files get
//! their sizes and an SHA-256 equality verdict. Text files over 5 MB are not diffed.
use std::path::Path;

pub const CAP: u64 = 5 * 1024 * 1024;
const CONTEXT: usize = 3;
/// Cells in the line-by-line table before the middle of the files is shown as one replaced block.
const MAX_CELLS: usize = 4_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: Kind,
    pub old_no: Option<usize>,
    pub new_no: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Text { hunks: Vec<Hunk>, identical: bool },
    Binary { size_a: u64, size_b: u64, sha_a: String, sha_b: String, equal: bool },
    /// A text file is over the cap: only the sizes and the checksum verdict are shown.
    TooLarge { message: String, equal: bool },
}

fn is_text(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8192)];
    !head.contains(&0) && std::str::from_utf8(head).is_ok() || (std::str::from_utf8(bytes).is_ok() && !head.contains(&0))
}

fn sha(p: &Path) -> std::io::Result<String> {
    let (c, n) = (std::sync::atomic::AtomicBool::new(false), std::sync::atomic::AtomicU64::new(0));
    Ok(crate::checksum::hash_file(p, crate::checksum::Algo::Sha256, &c, &n)?.unwrap_or_default())
}

pub fn compare_files(a: &Path, b: &Path) -> std::io::Result<Outcome> {
    let (la, lb) = (std::fs::metadata(a)?.len(), std::fs::metadata(b)?.len());
    if la > CAP || lb > CAP {
        let (sa, sb) = (sha(a)?, sha(b)?);
        return Ok(Outcome::TooLarge {
            message: format!("A file is larger than {} MB, so no line diff is shown. {}.", CAP / 1024 / 1024, if sa == sb { "The files are identical (same SHA-256)" } else { "The files are different (SHA-256 differs)" }),
            equal: sa == sb,
        });
    }
    let (da, db) = (std::fs::read(a)?, std::fs::read(b)?);
    if is_text(&da) && is_text(&db) {
        let (ta, tb) = (String::from_utf8_lossy(&da).to_string(), String::from_utf8_lossy(&db).to_string());
        let (xa, xb): (Vec<&str>, Vec<&str>) = (ta.lines().collect(), tb.lines().collect());
        let ops = diff_lines(&xa, &xb);
        let identical = ops.iter().all(|o| o.kind == Kind::Context);
        return Ok(Outcome::Text { hunks: hunks_of(ops), identical });
    }
    let (sha_a, sha_b) = (sha(a)?, sha(b)?);
    Ok(Outcome::Binary { size_a: la, size_b: lb, equal: sha_a == sha_b, sha_a, sha_b })
}

/// The whole diff as a flat list of lines (context lines included) with their numbers.
fn diff_lines(a: &[&str], b: &[&str]) -> Vec<DiffLine> {
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
        suf += 1;
    }
    let (ma, mb) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut out = Vec::new();
    for i in 0..pre {
        out.push(DiffLine { kind: Kind::Context, old_no: Some(i + 1), new_no: Some(i + 1), text: a[i].to_string() });
    }
    let (mut oi, mut ni) = (pre, pre);
    let push_del = |out: &mut Vec<DiffLine>, i: usize| out.push(DiffLine { kind: Kind::Removed, old_no: Some(i + 1), new_no: None, text: a[i].to_string() });
    let push_add = |out: &mut Vec<DiffLine>, j: usize| out.push(DiffLine { kind: Kind::Added, old_no: None, new_no: Some(j + 1), text: b[j].to_string() });
    if ma.len().saturating_mul(mb.len()) > MAX_CELLS {
        for i in 0..ma.len() { push_del(&mut out, pre + i); }
        for j in 0..mb.len() { push_add(&mut out, pre + j); }
    } else {
        // longest common subsequence of the differing middle
        let (n, m) = (ma.len(), mb.len());
        let mut t = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i * (m + 1) + j] = if ma[i] == mb[j] { t[(i + 1) * (m + 1) + j + 1] + 1 } else { t[(i + 1) * (m + 1) + j].max(t[i * (m + 1) + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && ma[i] == mb[j] {
                out.push(DiffLine { kind: Kind::Context, old_no: Some(oi + 1), new_no: Some(ni + 1), text: ma[i].to_string() });
                i += 1; j += 1; oi += 1; ni += 1;
            } else if j < m && (i == n || t[i * (m + 1) + j + 1] >= t[(i + 1) * (m + 1) + j]) {
                push_add(&mut out, ni);
                j += 1; ni += 1;
            } else {
                push_del(&mut out, oi);
                i += 1; oi += 1;
            }
        }
    }
    let (oa, ob) = (a.len() - suf, b.len() - suf);
    for k in 0..suf {
        out.push(DiffLine { kind: Kind::Context, old_no: Some(oa + k + 1), new_no: Some(ob + k + 1), text: a[oa + k].to_string() });
    }
    out
}

/// Group changes into hunks with three lines of context; changes closer than that share a hunk.
fn hunks_of(lines: Vec<DiffLine>) -> Vec<Hunk> {
    let changed: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.kind != Kind::Context).map(|(i, _)| i).collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &c in &changed {
        let (s, e) = (c.saturating_sub(CONTEXT), (c + CONTEXT + 1).min(lines.len()));
        match ranges.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => ranges.push((s, e)),
        }
    }
    ranges
        .into_iter()
        .map(|(s, e)| {
            let ls: Vec<DiffLine> = lines[s..e].to_vec();
            let old: Vec<_> = ls.iter().filter_map(|l| l.old_no).collect();
            let new: Vec<_> = ls.iter().filter_map(|l| l.new_no).collect();
            let header = format!("@@ -{},{} +{},{} @@", old.first().copied().unwrap_or(0), old.len(), new.first().copied().unwrap_or(0), new.len());
            Hunk { header, lines: ls }
        })
        .collect()
}

impl Outcome {
    /// The verdict line: equal or different, in words.
    pub fn verdict(&self) -> String {
        match self {
            Outcome::Text { identical: true, .. } => "The files are identical.".to_string(),
            Outcome::Text { hunks, .. } => format!("The files differ: {} change block{}.", hunks.len(), if hunks.len() == 1 { "" } else { "s" }),
            Outcome::Binary { equal: true, size_a, .. } => format!("Binary files are identical ({}, same SHA-256).", crate::view::format_size(*size_a)),
            Outcome::Binary { equal: false, size_a, size_b, .. } => format!("Binary files are different ({} and {}, SHA-256 differs).", crate::view::format_size(*size_a), crate::view::format_size(*size_b)),
            Outcome::TooLarge { message, .. } => message.clone(),
        }
    }
    /// The dialog text: verdict, then the unified diff with line numbers.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![self.verdict()];
        match self {
            Outcome::Text { hunks, .. } => {
                for h in hunks {
                    v.push(h.header.clone());
                    for l in &h.lines {
                        let sign = match l.kind { Kind::Context => ' ', Kind::Added => '+', Kind::Removed => '-' };
                        v.push(format!("{:>5} {:>5} {}{}", l.old_no.map(|n| n.to_string()).unwrap_or_default(), l.new_no.map(|n| n.to_string()).unwrap_or_default(), sign, l.text));
                    }
                }
            }
            Outcome::Binary { sha_a, sha_b, .. } => {
                v.push(format!("A: {sha_a}"));
                v.push(format!("B: {sha_b}"));
            }
            Outcome::TooLarge { .. } => {}
        }
        v
    }
}
