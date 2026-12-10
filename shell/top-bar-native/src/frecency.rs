//! BL1886: launcher ranking by frecency. Every launch adds one point to the app's launch count, and the count halves every
//! [`HALF_LIFE_SECS`] (seven days): `score(t) = count * 0.5^((t - last) / HALF_LIFE)`. So an app launched often scores high, and one
//! launched often long ago scores lower than one launched a few times today. The count is stored per user next to the recents
//! (`~/.local/state/sankasi/launcher-frecency`, one `app_id<TAB>count<TAB>last-launch-unix-seconds` line per app).
//! The clock is always passed in, so a test can set any date.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashMap;

/// The documented half-life of a launch count: seven days.
pub const HALF_LIFE_SECS: f64 = 7.0 * 24.0 * 3600.0;

/// BL3421: recency boost half-life (4 hours). An app launched very recently
/// scores higher than one launched many times long ago; the boost decays
/// exponentially so stale launches stop dominating after a day.
pub const RECENCY_HALF_LIFE_SECS: f64 = 4.0 * 3600.0;

/// BL3421: recency boost weight applied on top of the frequency score.
/// A fresh launch adds up to this many points that decay with
/// [`RECENCY_HALF_LIFE_SECS`]; an app launched 2 minutes ago outranks one
/// launched 20 times last month but not today.
pub const RECENCY_WEIGHT: f64 = 50.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frecency {
    /// app id -> (decayed count as of `last`, last launch in unix seconds)
    entries: HashMap<String, (f64, i64)>,
}

impl Frecency {
    /// The decayed launch count of `id` at `now` (0 for an app never launched).
    pub fn score(&self, id: &str, now: i64) -> f64 {
        match self.entries.get(id) {
            Some(&(count, last)) => count * 0.5f64.powf((now - last).max(0) as f64 / HALF_LIFE_SECS),
            None => 0.0,
        }
    }

    /// BL3421: recency boost for `id` at `now`. Decays with a 4-hour half-life
    /// so an app launched minutes ago outranks one launched many times long ago.
    /// Returns 0 for apps never launched.
    pub fn recency_score(&self, id: &str, now: i64) -> f64 {
        match self.entries.get(id) {
            Some(&(_, last)) => RECENCY_WEIGHT * 0.5f64.powf((now - last).max(0) as f64 / RECENCY_HALF_LIFE_SECS),
            None => 0.0,
        }
    }

    /// Record a launch of `id` at `now`: the old count is decayed to `now` first, then one is added.
    pub fn launch(&mut self, id: &str, now: i64) {
        let decayed = self.score(id, now);
        self.entries.insert(id.to_string(), (decayed + 1.0, now));
    }

    /// Forget everything (Clear recents does not touch this: the ranking is not the Recent list).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn to_text(&self) -> String {
        let mut rows: Vec<_> = self.entries.iter().collect();
        rows.sort_by(|a, b| a.0.cmp(b.0));
        rows.iter().map(|(id, (c, t))| format!("{id}\t{c}\t{t}\n")).collect()
    }

    pub fn parse(text: &str) -> Self {
        let mut entries = HashMap::new();
        for line in text.lines() {
            let mut f = line.split('\t');
            if let (Some(id), Some(c), Some(t)) = (f.next(), f.next().and_then(|c| c.parse::<f64>().ok()), f.next().and_then(|t| t.parse::<i64>().ok())) {
                if !id.is_empty() && c.is_finite() && c > 0.0 {
                    entries.insert(id.to_string(), (c, t));
                }
            }
        }
        Self { entries }
    }
}

fn path() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state/sankasi/launcher-frecency"))
}

pub fn load() -> Frecency {
    path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Frecency::parse(&t)).unwrap_or_default()
}

pub fn save(f: &Frecency) {
    if let Some(p) = path() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, f.to_text());
    }
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

thread_local! {
    /// The bar's own frecency table, read from the user's file on first use and updated by [`record_launch`].
    static TABLE: std::cell::RefCell<Option<Frecency>> = const { std::cell::RefCell::new(None) };
}

/// The table the launcher's search ranks with.
pub fn with<R>(f: impl FnOnce(&Frecency) -> R) -> R {
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        f(t.get_or_insert_with(load))
    })
}

/// A launch from the launcher: counted now and stored.
pub fn record_launch(id: &str) {
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        let f = t.get_or_insert_with(load);
        f.launch(id, now_secs());
        save(f);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_app_discovery::DiscoveredApp;

    const DAY: i64 = 24 * 3600;
    const NOW: i64 = 1_800_000_000;

    fn app(id: &str, name: &str) -> DiscoveredApp {
        DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, icon: String::new(), exec: id.into(), actions: vec![], categories: vec![] }
    }
    fn names(v: Vec<&DiscoveredApp>) -> Vec<&str> {
        v.into_iter().map(|a| a.name.as_str()).collect()
    }

    /// BL1886: with an injected clock, A launched ten times last week and B twice today: for a shared query B and A both rank by
    /// their decayed counts (A 10 launches one half-life ago = 5.0, B 2.0, so A first); an exact-prefix match beats both; and
    /// the counts decay by exactly the documented half-life.
    #[test]
    fn bl1886_frecency_orders_a_shared_query_decays_by_the_half_life_and_leaves_prefix_matches_first() {
        let mut f = Frecency::default();
        for _ in 0..10 {
            f.launch("a", NOW - 7 * DAY);
        }
        for _ in 0..2 {
            f.launch("b", NOW);
        }
        // the half-life: a count halves in 7 days, quarters in 14, and is whole at the moment of the launch
        assert!((f.score("a", NOW - 7 * DAY) - 10.0).abs() < 1e-9);
        assert!((f.score("a", NOW) - 5.0).abs() < 1e-9, "one half-life later: {}", f.score("a", NOW));
        assert!((f.score("a", NOW + 7 * DAY) - 2.5).abs() < 1e-9, "two half-lives: a quarter");
        assert!((f.score("b", NOW) - 2.0).abs() < 1e-9);
        assert_eq!(f.score("never", NOW), 0.0);
        // a launch adds one to the decayed count, not to the raw one
        f.launch("a", NOW);
        assert!((f.score("a", NOW) - 6.0).abs() < 1e-9);
        let mut f2 = Frecency::default();
        for _ in 0..10 {
            f2.launch("a", NOW - 7 * DAY);
        }
        // one shared query ("cal" is a word start in both names, a prefix in neither), and an app named by the query
        let apps = vec![app("x-calc", "Quick Calc"), app("cal-two", "Pro Calendar"), app("cal", "Cal Tool"), app("zz", "Zebra")];
        let mut fr = Frecency::default();
        for _ in 0..10 {
            fr.launch("x-calc", NOW - 7 * DAY);
        }
        for _ in 0..2 {
            fr.launch("cal-two", NOW);
        }
        let by_name = names(crate::launcher_grid::filter_frecent(&apps, "cal", &Frecency::default(), NOW));
        let ranked = names(crate::launcher_grid::filter_frecent(&apps, "cal", &fr, NOW));
        assert_eq!(by_name, ["Cal Tool", "Quick Calc", "Pro Calendar"], "without launches: the exact-prefix match, then the list order");
        // BL3421 (4-hour recency boost): two launches today outrank ten a week ago, so B (Pro Calendar) comes before A (Quick Calc); the prefix match still comes first
        assert_eq!(ranked, ["Cal Tool", "Pro Calendar", "Quick Calc"], "the prefix match still comes first; then the recent launches (BL3421)");
        // today's two launches beat ten launches a month ago (10 * 0.5^(30/7) = 0.5)
        let mut old = Frecency::default();
        for _ in 0..10 {
            old.launch("x-calc", NOW - 30 * DAY);
        }
        old.launch("cal-two", NOW);
        old.launch("cal-two", NOW);
        assert_eq!(names(crate::launcher_grid::filter_frecent(&apps, "cal", &old, NOW)), ["Cal Tool", "Pro Calendar", "Quick Calc"]);
        // an empty query is not re-ranked
        assert_eq!(names(crate::launcher_grid::filter_frecent(&apps, "", &fr, NOW)), ["Quick Calc", "Pro Calendar", "Cal Tool", "Zebra"]);
    }

    /// BL3421: an app launched 2 minutes ago ranks above one launched 20 times
    /// last month but not today, because the 4-hour recency boost outweighs the
    /// decayed frequency score of stale launches.
    #[test]
    fn bl3421_recent_launch_beats_stale_frequency() {
        let apps = vec![app("calc", "Calculator"), app("clock", "Clock")];
        let mut f = Frecency::default();
        // Clock launched 20 times 30 days ago (≈ 4.3 half-lives → ~1.0 score).
        for _ in 0..20 {
            f.launch("clock", NOW - 30 * DAY);
        }
        // Calculator launched once 2 minutes ago (recency boost ≈ 50 * 0.5^(120/14400) ≈ 49.7).
        f.launch("calc", NOW - 120);
        let ranked = names(crate::launcher_grid::filter_frecent(&apps, "c", &f, NOW));
        assert_eq!(
            ranked[0], "Calculator",
            "BL3421: app launched 2 min ago must rank above app launched 20× last month; got {:?}",
            ranked
        );
        // Verify the recency score decays: after 8 hours (2 half-lives) the
        // boost is ~12.5, still enough to beat Clock's ~1.0 frequency score.
        let ranked_8h = names(crate::launcher_grid::filter_frecent(&apps, "c", &f, NOW + 8 * 3600));
        assert_eq!(
            ranked_8h[0], "Calculator",
            "BL3421: recency boost must persist through at least two 4-hour half-lives"
        );
        // After 48 hours (12 half-lives) the boost is negligible (~0.01) and
        // Clock's frequency score should dominate.
        let ranked_48h = names(crate::launcher_grid::filter_frecent(&apps, "c", &f, NOW + 48 * 3600));
        assert_eq!(
            ranked_48h[0], "Clock",
            "BL3421: after 48 h the recency boost must have decayed below stale frequency"
        );
    }

    #[test]
    fn bl1886_the_table_is_stored_per_user_and_read_back() {
        let mut f = Frecency::default();
        f.launch("a", NOW);
        f.launch("a", NOW);
        f.launch("b", NOW - DAY);
        let back = Frecency::parse(&f.to_text());
        assert!((back.score("a", NOW) - 2.0).abs() < 1e-9 && (back.score("b", NOW) - 0.5f64.powf(1.0 / 7.0)).abs() < 1e-9);
        assert!(Frecency::parse("garbage\n\t1\t2\nx\tnan\t3\nx\t-1\t3\n").is_empty());
    }
}
