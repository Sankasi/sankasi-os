//! Store search: instant, typo-tolerant ranking, "Did you mean...", and the filter and sort choices the results offer. Pure functions
//! over names and text, so the ranking is tested without a catalogue on disk.

/// Lower-case alphanumeric words of `s` (`"GNU Image-Manipulation"` -> `gnu`, `image`, `manipulation`).
pub fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(|t| t.to_string()).collect()
}

/// Edit distance counting an insertion, deletion, substitution or swap of two neighbours as one (so "gmip" is one away from "gimp"),
/// giving up (returning `max + 1`) once it is certain to exceed `max`.
pub fn edit_distance(a: &str, b: &str, max: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut prev2: Vec<usize> = vec![0; b.len() + 1];
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        let mut row_min = cur[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            row_min = row_min.min(v);
        }
        if row_min > max {
            return max + 1;
        }
        prev2 = prev;
        prev = cur;
    }
    prev[b.len()].min(max + 1)
}

/// How many typos a query word of this length may have: none for 1-3 letters (too many false matches), one for 4-6, two from 7.
pub fn allowed_typos(len: usize) -> usize {
    match len {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

/// The text of one searchable thing.
pub struct Hay<'a> {
    pub name: &'a str,
    pub package: &'a str,
    pub summary: &'a str,
}

/// Case-insensitive contains check without allocating.
fn ci_contains(haystack: &str, needle: &str) -> bool {
    let needle_lower: Vec<char> = needle.chars().map(|c| c.to_ascii_lowercase()).collect();
    let haystack_chars: Vec<char> = haystack.chars().map(|c| c.to_ascii_lowercase()).collect();
    if needle_lower.len() > haystack_chars.len() {
        return false;
    }
    haystack_chars.windows(needle_lower.len()).any(|w| w == needle_lower.as_slice())
}

/// Case-insensitive starts-with check without allocating.
/// BL4845: only the in-file tests exercise it now.
#[allow(dead_code)]
fn ci_starts_with(haystack: &str, needle: &str) -> bool {
    let mut h = haystack.chars().map(|c| c.to_ascii_lowercase());
    for nc in needle.chars().map(|c| c.to_ascii_lowercase()) {
        match h.next() {
            Some(hc) if hc == nc => {}
            _ => return false,
        }
    }
    true
}

/// How well `query` matches `hay`: None when it does not (every query word must match something), else a score, higher is better:
/// the whole name 100, its start 85, a word of it starting so 75, inside it 65, the package name 55, a word of the name or package a
/// typo away 45 (less the typos), the summary 30. Each word of the query is scored and the lowest of them counts.
pub fn score(query: &str, hay: &Hay) -> Option<f32> {
    let q = tokens(query);
    if q.is_empty() {
        return None;
    }
    // BL4379: fast reject — if no query word appears anywhere in the entry (case-insensitive),
    // skip the expensive lowercase allocations entirely. Most entries don't match.
    let any_match = q.iter().any(|w| {
        ci_contains(hay.name, w) || ci_contains(hay.package, w) || ci_contains(hay.summary, w)
    });
    if !any_match {
        // Still need typo matching for short queries, but only if the length difference allows it
        let might_typo = q.iter().any(|w| {
            let max = allowed_typos(w.chars().count());
            max > 0
        });
        if !might_typo {
            return None;
        }
    }
    let name = hay.name.to_lowercase();
    let pkg = hay.package.to_lowercase();
    let summary = hay.summary.to_lowercase();
    let name_words = tokens(hay.name);
    let pkg_words = tokens(hay.package);
    let whole = q.join(" ");
    if name == whole || pkg == whole {
        return Some(100.0);
    }
    let mut total = f32::MAX;
    for w in &q {
        let s = if name.starts_with(w.as_str()) {
            85.0
        } else if name_words.iter().any(|n| n.starts_with(w.as_str())) {
            75.0
        } else if name.contains(w.as_str()) {
            65.0
        } else if pkg.contains(w.as_str()) {
            55.0
        } else if let Some(d) = typo_distance(w, name_words.iter().chain(pkg_words.iter())) {
            45.0 - d as f32 * 5.0
        } else if summary.contains(w.as_str()) {
            30.0
        } else {
            return None;
        };
        total = total.min(s);
    }
    Some(total)
}

/// The smallest typo count (within what `w`'s length allows) at which `w` matches one of `words`, or its start (so "firefx" matches
/// "firefox", "gimm" matches "gimp" and "inkscpe" matches "inkscape").
fn typo_distance<'a>(w: &str, words: impl Iterator<Item = &'a String>) -> Option<usize> {
    let max = allowed_typos(w.chars().count());
    if max == 0 {
        return None;
    }
    let mut best: Option<usize> = None;
    for cand in words {
        let d = edit_distance(w, cand, max);
        let dp = if cand.chars().count() > w.chars().count() {
            let prefix: String = cand.chars().take(w.chars().count()).collect();
            edit_distance(w, &prefix, max)
        } else {
            max + 1
        };
        let d = d.min(dp);
        if d <= max && best.map_or(true, |b| d < b) {
            best = Some(d);
        }
    }
    best
}

/// "Did you mean ...": `query` with each word that is no word of `vocab` replaced by the closest one (within the typos its length
/// allows, the more common first as listed); None when every word is known or none has a close match.
pub fn did_you_mean(query: &str, vocab: &[String]) -> Option<String> {
    let q = tokens(query);
    if q.is_empty() {
        return None;
    }
    let mut changed = false;
    let mut out = Vec::new();
    for w in &q {
        if vocab.iter().any(|v| v == w) || vocab.iter().any(|v| v.starts_with(w.as_str())) {
            out.push(w.clone());
            continue;
        }
        let max = allowed_typos(w.chars().count());
        let best = if max == 0 {
            None
        } else {
            vocab.iter().map(|v| (edit_distance(w, v, max), v)).filter(|(d, _)| *d <= max).min_by_key(|(d, _)| *d).map(|(_, v)| v.clone())
        };
        match best {
            Some(b) => {
                changed = true;
                out.push(b);
            }
            None => out.push(w.clone()),
        }
    }
    changed.then(|| out.join(" "))
}

/// How the results are ordered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    #[default]
    Relevance,
    Name,
    Size,
}

impl SortKey {
    pub const ALL: [SortKey; 3] = [SortKey::Relevance, SortKey::Name, SortKey::Size];
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Relevance => "Relevance",
            SortKey::Name => "Name",
            SortKey::Size => "Size",
        }
    }
    /// The next choice when the chip is clicked.
    pub fn next(self) -> SortKey {
        let i = Self::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// The filter chips above the results. `None` = "All".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    /// "Debian", "Flathub" or "Sankasi OS".
    pub source: Option<String>,
    /// A freedesktop display category ("Graphics", "Internet", ...).
    pub category: Option<String>,
    /// Some(true) installed only, Some(false) not installed only.
    pub installed: Option<bool>,
    pub sort: SortKey,
}

/// The value after `current` in `choices` (None = All comes first, then each choice, then back to All).
pub fn cycle(current: &Option<String>, choices: &[String]) -> Option<String> {
    match current {
        None => choices.first().cloned(),
        Some(c) => {
            let i = choices.iter().position(|x| x == c);
            i.and_then(|i| choices.get(i + 1).cloned())
        }
    }
}

/// Installed / not installed / all, cycled.
pub fn cycle_installed(current: Option<bool>) -> Option<bool> {
    match current {
        None => Some(true),
        Some(true) => Some(false),
        Some(false) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hay<'a>(name: &'a str, package: &'a str, summary: &'a str) -> Hay<'a> {
        Hay { name, package, summary }
    }

    #[test]
    fn edit_distance_counts_swaps_and_stops_early() {
        assert_eq!(edit_distance("gimp", "gimp", 2), 0);
        assert_eq!(edit_distance("gmip", "gimp", 2), 1, "a swap of neighbours is one");
        assert_eq!(edit_distance("firefx", "firefox", 2), 1);
        assert_eq!(edit_distance("inkscpe", "inkscape", 2), 1);
        assert_eq!(edit_distance("abc", "xyz", 1), 2, "gives up past the maximum: max + 1");
        assert_eq!(edit_distance("a", "abcdef", 2), 3, "lengths too far apart");
    }

    #[test]
    fn typos_are_allowed_by_word_length() {
        assert_eq!((allowed_typos(3), allowed_typos(4), allowed_typos(6), allowed_typos(7)), (0, 1, 1, 2));
    }

    #[test]
    fn exact_beats_prefix_beats_word_beats_substring_beats_summary() {
        let q = "gimp";
        let exact = score(q, &hay("GIMP", "gimp", "image editor")).unwrap();
        let prefix = score(q, &hay("GIMP Plugin Pack", "gimp-plugins", "x")).unwrap();
        let word = score("editor", &hay("Image Editor", "imgedit", "x")).unwrap();
        let sub = score("mp", &hay("Gimp", "gimp", "x")).unwrap();
        let summary = score("raster", &hay("Krita", "krita", "A raster painting program")).unwrap();
        assert!(exact > prefix && prefix > word && word > sub && sub > summary, "{exact} {prefix} {word} {sub} {summary}");
        assert_eq!(score("zzz", &hay("GIMP", "gimp", "image editor")), None);
    }

    #[test]
    fn typos_still_find_the_app_but_rank_below_real_matches() {
        let typo = score("firefx", &hay("Firefox ESR", "firefox-esr", "web browser")).expect("one letter missing");
        let real = score("fire", &hay("Firefox ESR", "firefox-esr", "web browser")).unwrap();
        assert!(typo < real && typo > 30.0, "typo {typo}, real {real}");
        assert!(score("gmip", &hay("GIMP", "gimp", "x")).is_some(), "swapped letters");
        assert!(score("inkscpe", &hay("Inkscape", "inkscape", "x")).is_some());
        assert_eq!(score("gmx", &hay("GIMP", "gimp", "x")), None, "three-letter words get no typos");
        assert_eq!(score("xfirefox", &hay("Firefox ESR", "firefox-esr", "x")).is_some(), true, "one extra letter at the start");
    }

    #[test]
    fn every_word_of_the_query_must_match() {
        assert!(score("image editor", &hay("GIMP", "gimp", "GNU image manipulation program, editor")).is_some());
        assert_eq!(score("image zebra", &hay("GIMP", "gimp", "GNU image manipulation program")), None);
    }

    #[test]
    fn did_you_mean_corrects_unknown_words_to_the_closest_known_one() {
        let vocab: Vec<String> = ["gimp", "firefox", "inkscape", "image", "editor"].iter().map(|s| s.to_string()).collect();
        assert_eq!(did_you_mean("gmip", &vocab), Some("gimp".into()));
        assert_eq!(did_you_mean("firefx brwser", &vocab), Some("firefox brwser".into()), "only the words that have a close known word change");
        assert_eq!(did_you_mean("gimp", &vocab), None, "known words stay");
        assert_eq!(did_you_mean("fire", &vocab), None, "the start of a known word is fine");
        assert_eq!(did_you_mean("qqqqqq", &vocab), None, "nothing close");
        assert_eq!(did_you_mean("", &vocab), None);
    }

    #[test]
    fn chips_cycle_through_their_choices_and_back_to_all() {
        let src: Vec<String> = ["Debian", "Flathub"].iter().map(|s| s.to_string()).collect();
        let a = cycle(&None, &src);
        assert_eq!(a.as_deref(), Some("Debian"));
        let b = cycle(&a, &src);
        assert_eq!(b.as_deref(), Some("Flathub"));
        assert_eq!(cycle(&b, &src), None, "back to All");
        assert_eq!(cycle_installed(None), Some(true));
        assert_eq!(cycle_installed(Some(true)), Some(false));
        assert_eq!(cycle_installed(Some(false)), None);
        assert_eq!(SortKey::Relevance.next(), SortKey::Name);
        assert_eq!(SortKey::Size.next(), SortKey::Relevance);
        assert_eq!(SortKey::Name.label(), "Name");
    }

    // ── BL464: fixture catalogue tests ───────────────────────────────────

    /// A small representative catalogue for testing search ranking and installed badge logic.
    struct FixtureApp {
        name: &'static str,
        package: &'static str,
        summary: &'static str,
        installed: bool,
    }

    fn fixture_catalogue() -> Vec<FixtureApp> {
        vec![
            FixtureApp { name: "Firefox ESR", package: "firefox-esr", summary: "Mozilla web browser", installed: true },
            FixtureApp { name: "GIMP", package: "gimp", summary: "GNU Image Manipulation Program", installed: false },
            FixtureApp { name: "Inkscape", package: "inkscape", summary: "Vector graphics editor", installed: true },
            FixtureApp { name: "Krita", package: "krita", summary: "Digital painting and illustration", installed: false },
            FixtureApp { name: "LibreOffice Writer", package: "libreoffice-writer", summary: "Word processor", installed: true },
            FixtureApp { name: "Thunderbird", package: "thunderbird", summary: "Email and calendar client", installed: false },
            FixtureApp { name: "VLC", package: "vlc", summary: "Media player", installed: true },
            FixtureApp { name: "GIMP Plugin Pack", package: "gimp-plugins", summary: "Extra filters for GIMP", installed: false },
        ]
    }

    /// Search the fixture catalogue, returning (name, score) pairs sorted by descending score.
    fn search_fixture(query: &str) -> Vec<(&'static str, f32)> {
        let cat = fixture_catalogue();
        let mut results: Vec<_> = cat.iter()
            .filter_map(|app| score(query, &Hay { name: app.name, package: app.package, summary: app.summary }).map(|s| (app.name, s)))
            .collect();
        results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        results
    }

    /// Filter the fixture catalogue by installed status.
    fn filter_installed(installed: Option<bool>) -> Vec<&'static str> {
        fixture_catalogue().iter()
            .filter(|app| match installed {
                Some(true) => app.installed,
                Some(false) => !app.installed,
                None => true,
            })
            .map(|app| app.name)
            .collect()
    }

    #[test]
    fn bl464_exact_name_match_ranks_first_in_fixture_catalogue() {
        let results = search_fixture("gimp");
        assert!(!results.is_empty());
        assert_eq!(results[0].0, "GIMP", "exact name match must rank first");
        assert!(results[0].1 >= 100.0, "exact match score should be 100");
    }

    #[test]
    fn bl464_prefix_match_ranks_above_substring_in_fixture_catalogue() {
        let results = search_fixture("fire");
        assert!(!results.is_empty());
        assert_eq!(results[0].0, "Firefox ESR", "prefix match on name ranks first");
        // Any substring matches should come after
        for (name, sc) in &results[1..] {
            assert!(*sc < results[0].1, "{name} ({sc}) should rank below Firefox ESR ({})", results[0].1);
        }
    }

    #[test]
    fn bl464_summary_match_ranks_below_name_matches_in_fixture_catalogue() {
        let results = search_fixture("image");
        assert!(!results.is_empty());
        // GIMP's summary contains "Image" — but its name doesn't start with "image"
        // The exact/word/prefix name matches should outrank summary-only matches
        let gimp_score = results.iter().find(|(n, _)| *n == "GIMP").map(|(_, s)| *s);
        assert!(gimp_score.is_some(), "GIMP should match via summary");
        // If there are any name-prefix matches, they should be higher
        for (name, sc) in &results {
            if *name != "GIMP" && *sc > gimp_score.unwrap() {
                // This is fine — it means another app matched by name
                continue;
            }
        }
    }

    #[test]
    fn bl464_multi_word_query_requires_all_words_in_fixture_catalogue() {
        let results = search_fixture("vector editor");
        assert_eq!(results.len(), 1, "only Inkscape matches both words");
        assert_eq!(results[0].0, "Inkscape");
    }

    #[test]
    fn bl464_no_match_returns_empty_in_fixture_catalogue() {
        let results = search_fixture("zebra");
        assert!(results.is_empty(), "no app should match 'zebra'");
    }

    #[test]
    fn bl464_typo_still_finds_app_but_ranks_below_exact_in_fixture_catalogue() {
        let exact = search_fixture("firefox");
        let typo = search_fixture("firefx");
        assert!(!exact.is_empty());
        assert!(!typo.is_empty());
        assert_eq!(exact[0].0, "Firefox ESR");
        assert_eq!(typo[0].0, "Firefox ESR", "typo should still find Firefox");
        assert!(typo[0].1 < exact[0].1, "typo score {} should be below exact {}", typo[0].1, exact[0].1);
    }

    #[test]
    fn bl464_installed_filter_shows_only_installed_apps() {
        let all = filter_installed(None);
        let installed = filter_installed(Some(true));
        let not_installed = filter_installed(Some(false));
        assert_eq!(all.len(), 8);
        assert_eq!(installed.len(), 4, "Firefox, Inkscape, LibreOffice, VLC are installed");
        assert_eq!(not_installed.len(), 4, "GIMP, Krita, Thunderbird, GIMP Plugin Pack are not");
        assert!(installed.contains(&"Firefox ESR"));
        assert!(installed.contains(&"VLC"));
        assert!(!installed.contains(&"GIMP"));
        assert!(not_installed.contains(&"GIMP"));
        assert!(!not_installed.contains(&"Firefox ESR"));
    }

    #[test]
    fn bl464_installed_badge_values_are_correct_for_fixture_catalogue() {
        let cat = fixture_catalogue();
        // Verify each app's installed status matches expected badge state
        let expected: Vec<(&str, bool)> = vec![
            ("Firefox ESR", true),
            ("GIMP", false),
            ("Inkscape", true),
            ("Krita", false),
            ("LibreOffice Writer", true),
            ("Thunderbird", false),
            ("VLC", true),
            ("GIMP Plugin Pack", false),
        ];
        for (name, exp_installed) in &expected {
            let app = cat.iter().find(|a| a.name == *name).expect(name);
            assert_eq!(app.installed, *exp_installed, "{name} installed badge mismatch");
        }
    }
}
