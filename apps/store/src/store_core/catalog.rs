//! In-memory app catalog with search and category filtering.
//!
//! The catalog is built once from AppStream metadata at startup and queried by the UI.
//! All methods are synchronous — no async needed for read-only queries.

use super::appstream::AppInfo;

/// BL424: map a raw AppStream/freedesktop category name to one of the 8
/// user-friendly display categories used in the Store UI. Returns None for
/// categories that don't map to any display group (e.g. "GTK", "Qt", "X-GNOME-*").
pub(crate) fn map_to_freedesktop_category(raw: &str) -> Option<&'static str> {
    // BL4845: categories intentionally appear in several groups (e.g. "Music" in
    // Audio & Video and Education); the first arm wins, as before.
    #[allow(unreachable_patterns)]
    match raw {
        // Audio & Video
        "Audio" | "Video" | "AudioVideo" | "Midi" | "Mixer" | "Sequencer"
        | "Tuner" | "TV" | "Player" | "Recorder" | "DiscBurning"
        | "Music" => Some("Audio & Video"),

        // Development
        "Development" | "Building" | "Database" | "Debugger" | "GUIDesigner"
        | "IDE" | "Profiling" | "ProjectManagement" | "RevisionControl"
        | "Translation" => Some("Development"),

        // Education
        "Education" | "Art" | "Astronomy" | "Biology" | "Chemistry"
        | "ComputerScience" | "Construction" | "DataVisualization"
        | "Economy" | "Electricity" | "Geography" | "Geology" | "Geoscience"
        | "History" | "Humanities" | "ImageProcessing" | "Languages"
        | "Literature" | "Maps" | "Math" | "MedicalSoftware"
        | "NumericalAnalysis" | "ParallelComputing" | "Physics"
        | "Robotics" | "Spirituality" | "Sports" => Some("Education"),

        // Games
        "Game" | "Games" | "ActionGame" | "AdventureGame" | "ArcadeGame"
        | "BoardGame" | "BlocksGame" | "CardGame" | "Emulator"
        | "KidsGame" | "LogicGame" | "RolePlaying" | "Shooter"
        | "Simulation" | "SportsGame" | "StrategyGame" => Some("Games"),

        // Graphics
        "Graphics" | "2DGraphics" | "3DGraphics" | "OCR" | "Photography"
        | "Publishing" | "RasterGraphics" | "Scanning" | "VectorGraphics"
        | "Viewer" => Some("Graphics"),

        // Internet / Network
        "Network" | "Chat" | "Dialup" | "Email" | "Feed" | "FileTransfer"
        | "HamRadio" | "InstantMessaging" | "IRCClient" | "News"
        | "P2P" | "RemoteAccess" | "Telephony" | "VideoConference"
        | "WebBrowser" => Some("Internet"),

        // Office
        "Office" | "Calendar" | "Chart" | "ContactManagement"
        | "Dictionary" | "Finance" | "FlowChart" | "PDA"
        | "Presentation"
        | "Spreadsheet" | "WordProcessor" => Some("Office"),

        // Science (the ids it shares with Education above are already matched there)
        "Science" | "ArtificialIntelligence" => Some("Science"),

        // System
        "System" | "FileManager" | "Filesystem"
        | "FileTools" | "Monitor" | "Security" | "TerminalEmulator"
        | "Accessibility" => Some("System"),

        // Utilities
        "Utility" | "Archiving" | "Calculator" | "Clock" | "Compression"
        | "ConsoleOnly" | "Core" | "DesktopSettings" | "Documentation"
        | "Electronics" | "Engineering"
        | "Printing" | "TextEditor" | "TextTools" => Some("Utilities"),

        _ => None,
    }
}

/// BL2411: the label every screen shows for a canonical display category (the key the sidebar, the category cards and the filter use:
/// "Development", "System", ...): the same name `human_category` gives that category's raw ids, so "Development Tools" reads alike in
/// the sidebar, the category cards and the browse cards. The canonical name stays the internal filter key.
pub fn category_label(canonical: &str) -> String {
    match canonical {
        "Development" => "Development Tools".into(),
        other => other.into(),
    }
}

/// A person-readable name for a raw AppStream/freedesktop category id (BL2411, a lookup table: "AudioVideo" is "Audio & Video",
/// "Development" is "Development Tools"). Ids with no entry are split at their capitals ("TerminalEmulator" is "Terminal Emulator"),
/// never shown as run-together ids (BL1714).
pub fn human_category(raw: &str) -> String {
    match raw {
        "AudioVideo" => "Audio & Video".into(),
        "Audio" => "Audio".into(),
        "Video" => "Video".into(),
        "Game" | "Games" => "Games".into(),
        "Network" => "Internet".into(),
        "WebBrowser" => "Web Browser".into(),
        "Utility" => "Utilities".into(),
        "Development" => "Development Tools".into(),
        "Education" | "Graphics" | "Office" | "Science" | "Settings" | "System" => raw.into(),
        _ => {
            let mut out = String::new();
            for (i, c) in raw.chars().enumerate() {
                if i > 0 && c.is_uppercase() && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push(c);
            }
            out
        }
    }
}

/// BL4402: the system's own pieces — the greeter, the installer and the shell components — are implementation, not
/// apps to discover. They stay out of the default Essentials row and show only in the explicit advanced system view.
const SYSTEM_INTERNAL_PACKAGES: &[&str] = &[
    "sankasi-greeter",
    "sankasi-greeter-session",
    "sankasi-installer",
    "sankasi-compositor",
    "sankasi-shell",
    "sankasi-session",
    "sankasi-top-bar",
    "sankasi-launcher",
    "sankasi-polkit-agent",
    "sankasi-hub",
];

/// Metapackages and system components (dependency bundles, task packages, debug symbols, transitional packages) are not
/// apps to pick from the default Essentials row; they show under Advanced (BL1714). BL4402 extends this to the
/// greeter, the installer and the other system-internal packages, so discovery features user applications.
pub fn is_system_component(app: &AppInfo) -> bool {
    let pkg = app.package_name.to_lowercase();
    let summary = app.summary.to_lowercase();
    pkg.starts_with("task-")
        || pkg.ends_with("-meta")
        || pkg.ends_with("-metapackage")
        || pkg.ends_with("-dbgsym")
        || pkg.ends_with("-dbg")
        || SYSTEM_INTERNAL_PACKAGES.contains(&pkg.as_str())
        || summary.contains("metapackage")
        || summary.contains("meta-package")
        || summary.contains("transitional")
        || summary.contains("dummy package")
        || summary.contains("greeter")
        || summary.contains("display manager")
}

/// Main categories identify an app's groups. Shared additional categories such
/// as Emulator or ProjectManagement must not invent another group when a main
/// category is supplied. Older metadata with only additional categories keeps
/// the existing fallback mapping.
fn display_categories(app: &AppInfo) -> std::collections::HashSet<&'static str> {
    let main: std::collections::HashSet<_> = app.categories.iter()
        .filter(|raw| matches!(raw.as_str(),
            "AudioVideo" | "Audio" | "Video" | "Development" | "Education"
            | "Game" | "Games" | "Graphics" | "Network" | "Office" | "Science"
            | "System" | "Utility"))
        .filter_map(|raw| map_to_freedesktop_category(raw))
        .collect();
    if !main.is_empty() {
        return main;
    }
    app.categories.iter().filter_map(|raw| map_to_freedesktop_category(raw)).collect()
}

/// The full set of apps available from configured repositories, plus installed state.
pub struct Catalog {
    /// All apps loaded from AppStream metadata.
    apps: Vec<AppInfo>,
    /// Immutable identity of this metadata snapshot (equal counts can contain different apps).
    revision: usize,
    /// Indexes of `apps` in case-insensitive name order, sorted once (Discover asks for this order on every frame).
    by_name: Vec<usize>,
    /// BL4379: trigram index over lowercased name+summary+package_name for sub-50 ms search.
    /// Maps each 3-char trigram to the set of app indices containing it.
    trigram_index: std::collections::HashMap<[u8; 3], Vec<usize>>,
    /// Pre-lowercased searchable text per app (name + " " + summary + " " + package_name),
    /// built once at construction so search never allocates per query.
    searchable_text: Vec<String>,
    /// BL4379: pre-lowercased name, summary and package_name per app for scoring without allocation.
    lower_names: Vec<String>,
    lower_summaries: Vec<String>,
    lower_pkgnames: Vec<String>,
    /// BL9010 (BL5161 vs BL4886/BL5057/BL5089): the entries the same-name merge folded into another card (the other edition of an app from
    /// another repository). The card stays one; its other editions stay reachable (the app page's edition comparison, the search card's pill).
    twins: Vec<AppInfo>,
    /// BL9026: the lower-case words of each app's name and package, for the typo candidate pass (a query a swap or a letter away from a name).
    words: Vec<Vec<String>>,
}

/// Filters applied to a catalog query.
#[derive(Clone, Debug, Default)]
pub struct SearchFilter {
    /// Free-text search matched against name, summary and package_name (case-insensitive).
    pub query: String,
    /// If set, only return apps whose categories contain this value.
    pub category: Option<String>,
    /// If true, only return apps that are currently installed.
    pub installed_only: bool,
    /// Set of installed package names (provided externally so the catalog stays sync-free).
    pub installed_set: std::collections::HashSet<String>,
    /// BL166: if set, only return apps from this source (Deb or Flatpak).
    pub source: Option<crate::store_core::AppSource>,
}

impl Catalog {
    /// Build a catalog from parsed AppStream entries.
    /// BL5161: apps with the same `id` from different repositories are merged
    /// into one entry; their origins are collected in `sources` so the UI can
    /// show a source picker. Category counts then reflect unique apps, not
    /// duplicate entries.
    pub fn new(raw_apps: Vec<AppInfo>) -> Self {
        // Deduplicate by id: first occurrence wins, later ones merge their origin.
        let mut apps: Vec<AppInfo> = Vec::with_capacity(raw_apps.len());
        let mut id_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for mut app in raw_apps {
            if app.id.is_empty() {
                apps.push(app);
                continue;
            }
            if let Some(&idx) = id_index.get(&app.id) {
                let origin = app.origin.clone();
                if !origin.is_empty() && !apps[idx].sources.contains(&origin) {
                    apps[idx].sources.push(origin);
                }
                let first_origin = apps[idx].origin.clone();
                if !first_origin.is_empty() && !apps[idx].sources.contains(&first_origin) {
                    apps[idx].sources.insert(0, first_origin);
                }
            } else {
                let idx = apps.len();
                id_index.insert(app.id.clone(), idx);
                if !app.origin.is_empty() {
                    app.sources = vec![app.origin.clone()];
                }
                apps.push(app);
            }
        }
        let twins: Vec<AppInfo>;
        // BL5161 loop45: second pass — merge by normalized display name so apps
        // with the same name but different ids (e.g. Debian "abiword" vs Flathub
        // "org.abiword.AbiWord") share one entry with all origins in `sources`.
        {
            let norm = |a: &AppInfo| -> String {
                a.name.to_lowercase().split('(').next().unwrap_or("").trim().to_string()
            };
            let rank = |a: &AppInfo| -> u8 {
                match a.origin.as_str() {
                    "sankasi-main" => 0,
                    o if o == "flatpak" || o.to_lowercase().contains("flathub") => 1,
                    _ => 2,
                }
            };
            let mut name_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            let mut merged: Vec<AppInfo> = Vec::with_capacity(apps.len());
            let mut dropped: Vec<AppInfo> = Vec::new();
            for app in apps {
                let k = norm(&app);
                if k.is_empty() {
                    merged.push(app);
                    continue;
                }
                if let Some(&idx) = name_index.get(&k) {
                    // Merge sources from this duplicate into the kept entry.
                    for s in &app.sources {
                        if !merged[idx].sources.contains(s) {
                            merged[idx].sources.push(s.clone());
                        }
                    }
                    if !app.origin.is_empty() && !merged[idx].sources.contains(&app.origin) {
                        merged[idx].sources.push(app.origin.clone());
                    }
                    // Ensure the kept entry's own origin is listed.
                    let kept_origin = merged[idx].origin.clone();
                    if !kept_origin.is_empty() && !merged[idx].sources.contains(&kept_origin) {
                        merged[idx].sources.insert(0, kept_origin);
                    }
                    // Replace with higher-ranked entry if needed, preserving merged sources.
                    if rank(&app) < rank(&merged[idx]) {
                        let saved_sources = merged[idx].sources.clone();
                        let replaced = std::mem::replace(&mut merged[idx], app);
                        dropped.push(replaced);
                        for s in &saved_sources {
                            if !merged[idx].sources.contains(s) {
                                merged[idx].sources.push(s.clone());
                            }
                        }
                    } else {
                        dropped.push(app);
                    }
                } else {
                    let idx = merged.len();
                    name_index.insert(k, idx);
                    merged.push(app);
                }
            }
            apps = merged;
            twins = dropped;
        }
        let mut by_name: Vec<usize> = (0..apps.len()).collect();
        by_name.sort_by_cached_key(|&i| apps[i].name.to_lowercase());
        static NEXT_REVISION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
        let revision = NEXT_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // BL4379: build trigram index and pre-lowercased searchable text once at construction
        // so search never allocates per query and runs in sub-50 ms over 5,000 entries.
        let mut searchable_text: Vec<String> = Vec::with_capacity(apps.len());
        let mut lower_names: Vec<String> = Vec::with_capacity(apps.len());
        let mut lower_summaries: Vec<String> = Vec::with_capacity(apps.len());
        let mut lower_pkgnames: Vec<String> = Vec::with_capacity(apps.len());
        let mut words: Vec<Vec<String>> = Vec::with_capacity(apps.len());
        let mut trigram_index: std::collections::HashMap<[u8; 3], Vec<usize>> = std::collections::HashMap::new();
        for (i, app) in apps.iter().enumerate() {
            let ln = app.name.to_lowercase();
            let ls = app.summary.to_lowercase();
            let lp = app.package_name.to_lowercase();
            let text = format!("{} {} {}", ln, ls, lp);
            let bytes = text.as_bytes();
            // BL4493: track which trigrams we've already recorded for this app to avoid
            // duplicate entries. Without deduplication, a trigram appearing N times in the
            // text produces N copies of the same app index, inflating the hit count during
            // query beyond n_trigrams and causing all candidates to be rejected.
            let mut seen: std::collections::HashSet<[u8; 3]> = std::collections::HashSet::new();
            for w in bytes.windows(3) {
                let tri = [w[0], w[1], w[2]];
                if seen.insert(tri) {
                    trigram_index.entry(tri).or_default().push(i);
                }
            }
            searchable_text.push(text);
            lower_names.push(ln);
            lower_summaries.push(ls);
            lower_pkgnames.push(lp);
            let mut ws = crate::search::tokens(&app.name);
            ws.extend(crate::search::tokens(&app.package_name));
            ws.sort();
            ws.dedup();
            words.push(ws);
        }
        Self { apps, by_name, revision, trigram_index, searchable_text, lower_names, lower_summaries, lower_pkgnames, twins, words }
    }

    /// Identifies this immutable snapshot for derived search caches.
    pub fn revision(&self) -> usize {
        self.revision
    }

    /// Total number of apps in the catalog.
    pub fn len(&self) -> usize {
        self.apps.len()
    }

    /// Whether the catalog is empty.
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }

    /// Return all unique categories across the catalog, sorted alphabetically.
    pub fn categories(&self) -> Vec<String> {
        let mut cats: Vec<String> = self
            .apps
            .iter()
            .flat_map(|a| a.categories.iter().cloned())
            .collect();
        cats.sort();
        cats.dedup();
        cats
    }

    /// Return each category with the number of apps that belong to it,
    /// sorted alphabetically by category name. An app that belongs to
    /// multiple categories is counted once per category.
    pub fn category_counts(&self) -> Vec<(String, usize)> {
        use std::collections::BTreeMap;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for app in &self.apps {
            for cat in app.categories.iter() {
                *counts.entry(cat.clone()).or_insert(0) += 1;
            }
        }
        counts.into_iter().collect()
    }

    /// BL424: return counts for the supported freedesktop.org menu categories,
    /// mapping raw AppStream categories to user-friendly display names.
    /// Each app is counted at most once per display category even if it
    /// matches multiple raw subcategories within that group.
    /// Categories with zero apps are omitted from the result.
    pub fn freedesktop_category_counts(&self) -> Vec<(String, usize)> {
        use std::collections::BTreeMap;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for app in &self.apps {
            for display in display_categories(app) {
                *counts.entry(display.to_string()).or_insert(0) += 1;
            }
        }
        // Return in the canonical order defined by FREEDSKTOP_CATEGORIES
        let canonical_order = [
            "Audio & Video",
            "Development",
            "Education",
            "Games",
            "Graphics",
            "Internet",
            "Office",
            "Science",
            "System",
            "Utilities",
        ];
        let mut result = Vec::new();
        for name in &canonical_order {
            if let Some(&count) = counts.get(*name) {
                if count > 0 {
                    result.push((name.to_string(), count));
                }
            }
        }
        // Append any remaining categories not in canonical order (sorted)
        let mut extras: Vec<_> = counts
            .into_iter()
            .filter(|(name, count)| {
                *count > 0 && !canonical_order.contains(&name.as_str())
            })
            .collect();
        extras.sort_by(|a, b| a.0.cmp(&b.0));
        result.extend(extras);
        result
    }

    /// AS2: the apps in a display category (the sidebar's names: "Graphics", "Internet", ...), by name.
    pub fn in_display_category(&self, display: &str) -> Vec<&AppInfo> {
        self.by_name
            .iter()
            .map(|&i| &self.apps[i])
            .filter(|a| display_categories(a).contains(display))
            .collect()
    }

    /// BL9010: the entries folded into another card by the same-name merge (the other editions).
    pub fn twins(&self) -> &[AppInfo] {
        &self.twins
    }

    /// BL9010: every app and every folded twin (the editions of an app are told apart from all of them).
    pub fn all_with_twins(&self) -> impl Iterator<Item = &AppInfo> {
        self.apps.iter().chain(self.twins.iter())
    }

    /// AS1: every app, by name (case-insensitive).
    pub fn all_by_name(&self) -> Vec<&AppInfo> {
        self.by_name.iter().map(|&i| &self.apps[i]).collect()
    }

    /// BL424: return the curated list of featured apps (by package name).
    /// These are well-known, high-quality applications shown in a featured
    /// row on the Categories tab. Apps not present in the catalog are skipped.
    pub fn featured_apps(&self) -> Vec<&AppInfo> {
        const FEATURED_PACKAGES: &[&str] = &[
            "firefox-esr",
            "firefox",
            "gimp",
            "libreoffice",
            "vlc",
            "inkscape",
            "blender",
            "thunderbird",
            "code",
            "kdenlive",
            "audacity",
            "obs-studio",
            "godot3",
            "krita",
            "darktable",
        ];
        FEATURED_PACKAGES
            .iter()
            .filter_map(|pkg| self.find_by_package(pkg))
            .collect()
    }

    /// Query the catalog with the given filter. Returns matching apps in relevance order
    /// (exact name match first, then prefix match, then substring match).
    pub fn search(&self, filter: &SearchFilter) -> Vec<&AppInfo> {
        let q = filter.query.to_lowercase();
        // BL4379: use the trigram index for text matching instead of linear scan
        // with per-entry to_lowercase() allocations. For queries >= 3 chars, count
        // trigram hits per app index; only apps hitting all trigrams are candidates.
        // This avoids O(n*m) retain+contains intersection.
        let n_trigrams = if q.len() >= 3 { q.len() - 2 } else { 0 };
        let candidate_counts: Option<Vec<u32>> = if n_trigrams > 0 {
            let mut counts = vec![0u32; self.apps.len()];
            for tri in q.as_bytes().windows(3) {
                if let Some(idxs) = self.trigram_index.get(&[tri[0], tri[1], tri[2]]) {
                    for &i in idxs {
                        counts[i] += 1;
                    }
                }
            }
            Some(counts)
        } else {
            None
        };

        // Collect results into score buckets (scores 0..=5) to avoid sorting.
        let mut buckets: [Vec<&AppInfo>; 6] = Default::default();
        let limit = 200; // UI never shows more than ~100 results; cap scoring work.
        let mut total = 0usize;

        match candidate_counts {
            Some(ref counts) => {
                // BL4493: three-pass search — strict trigram, relaxed trigram (typo tolerance),
                // then linear substring fallback. Each pass uses the same filter/score logic
                // inlined to avoid borrow-checker conflicts with the counts reference.
                // Pass 1: strict — require all N trigrams to match.
                for (i, &hit_count) in counts.iter().enumerate() {
                    if hit_count as usize != n_trigrams { continue; }
                    if total >= limit { break; }
                    let app = &self.apps[i];
                    if let Some(ref cat) = filter.category {
                        if !app.categories.iter().any(|c| c == cat) { continue; }
                    }
                    if filter.installed_only && !filter.installed_set.contains(&app.package_name) { continue; }
                    if let Some(ref src) = filter.source {
                        if app.source != *src { continue; }
                    }
                    if !self.searchable_text[i].contains(&q) { continue; }
                    let name_lower = &self.lower_names[i];
                    let pkg_lower = &self.lower_pkgnames[i];
                    let summary_lower = &self.lower_summaries[i];
                    let score: usize = if name_lower == &q { 0 }
                        else if name_lower.starts_with(&q) { 1 }
                        else if name_lower.contains(&q) { 2 }
                        else if pkg_lower.contains(&q) { 3 }
                        else if summary_lower.contains(&q) { 4 }
                        else { 5 };
                    buckets[score].push(app);
                    total += 1;
                }
                let strict_total = total;
                // Pass 2: BL4493 typo tolerance — if strict pass found nothing and query has
                // >= 4 chars (so N-1 >= 3 trigrams remain meaningful), relax to N-1 trigram
                // matches. This tolerates one missing or swapped letter. No substring check
                // here: a typo means the query won't appear verbatim in searchable_text.
                if total == 0 && n_trigrams >= 3 {
                    let relaxed = n_trigrams - 1;
                    for (i, &hit_count) in counts.iter().enumerate() {
                        if (hit_count as usize) < relaxed { continue; }
                        if total >= limit { break; }
                        let app = &self.apps[i];
                        if let Some(ref cat) = filter.category {
                            if !app.categories.iter().any(|c| c == cat) { continue; }
                        }
                        if filter.installed_only && !filter.installed_set.contains(&app.package_name) { continue; }
                        if let Some(ref src) = filter.source {
                            if app.source != *src { continue; }
                        }
                        // Score by trigram hit ratio: more hits = closer match. Apps with all
                        // N-1 trigrams matching rank above those with fewer.
                        let score: usize = if hit_count as usize == n_trigrams { 2 }
                            else { 5 };
                        buckets[score].push(app);
                        total += 1;
                    }
                }
                // Pass 3: final fallback — linear scan using pre-lowercased fields when
                // trigram matching found nothing (typo broke multiple trigrams). Checks
                // individual fields rather than the combined searchable_text to catch
                // partial matches that span field boundaries differently.
                if total == 0 {
                    for i in 0..self.apps.len() {
                        if total >= limit { break; }
                        let app = &self.apps[i];
                        if let Some(ref cat) = filter.category {
                            if !app.categories.iter().any(|c| c == cat) { continue; }
                        }
                        if filter.installed_only && !filter.installed_set.contains(&app.package_name) { continue; }
                        if let Some(ref src) = filter.source {
                            if app.source != *src { continue; }
                        }
                        let name_lower = &self.lower_names[i];
                        let pkg_lower = &self.lower_pkgnames[i];
                        let summary_lower = &self.lower_summaries[i];
                        // BL4493: match if any field contains the query, OR if the query shares
                        // enough characters with a field to be a plausible typo variant. Character
                        // overlap catches transpositions ("gmip" vs "gimp") that break all trigrams.
                        let text_match = self.searchable_text[i].contains(&q);
                        if !text_match {
                            // BL4659: count DISTINCT query characters present in the fields.
                            // Counting per byte let a repeated letter ("firefox" has two f's)
                            // double-count one hit and clear the threshold on unrelated apps.
                            let mut char_hits = 0u32;
                            let mut seen = std::collections::HashSet::new();
                            for &b in q.as_bytes() {
                                if seen.insert(b)
                                    && (name_lower.as_bytes().contains(&b)
                                        || pkg_lower.as_bytes().contains(&b)
                                        || summary_lower.as_bytes().contains(&b))
                                {
                                    char_hits += 1;
                                }
                            }
                            // BL4600: require at least 85% of the query's distinct characters
                            // to appear in some field. Tolerates one wrong/missing char in
                            // queries up to ~7 chars while rejecting unrelated strings.
                            let distinct = q.as_bytes().iter().collect::<std::collections::HashSet<_>>().len() as u32;
                            let threshold = (distinct * 17 + 19) / 20; // ceil(0.85 * distinct)
                            if char_hits < threshold { continue; }
                        }
                        let score: usize = if name_lower == &q { 0 }
                            else if name_lower.starts_with(&q) { 1 }
                            else if name_lower.contains(&q) { 2 }
                            else if pkg_lower.contains(&q) { 3 }
                            else if summary_lower.contains(&q) { 4 }
                            else { 5 };
                        buckets[score].push(app);
                        total += 1;
                    }
                }
                // Pass 4: BL9026 Damerau candidates. The trigram passes cannot see a query that shares no trigram with the name ("piant" for "paint": pia,
                // ian,ant against pai,ain,int) and pass 2 and 3 only run when pass 1 found nothing at all, so a few unrelated hits hid the typo. When the
                // strict pass found fewer than 12 apps, every app with a word one swap, one missing letter or one wrong letter (two from 7 letters) away from a
                // query word of 4 or more letters is a candidate: at most 40 of them, found by a length filter and an early-exit edit distance over the
                // precomputed words, so the 4,566-app catalogue stays in single-digit milliseconds. Words of 1-3 letters never typo-match.
                // (while the exact passes fill fewer than the 12 rows the page shows: the typo matches then follow the exact ones, never push them out)
                if strict_total < 12 {
                    let qwords: Vec<(String, usize)> = crate::search::tokens(&q).into_iter()
                        .map(|w| { let max = crate::search::allowed_typos(w.chars().count()); (w, max) })
                        .filter(|(_, max)| *max > 0)
                        .collect();
                    if !qwords.is_empty() {
                        let mut added = 0usize;
                        for i in 0..self.apps.len() {
                            // (not bounded by `limit`: the loose character-overlap pass above can fill it with unrelated apps, which score() drops, and the typo candidates must still get in)
                            if added >= 40 { break; }
                            let app = &self.apps[i];
                            if let Some(ref cat) = filter.category {
                                if !app.categories.iter().any(|c| c == cat) { continue; }
                            }
                            if filter.installed_only && !filter.installed_set.contains(&app.package_name) { continue; }
                            if let Some(ref src) = filter.source {
                                if app.source != *src { continue; }
                            }
                            let near = qwords.iter().any(|(qw, max)| {
                                let ql = qw.chars().count();
                                self.words[i].iter().any(|w| {
                                    let wl = w.chars().count();
                                    if wl + *max < ql { return false; }
                                    crate::search::edit_distance(qw, w, *max) <= *max
                                        || (wl > ql && crate::search::edit_distance(qw, &w.chars().take(ql).collect::<String>(), *max) <= *max)
                                })
                            });
                            if !near { continue; }
                            if buckets.iter().any(|b| b.iter().any(|a| std::ptr::eq(*a, app))) { continue; }
                            buckets[5].push(app);
                            total += 1;
                            added += 1;
                        }
                    }
                }
            }
            None => {
                for i in 0..self.apps.len() {
                    let app = &self.apps[i];
                    if let Some(ref cat) = filter.category {
                        if !app.categories.iter().any(|c| c == cat) { continue; }
                    }
                    if filter.installed_only && !filter.installed_set.contains(&app.package_name) { continue; }
                    if let Some(ref src) = filter.source {
                        if app.source != *src { continue; }
                    }
                    if !q.is_empty() && !self.searchable_text[i].contains(&q) { continue; }
                    buckets[5].push(app);
                    total += 1;
                    if total >= limit { break; }
                }
            }
        }

        let mut results: Vec<&AppInfo> = Vec::with_capacity(total);
        for bucket in &mut buckets {
            results.append(bucket);
        }
        results
    }

    /// Look up a single app by its package name.
    pub fn find_by_package(&self, package_name: &str) -> Option<&AppInfo> {
        // BL9010: the card's folded twins (the other editions) are found by their package too, so an edition opens and installs like any app
        self.apps.iter().find(|a| a.package_name == package_name).or_else(|| self.twins.iter().find(|a| a.package_name == package_name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store_core::appstream::AppInfo;

    fn make_app(id: &str, name: &str, pkg: &str, cats: &[&str]) -> AppInfo {
        use crate::store_core::appstream::{CategoriesWrapper, ScreenshotsWrapper};
        AppInfo {
            id: id.into(),
            name: name.into(),
            summary: format!("{name} application"),
            description: String::new(),
            package_name: pkg.into(),
            categories: CategoriesWrapper {
                items: cats.iter().map(|s| s.to_string()).collect(),
            },
            icon: None,
            screenshots: ScreenshotsWrapper { items: vec![] },
            installed_size: 0,
            version: "1.0".into(),
            origin: "test".into(),
            urls: vec![],
            licence: String::new(),
            homepage: String::new(), content_rating: Default::default(),
            source: crate::store_core::AppSource::Deb,
            permissions: vec![],
            custom_values: crate::store_core::appstream::CustomValuesWrapper { items: vec![] },
            releases: Default::default(),
            rating: 0.0,
            sources: vec![],
        }
    }

    fn sample_catalog() -> Catalog {
        Catalog::new(vec![
            make_app("calc", "Calculator", "gnome-calculator", &["Utility"]),
            make_app("editor", "Text Editor", "gedit", &["Utility", "Editor"]),
            make_app("browser", "Web Browser", "firefox", &["Network", "WebBrowser"]),
            make_app("term", "Terminal", "gnome-terminal", &["System"]),
            make_app("files", "Files", "nautilus", &["System", "FileManager"]),
        ])
    }

    #[test]
    fn empty_query_returns_all() {
        let cat = sample_catalog();
        let results = cat.search(&SearchFilter::default());
        assert_eq!(results.len(), 5);
    }

    #[test]
    fn search_by_name_exact_ranks_first() {
        let cat = sample_catalog();
        let filter = SearchFilter {
            query: "Calculator".into(),
            ..Default::default()
        };
        let results = cat.search(&filter);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].package_name, "gnome-calculator");
    }

    #[test]
    fn search_by_substring_matches_summary() {
        let cat = sample_catalog();
        let filter = SearchFilter {
            query: "application".into(),
            ..Default::default()
        };
        let results = cat.search(&filter);
        assert_eq!(results.len(), 5); // all summaries contain "application"
    }

    #[test]
    fn category_filter_limits_results() {
        let cat = sample_catalog();
        let filter = SearchFilter {
            category: Some("System".into()),
            ..Default::default()
        };
        let results = cat.search(&filter);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|a| a.categories.contains(&"System".to_string())));
    }

    #[test]
    fn installed_only_filter_works() {
        let cat = sample_catalog();
        let mut installed = std::collections::HashSet::new();
        installed.insert("firefox".into());
        installed.insert("gedit".into());
        let filter = SearchFilter {
            installed_only: true,
            installed_set: installed,
            ..Default::default()
        };
        let results = cat.search(&filter);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|a| ["firefox", "gedit"].contains(&a.package_name.as_str())));
    }

    #[test]
    fn combined_search_and_category() {
        let cat = sample_catalog();
        let filter = SearchFilter {
            query: "terminal".into(),
            category: Some("System".into()),
            ..Default::default()
        };
        let results = cat.search(&filter);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].package_name, "gnome-terminal");
    }

    #[test]
    fn categories_returns_sorted_unique_list() {
        let cat = sample_catalog();
        let cats = cat.categories();
        assert_eq!(cats, vec!["Editor", "FileManager", "Network", "System", "Utility", "WebBrowser"]);
    }

    #[test]
    fn find_by_package_returns_correct_app() {
        let cat = sample_catalog();
        let app = cat.find_by_package("firefox").unwrap();
        assert_eq!(app.name, "Web Browser");
    }

    #[test]
    fn find_by_package_missing_returns_none() {
        let cat = sample_catalog();
        assert!(cat.find_by_package("nonexistent").is_none());
    }

    #[test]
    fn category_counts_matches_expected() {
        let cat = sample_catalog();
        let counts = cat.category_counts();
        // Editor: 1 (gedit), FileManager: 1 (nautilus), Network: 1 (firefox),
        // System: 2 (terminal + files), Utility: 2 (calc + editor), WebBrowser: 1 (firefox)
        let map: std::collections::HashMap<&str, usize> = counts
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect();
        assert_eq!(map["Editor"], 1);
        assert_eq!(map["FileManager"], 1);
        assert_eq!(map["Network"], 1);
        assert_eq!(map["System"], 2);
        assert_eq!(map["Utility"], 2);
        assert_eq!(map["WebBrowser"], 1);
        // Sorted alphabetically
        assert_eq!(counts[0].0, "Editor");
        assert_eq!(counts.last().unwrap().0, "WebBrowser");
    }

    #[test]
    fn category_counts_empty_catalog() {
        let cat = Catalog::new(vec![]);
        assert!(cat.category_counts().is_empty());
    }

    // ── BL424: freedesktop category mapping ────────────────────────────

    #[test]
    fn bl424_map_known_categories() {
        assert_eq!(map_to_freedesktop_category("AudioVideo"), Some("Audio & Video"));
        assert_eq!(map_to_freedesktop_category("Player"), Some("Audio & Video"));
        assert_eq!(map_to_freedesktop_category("Development"), Some("Development"));
        assert_eq!(map_to_freedesktop_category("IDE"), Some("Development"));
        assert_eq!(map_to_freedesktop_category("Game"), Some("Games"));
        assert_eq!(map_to_freedesktop_category("StrategyGame"), Some("Games"));
        assert_eq!(map_to_freedesktop_category("Graphics"), Some("Graphics"));
        assert_eq!(map_to_freedesktop_category("RasterGraphics"), Some("Graphics"));
        assert_eq!(map_to_freedesktop_category("Network"), Some("Internet"));
        assert_eq!(map_to_freedesktop_category("WebBrowser"), Some("Internet"));
        assert_eq!(map_to_freedesktop_category("Email"), Some("Internet"));
        assert_eq!(map_to_freedesktop_category("Office"), Some("Office"));
        assert_eq!(map_to_freedesktop_category("WordProcessor"), Some("Office"));
        assert_eq!(map_to_freedesktop_category("System"), Some("System"));
        assert_eq!(map_to_freedesktop_category("FileManager"), Some("System"));
        assert_eq!(map_to_freedesktop_category("Utility"), Some("Utilities"));
        assert_eq!(map_to_freedesktop_category("Calculator"), Some("Utilities"));
        assert_eq!(map_to_freedesktop_category("TextEditor"), Some("Utilities"));
    }

    #[test]
    fn bl424_map_unknown_returns_none() {
        assert_eq!(map_to_freedesktop_category("GTK"), None);
        assert_eq!(map_to_freedesktop_category("Qt"), None);
        assert_eq!(map_to_freedesktop_category("X-GNOME-Utilities"), None);
        assert_eq!(map_to_freedesktop_category(""), None);
    }

    #[test]
    fn bl424_freedesktop_category_counts_groups_correctly() {
        // Build a catalog with apps spanning multiple raw categories that
        // should map to the same display category.
        let cat = Catalog::new(vec![
            make_app("vlc", "VLC", "vlc", &["AudioVideo", "Player"]),
            make_app("audacity", "Audacity", "audacity", &["Audio"]),
            make_app("gimp", "GIMP", "gimp", &["Graphics", "RasterGraphics"]),
            make_app("firefox", "Firefox", "firefox", &["Network", "WebBrowser"]),
            make_app("calc", "Calculator", "gnome-calculator", &["Utility", "Calculator"]),
        ]);
        let counts = cat.freedesktop_category_counts();
        let map: std::collections::HashMap<&str, usize> = counts
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect();
        // Audio & Video: vlc + audacity = 2 (vlc counted once despite two raw cats)
        assert_eq!(map["Audio & Video"], 2);
        // Graphics: gimp = 1 (counted once despite two raw cats)
        assert_eq!(map["Graphics"], 1);
        // Internet: firefox = 1
        assert_eq!(map["Internet"], 1);
        // Utilities: calc = 1
        assert_eq!(map["Utilities"], 1);
    }

    #[test]
    fn bl424_freedesktop_category_counts_canonical_order() {
        let cat = Catalog::new(vec![
            make_app("a", "A", "a", &["Utility"]),
            make_app("b", "B", "b", &["AudioVideo"]),
            make_app("c", "C", "c", &["Graphics"]),
            make_app("d", "D", "d", &["Development"]),
        ]);
        let counts = cat.freedesktop_category_counts();
        // Canonical order: Audio & Video, Development, ..., Graphics, ..., Utilities
        assert_eq!(counts[0].0, "Audio & Video");
        assert_eq!(counts[1].0, "Development");
        assert_eq!(counts[2].0, "Graphics");
        assert_eq!(counts[3].0, "Utilities");
    }

    #[test]
    fn bl424_freedesktop_category_counts_empty_catalog() {
        let cat = Catalog::new(vec![]);
        assert!(cat.freedesktop_category_counts().is_empty());
    }

    #[test]
    fn bl424_featured_apps_returns_matching() {
        let cat = Catalog::new(vec![
            make_app("gimp", "GIMP", "gimp", &["Graphics"]),
            make_app("vlc", "VLC", "vlc", &["AudioVideo"]),
            make_app("unknown", "Unknown", "unknown-pkg", &["Utility"]),
        ]);
        let featured = cat.featured_apps();
        let pkgs: Vec<&str> = featured.iter().map(|a| a.package_name.as_str()).collect();
        assert!(pkgs.contains(&"gimp"), "gimp should be in featured list");
        assert!(pkgs.contains(&"vlc"), "vlc should be in featured list");
        assert!(!pkgs.contains(&"unknown-pkg"), "unknown-pkg should not be featured");
    }

    #[test]
    fn bl424_featured_apps_empty_when_no_matches() {
        let cat = Catalog::new(vec![
            make_app("custom", "Custom", "custom-app", &["Utility"]),
        ]);
        let featured = cat.featured_apps();
        assert!(featured.is_empty(), "no featured apps should match");
    }

    // ── BL464: search ranking on a fixture catalogue ──────────────────────

    /// Exact name match ranks first, then prefix, then substring.
    #[test]
    fn bl464_search_ranking_exact_before_prefix_before_substring() {
        let cat = Catalog::new(vec![
            // "files" exact name match → score 0
            make_app("files", "files", "files-pkg", &["Utility"]),
            // "filesync" starts with "files" → score 1 (prefix)
            make_app("filesync", "filesync", "filesync-pkg", &["Utility"]),
            // "my files backup" contains "files" but doesn't start with it → score 2 (substring)
            make_app("backup", "my files backup", "backup-pkg", &["Utility"]),
            // "terminal" does not contain "files" at all → excluded
            make_app("terminal", "Terminal", "terminal", &["Utility"]),
        ]);
        let filter = SearchFilter { query: "files".into(), ..SearchFilter::default() };
        let results: Vec<&str> = cat.search(&filter).iter().map(|a| a.name.as_str()).collect();
        assert_eq!(results.len(), 3, "only matching apps should appear");
        assert_eq!(results[0], "files", "exact name match must rank first");
        assert_eq!(results[1], "filesync", "prefix match must rank second");
        assert_eq!(results[2], "my files backup", "substring match must rank third");
    }

    /// Package name match ranks below name substring but above summary-only match.
    #[test]
    fn bl464_search_ranking_package_name_below_substring_above_summary() {
        let cat = Catalog::new(vec![
            // "writer" in name → score 2 (name substring)
            make_app("writer-app", "Open Writer", "open-writer", &["Office"]),
            // "writer" in package name only → score 3
            make_app("editor", "Text Editor", "writer-lite", &["Office"]),
            // "writer" in summary only → score 4
            {
                let mut app = make_app("notes", "Quick Notes", "quick-notes", &["Office"]);
                app.summary = "Writer and notes application".into();
                app
            },
            // no match at all → excluded
            make_app("paint", "Paint Tool", "kolourpaint", &["Graphics"]),
        ]);
        let filter = SearchFilter { query: "writer".into(), ..SearchFilter::default() };
        let results: Vec<&str> = cat.search(&filter).iter().map(|a| a.name.as_str()).collect();
        assert_eq!(results.len(), 3, "only matching apps should appear");
        assert_eq!(results[0], "Open Writer", "name substring match must rank first");
        assert_eq!(results[1], "Text Editor", "package name match must rank second");
        assert_eq!(results[2], "Quick Notes", "summary match must rank third");
    }

    /// Empty query returns all apps in catalog order (no re-ranking).
    #[test]
    fn bl464_search_empty_query_returns_all_in_order() {
        let cat = Catalog::new(vec![
            make_app("alpha", "Alpha", "alpha", &["Utility"]),
            make_app("beta", "Beta", "beta", &["Utility"]),
            make_app("gamma", "Gamma", "gamma", &["Utility"]),
        ]);
        let filter = SearchFilter { query: "".into(), ..SearchFilter::default() };
        let results: Vec<&str> = cat.search(&filter).iter().map(|a| a.name.as_str()).collect();
        assert_eq!(results.len(), 3);
        assert_eq!(results, vec!["Alpha", "Beta", "Gamma"]);
    }

    /// BL4379: search over 5,000 entries must complete in under 50 ms per query.
    /// The trigram index built at construction time makes this O(candidates) instead
    /// of O(n) with per-entry allocations.
    #[test]
    fn bl4379_search_5000_entries_under_50_ms_per_query() {
        let apps: Vec<AppInfo> = (0..5000)
            .map(|i| make_app(
                &format!("pkg-{i}"),
                &format!("Application Number {i}"),
                &format!("Summary text for application {i} with keywords"),
                &["Utility"],
            ))
            .collect();
        let cat = Catalog::new(apps);
        let queries = ["app", "number", "application", "keywords", "summary", "pkg"];
        for q in &queries {
            let filter = SearchFilter { query: q.to_string(), ..SearchFilter::default() };
            let start = std::time::Instant::now();
            let results = cat.search(&filter);
            let elapsed = start.elapsed();
            assert!(
                elapsed.as_millis() < 50,
                "BL4379: search for '{q}' over 5000 entries took {} ms (must be < 50 ms), returned {} results",
                elapsed.as_millis(),
                results.len()
            );
        }
    }
}

/// BL5161: apps with the same id from different repos are merged into one
/// entry; their origins appear in `sources` and category counts reflect
/// unique apps, not duplicate entries.
#[test]
fn bl5161_dedupe_merges_sources_and_counts_match_unique_apps() {
    use super::appstream::{AppInfo, CategoriesWrapper};
    let make = |id: &str, origin: &str, cats: &[&str]| AppInfo {
        id: id.into(), name: format!("App {}", id), summary: String::new(),
        description: String::new(), package_name: format!("pkg-{}", id),
        categories: CategoriesWrapper { items: cats.iter().map(|s| s.to_string()).collect() },
        icon: None, screenshots: Default::default(), installed_size: 0,
        version: "1.0".into(), origin: origin.into(), urls: vec![],
        licence: String::new(), homepage: String::new(), content_rating: Default::default(),
        source: crate::store_core::AppSource::Deb, permissions: vec![],
        custom_values: Default::default(), releases: Default::default(), rating: 0.0,
        sources: vec![],
    };
    // Two apps share id "org.test.Calc" from different repos; one is unique.
    let raw = vec![
        make("org.test.Calc", "sankasi-main", &["Utility"]),
        make("org.test.Calc", "flathub", &["Utility"]),
        make("org.test.Editor", "debian-stable", &["Utility", "Development"]),
    ];
    let cat = Catalog::new(raw);
    // Deduplication: 3 raw → 2 unique.
    assert_eq!(cat.len(), 2, "BL5161: duplicates must be merged");
    // The merged Calc entry has both sources.
    let calc = cat.apps.iter().find(|a| a.id == "org.test.Calc").unwrap();
    assert!(calc.sources.contains(&"sankasi-main".to_string()), "BL5161: missing sankasi-main source");
    assert!(calc.sources.contains(&"flathub".to_string()), "BL5161: missing flathub source");
    // Category counts: Utility=2 (Calc + Editor), Development=1 (Editor only).
    let counts = cat.category_counts();
    let utility = counts.iter().find(|(c, _)| c == "Utility").map(|(_, n)| *n).unwrap_or(0);
    let dev = counts.iter().find(|(c, _)| c == "Development").map(|(_, n)| *n).unwrap_or(0);
    assert_eq!(utility, 2, "BL5161: Utility count must match unique apps");
    assert_eq!(dev, 1, "BL5161: Development count must match unique apps");
}
