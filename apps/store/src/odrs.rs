//! BL306: ODRS (Open Desktop Ratings Service) client: ratings, reviews, helpful votes and submitting a review.
//!
//! Fetches the star distribution (`GET <base>/ratings/<app>`) and the reviews (`POST <base>/fetch`) from
//! `https://odrs.gnome.org/1.0/reviews/api`, off the UI thread: the app page asks (`request`), draws what has arrived (`peek`,
//! `status`) and says so calmly when the service cannot be reached. Writing a review (`submit`) and voting one helpful (`upvote`) are
//! network writes the Store makes only after the person confirms them. Tests use `FakeOdrsServer`, which serves canned JSON without
//! network access.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// The real service's API root.
pub const ODRS_BASE: &str = "https://odrs.gnome.org/1.0/reviews/api";

/// A single user review from ODRS.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Review {
    /// Unique review ID.
    #[serde(default)]
    pub id: u64,
    /// Star rating (1-5).
    #[serde(default)]
    pub rating: u8,
    /// Short summary line.
    #[serde(default)]
    pub summary: String,
    /// Full review text.
    #[serde(default)]
    pub description: String,
    /// Reviewer display name.
    #[serde(default)]
    pub reviewer: String,
    /// Date, `YYYY-MM-DD`.
    #[serde(default)]
    pub date: String,
    /// "Helpful" votes up and down.
    #[serde(default)]
    pub karma_up: i32,
    #[serde(default)]
    pub karma_down: i32,
}

/// Aggregate rating data for an app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RatingSummary {
    /// Average star rating (1.0-5.0), or 0.0 if no reviews.
    pub average: f32,
    /// Total number of ratings.
    pub total_reviews: u32,
    /// Breakdown by star count (index 0 = 1-star, index 4 = 5-star).
    pub star_counts: [u32; 5],
}

/// Cached ODRS data for one app.
#[derive(Clone, Debug, Default)]
pub struct AppRatings {
    pub summary: RatingSummary,
    pub reviews: Vec<Review>,
    /// The per-app key the service wants back with a vote or a review (it comes with the reviews).
    pub user_skey: String,
}

/// Where a request for an app's ratings stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OdrsStatus {
    /// Never asked for.
    Unknown,
    /// The request is running.
    Loading,
    /// The answer is in (it may hold no reviews).
    Ready,
    /// The service could not be reached or answered badly: the reason.
    Offline(String),
}

/// Thread-safe cache of ODRS ratings keyed by app component ID.
#[derive(Clone)]
pub struct OdrsCache {
    base_url: String,
    entries: Arc<RwLock<HashMap<String, AppRatings>>>,
    status: Arc<RwLock<HashMap<String, OdrsStatus>>>,
    /// BL2640: when each entry was last fetched, for 1 h TTL and stale indicator.
    fetched_at: Arc<RwLock<HashMap<String, std::time::Instant>>>,
}

/// BL2640: ratings cache TTL — entries older than this are considered stale
/// when shown offline.
pub const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(3600);

impl OdrsCache {
    /// Create a cache that fetches from the given ODRS API root (a trailing `/fetch` is ignored).
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').trim_end_matches("/fetch").trim_end_matches('/').to_string(),
            entries: Arc::new(RwLock::new(HashMap::new())),
            status: Arc::new(RwLock::new(HashMap::new())),
            fetched_at: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Create a cache backed by a `FakeOdrsServer` (no network).
    pub fn new_fake(fake: &FakeOdrsServer) -> Self {
        Self::new(&fake.base_url)
    }

    /// The API root this cache talks to.
    pub fn base(&self) -> &str {
        &self.base_url
    }

    /// Cached ratings for an app, if they have arrived.
    pub fn peek(&self, component_id: &str) -> Option<AppRatings> {
        self.entries.read().unwrap().get(component_id).cloned()
    }

    /// Where the request for `component_id` stands.
    pub fn status(&self, component_id: &str) -> OdrsStatus {
        if self.entries.read().unwrap().contains_key(component_id) {
            return OdrsStatus::Ready;
        }
        self.status.read().unwrap().get(component_id).cloned().unwrap_or(OdrsStatus::Unknown)
    }

    /// Ask for the ratings and reviews of an app in the background (once; `retry` asks again after an error). Returns at once.
    pub fn request(&self, component_id: &str) {
        // only the first ask starts a request; after a failure the person's "Try again" (`retry`) asks again, so a dead network is
        // not hammered on every frame
        if self.status(component_id) == OdrsStatus::Unknown {
            self.start(component_id);
        }
    }

    /// Ask again for an app whose last request failed.
    pub fn retry(&self, component_id: &str) {
        if matches!(self.status(component_id), OdrsStatus::Offline(_)) {
            self.start(component_id);
        }
    }

    /// Forget what is cached for an app and ask again (after a review was sent, to show it).
    pub fn refresh(&self, component_id: &str) {
        self.entries.write().unwrap().remove(component_id);
        self.status.write().unwrap().remove(component_id);
        self.start(component_id);
    }

    fn start(&self, component_id: &str) {
        self.status.write().unwrap().insert(component_id.to_string(), OdrsStatus::Loading);
        let (base, id) = (self.base_url.clone(), component_id.to_string());
        let (entries, status) = (self.entries.clone(), self.status.clone());
        std::thread::spawn(move || match fetch_all(&base, &id) {
            Ok(r) => {
                crate::storelog::log(format!(
                    "reviews: app={} total={} star1={} star2={} star3={} star4={} star5={} shown={}",
                    id, r.summary.total_reviews, r.summary.star_counts[0], r.summary.star_counts[1], r.summary.star_counts[2], r.summary.star_counts[3], r.summary.star_counts[4], r.reviews.len()
                ));
                entries.write().unwrap().insert(id.clone(), r);
                status.write().unwrap().insert(id, OdrsStatus::Ready);
            }
            Err(e) => {
                crate::storelog::log(format!("reviews: app={} -> offline: {}", id, e));
                status.write().unwrap().insert(id, OdrsStatus::Offline(e));
            }
        });
    }

    /// Get or fetch ratings for an app by its component ID, waiting for the answer (tests and tools; the app page uses `request`).
    /// On network error or empty response, returns default (no ratings).
    pub fn get_or_fetch(&self, component_id: &str) -> AppRatings {
        if let Some(r) = self.peek(component_id) {
            return r;
        }
        let ratings = fetch_all(&self.base_url, component_id).unwrap_or_default();
        self.entries.write().unwrap().insert(component_id.to_string(), ratings.clone());
        ratings
    }

    /// Pre-populate the cache with known ratings (used by FakeOdrsServer tests).
    pub fn seed(&self, component_id: &str, ratings: AppRatings) {
        self.entries.write().unwrap().insert(component_id.to_string(), ratings);
        // BL2640: record fetch time for 1 h TTL and stale indicator.
        self.fetched_at.write().unwrap().insert(component_id.to_string(), std::time::Instant::now());
    }

    /// BL2640: whether cached ratings for `component_id` are older than CACHE_TTL.
    pub fn is_stale(&self, component_id: &str) -> bool {
        self.fetched_at
            .read()
            .unwrap()
            .get(component_id)
            .map_or(true, |t| t.elapsed() > CACHE_TTL)
    }

    /// BL2640: backdate the fetch timestamp for testing stale detection.
    #[cfg(test)]
    pub fn backdate_for_test(&self, component_id: &str, age: std::time::Duration) {
        self.fetched_at
            .write()
            .unwrap()
            .insert(component_id.to_string(), std::time::Instant::now() - age);
    }

    /// Mark a request as failed (tests: the calm offline state).
    pub fn seed_offline(&self, component_id: &str, why: &str) {
        self.status.write().unwrap().insert(component_id.to_string(), OdrsStatus::Offline(why.to_string()));
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout(std::time::Duration::from_secs(15))
        .build()
}

/// The ids ODRS may know an app by: AppStream's id as it stands, and with `.desktop` added or taken off.
pub fn id_candidates(app_id: &str) -> Vec<String> {
    let mut v = vec![app_id.to_string()];
    match app_id.strip_suffix(".desktop") {
        Some(base) => v.push(base.to_string()),
        None => v.push(format!("{app_id}.desktop")),
    }
    v
}

/// The star distribution and the reviews of an app: `GET <base>/ratings/<id>` and `POST <base>/fetch`, trying the id with and without
/// `.desktop`. Err with a short reason when the service cannot be reached.
fn fetch_all(base: &str, app_id: &str) -> Result<AppRatings, String> {
    let agent = agent();
    let hash = user_hash();
    let mut best: Option<AppRatings> = None;
    let mut last_err = String::new();
    for id in id_candidates(app_id) {
        let mut ratings = AppRatings::default();
        let mut reached = false;
        match agent.get(&format!("{base}/ratings/{id}")).call() {
            Ok(r) => {
                reached = true;
                if let Ok(body) = r.into_string() {
                    if let Some(sm) = parse_ratings_response(&body) {
                        ratings.summary = sm;
                    }
                }
            }
            Err(e) => last_err = short_err(&e.to_string()),
        }
        let payload = fetch_payload(&id, &hash);
        match agent.post(&format!("{base}/fetch")).set("Content-Type", "application/json").send_string(&payload.to_string()) {
            Ok(r) => {
                reached = true;
                if let Ok(body) = r.into_string() {
                    let parsed = parse_odrs_response(&body);
                    ratings.reviews = parsed.reviews;
                    ratings.user_skey = parsed.user_skey;
                    if ratings.summary.total_reviews == 0 {
                        ratings.summary = parsed.summary;
                    }
                }
            }
            Err(e) => last_err = short_err(&e.to_string()),
        }
        if !reached {
            continue;
        }
        let has_data = ratings.summary.total_reviews > 0 || !ratings.reviews.is_empty();
        if has_data {
            return Ok(ratings);
        }
        best = Some(ratings);
    }
    best.ok_or(if last_err.is_empty() { "no answer".to_string() } else { last_err })
}

fn short_err(e: &str) -> String {
    e.chars().take(80).collect()
}

/// The JSON `POST /fetch` takes: the app, the distro, the anonymous user hash, a version (the service insists on one), a limit.
pub fn fetch_payload(app_id: &str, user_hash: &str) -> serde_json::Value {
    serde_json::json!({"app_id": app_id, "distro": "Debian", "user_hash": user_hash, "locale": locale(), "version": "unknown", "limit": 25})
}

/// The JSON `POST /submit` takes for a review: the rating is 0-100 (20 per star).
pub fn submit_payload(app_id: &str, user_skey: &str, user_hash: &str, version: &str, stars: u8, summary: &str, description: &str, display: &str) -> serde_json::Value {
    serde_json::json!({
        "app_id": app_id,
        "user_skey": user_skey,
        "user_hash": user_hash,
        "distro": "Debian",
        "locale": locale(),
        "version": if version.is_empty() { "unknown" } else { version },
        "rating": (stars.min(5) as u32) * 20,
        "summary": summary,
        "description": description,
        "user_display": display,
    })
}

/// The JSON `POST /upvote` (a helpful vote) takes.
pub fn upvote_payload(app_id: &str, review_id: u64, user_skey: &str, user_hash: &str) -> serde_json::Value {
    serde_json::json!({"app_id": app_id, "review_id": review_id, "user_skey": user_skey, "user_hash": user_hash, "distro": "Debian"})
}

fn locale() -> String {
    std::env::var("LANG").ok().map(|l| l.split('.').next().unwrap_or("en_US").to_string()).filter(|l| !l.is_empty() && l != "C" && l != "POSIX").unwrap_or_else(|| "en_US".into())
}

/// Send a review: only ever called after the person confirmed the network call. Err with a short reason.
pub fn submit(base: &str, app_id: &str, user_skey: &str, version: &str, stars: u8, summary: &str, description: &str, display: &str) -> Result<(), String> {
    let payload = submit_payload(app_id, user_skey, &user_hash(), version, stars, summary, description, display);
    post_write(&format!("{base}/submit"), &payload)
}

/// Vote a review helpful: only ever called from the person's click.
pub fn upvote(base: &str, app_id: &str, review_id: u64, user_skey: &str) -> Result<(), String> {
    post_write(&format!("{base}/upvote"), &upvote_payload(app_id, review_id, user_skey, &user_hash()))
}

fn post_write(url: &str, payload: &serde_json::Value) -> Result<(), String> {
    let r = agent().post(url).set("Content-Type", "application/json").send_string(&payload.to_string()).map_err(|e| short_err(&e.to_string()))?;
    let body = r.into_string().unwrap_or_default();
    match serde_json::from_str::<serde_json::Value>(&body) {
        Ok(v) if v.get("success").and_then(|s| s.as_bool()) == Some(false) => Err(v.get("msg").and_then(|m| m.as_str()).unwrap_or("the service refused it").to_string()),
        _ => Ok(()),
    }
}

/// The anonymous id the service knows this person by: 40 random hex digits, made once and kept in `~/.config/sankasi/odrs-user`.
pub fn user_hash() -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let path = std::path::PathBuf::from(home).join(".config/sankasi/odrs-user");
    if let Ok(t) = std::fs::read_to_string(&path) {
        let t = t.trim();
        if t.len() == 40 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
            return t.to_string();
        }
    }
    let mut bytes = [0u8; 20];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = std::io::Read::read_exact(&mut f, &mut bytes);
    }
    let h: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, &h);
    h
}

/// `{"star0":0,"star1":87,...,"total":273}` -> the summary (average from the distribution); None when it is not that.
pub fn parse_ratings_response(json: &str) -> Option<RatingSummary> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let n = |k: &str| v.get(k).and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    v.get("star1")?;
    let counts = [n("star1"), n("star2"), n("star3"), n("star4"), n("star5")];
    let total: u32 = counts.iter().sum();
    if total == 0 {
        return Some(RatingSummary::default());
    }
    let weighted: u32 = counts.iter().enumerate().map(|(i, c)| c * (i as u32 + 1)).sum();
    Some(RatingSummary { average: weighted as f32 / total as f32, total_reviews: total, star_counts: counts })
}

/// One review from either the service's format (`review_id`, `rating` 0-100, `user_display`, `date_created`, `karma_up`) or the older
/// one this module first used (`id`, `rating` 1-5, `reviewer`, `date`).
fn parse_review(v: &serde_json::Value) -> Review {
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let i = |k: &str| v.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
    let raw = i("rating");
    let rating = if raw > 5 { ((raw + 10) / 20).clamp(1, 5) } else { raw.clamp(0, 5) } as u8;
    let date = match v.get("date_created").and_then(|d| d.as_f64()) {
        Some(t) => sankasi_updates::format_timestamp_local(t as u64).split(' ').next().unwrap_or("").to_string(),
        None => s("date"),
    };
    Review {
        id: v.get("review_id").and_then(|x| x.as_u64()).or_else(|| v.get("id").and_then(|x| x.as_u64())).unwrap_or(0),
        rating,
        summary: s("summary"),
        description: s("description"),
        reviewer: if !s("user_display").is_empty() { s("user_display") } else { s("reviewer") },
        date,
        karma_up: i("karma_up") as i32,
        karma_down: i("karma_down") as i32,
    }
}

/// Parse an ODRS reviews response: a JSON array of reviews (the service) or `{ "reviews": [...] }` (the older shape).
fn parse_odrs_response(json: &str) -> AppRatings {
    let v: serde_json::Value = match serde_json::from_str(json) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("BL306: ODRS JSON parse failed: {}", e);
            return AppRatings::default();
        }
    };
    let arr = v.as_array().cloned().or_else(|| v.get("reviews").and_then(|r| r.as_array()).cloned()).unwrap_or_default();
    let skey = arr.iter().find_map(|r| r.get("user_skey").and_then(|k| k.as_str())).unwrap_or("").to_string();
    let reviews: Vec<Review> = arr.iter().map(parse_review).collect();
    let mut out = compute_summary(reviews);
    out.user_skey = skey;
    out
}

/// Compute aggregate `RatingSummary` from a list of reviews.
fn compute_summary(reviews: Vec<Review>) -> AppRatings {
    if reviews.is_empty() {
        return AppRatings { summary: RatingSummary::default(), reviews, user_skey: String::new() };
    }

    let mut star_counts = [0u32; 5];
    let mut sum: u32 = 0;

    for r in &reviews {
        let idx = (r.rating.saturating_sub(1)).min(4) as usize;
        star_counts[idx] += 1;
        sum += r.rating as u32;
    }

    let average = sum as f32 / reviews.len() as f32;

    AppRatings { summary: RatingSummary { average, total_reviews: reviews.len() as u32, star_counts }, reviews, user_skey: String::new() }
}

// ---------------------------------------------------------------------------
// Fake ODRS server for headless tests
// ---------------------------------------------------------------------------

/// In-process fake ODRS server that serves canned ratings without network.
/// Uses a shared HashMap to store responses keyed by component ID.
#[derive(Clone)]
pub struct FakeOdrsServer {
    base_url: String,
    responses: Arc<RwLock<HashMap<String, String>>>,
}

impl FakeOdrsServer {
    pub fn new() -> Self {
        Self {
            base_url: "http://fake-odrs.local/1.0/reviews/api".into(),
            responses: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Register a canned JSON response for a component ID.
    pub fn set_response(&self, component_id: &str, json: &str) {
        let mut map = self.responses.write().unwrap();
        map.insert(component_id.to_string(), json.to_string());
    }

    /// Look up a canned response (used by OdrsCache when wired to fake).
    pub fn get_response(&self, component_id: &str) -> Option<String> {
        let map = self.responses.read().unwrap();
        map.get(component_id).cloned()
    }

    /// Build an `OdrsCache` that reads from this fake server's in-memory responses
    /// instead of making HTTP requests. Seeds the cache directly.
    pub fn make_cache(&self) -> OdrsCache {
        let cache = OdrsCache::new(&self.base_url);
        let map = self.responses.read().unwrap();
        for (id, json) in map.iter() {
            let ratings = parse_odrs_response(json);
            cache.seed(id, ratings);
        }
        cache
    }
}

impl Default for FakeOdrsServer {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_review(rating: u8, summary: &str) -> Review {
        Review {
            id: 1,
            rating,
            summary: summary.into(),
            description: "Full review text.".into(),
            reviewer: "testuser".into(),
            date: "2026-11-25T00:00:00Z".into(),
            ..Default::default()
        }
    }

    #[test]
    fn bl306_compute_summary_empty_reviews() {
        let ratings = compute_summary(vec![]);
        assert_eq!(ratings.summary.average, 0.0);
        assert_eq!(ratings.summary.total_reviews, 0);
        assert_eq!(ratings.summary.star_counts, [0; 5]);
        assert!(ratings.reviews.is_empty());
    }

    #[test]
    fn bl306_compute_summary_single_five_star() {
        let ratings = compute_summary(vec![sample_review(5, "Great")]);
        assert!((ratings.summary.average - 5.0).abs() < f32::EPSILON);
        assert_eq!(ratings.summary.total_reviews, 1);
        assert_eq!(ratings.summary.star_counts[4], 1); // 5-star at index 4
        assert_eq!(ratings.summary.star_counts[0], 0);
    }

    #[test]
    fn bl306_compute_summary_mixed_ratings() {
        let reviews = vec![
            sample_review(5, "Excellent"),
            sample_review(4, "Good"),
            sample_review(3, "OK"),
            sample_review(2, "Meh"),
            sample_review(1, "Bad"),
        ];
        let ratings = compute_summary(reviews);
        assert!((ratings.summary.average - 3.0).abs() < f32::EPSILON);
        assert_eq!(ratings.summary.total_reviews, 5);
        assert_eq!(ratings.summary.star_counts, [1, 1, 1, 1, 1]);
    }

    #[test]
    fn bl306_compute_summary_clamps_out_of_range() {
        // Rating 0 should clamp to index 0 (1-star bucket).
        let reviews = vec![sample_review(0, "Zero")];
        let ratings = compute_summary(reviews);
        assert_eq!(ratings.summary.star_counts[0], 1);
        assert_eq!(ratings.summary.total_reviews, 1);
    }

    #[test]
    fn bl306_parse_odrs_response_valid_json() {
        let json = r#"{
            "reviews": [
                {"id": 1, "rating": 5, "summary": "Love it", "description": "Best app ever.", "reviewer": "alice", "date": "2026-11-20"},
                {"id": 2, "rating": 4, "summary": "Pretty good", "description": "Minor bugs.", "reviewer": "bob", "date": "2026-11-21"}
            ]
        }"#;
        let ratings = parse_odrs_response(json);
        assert_eq!(ratings.summary.total_reviews, 2);
        assert!((ratings.summary.average - 4.5).abs() < f32::EPSILON);
        assert_eq!(ratings.reviews.len(), 2);
        assert_eq!(ratings.reviews[0].reviewer, "alice");
        assert_eq!(ratings.reviews[1].summary, "Pretty good");
    }

    #[test]
    fn bl306_parse_odrs_response_empty_reviews() {
        let json = r#"{"reviews": []}"#;
        let ratings = parse_odrs_response(json);
        assert_eq!(ratings.summary.total_reviews, 0);
        assert_eq!(ratings.summary.average, 0.0);
    }

    #[test]
    fn bl306_parse_odrs_response_invalid_json_returns_default() {
        let ratings = parse_odrs_response("not valid json {{{");
        assert_eq!(ratings.summary.total_reviews, 0);
        assert!(ratings.reviews.is_empty());
    }

    #[test]
    fn bl306_parse_odrs_response_missing_reviews_field() {
        let json = r#"{"other": "data"}"#;
        let ratings = parse_odrs_response(json);
        assert_eq!(ratings.summary.total_reviews, 0);
    }

    #[test]
    fn bl306_fake_server_set_and_get_response() {
        let fake = FakeOdrsServer::new();
        fake.set_response("org.gimp.GIMP", r#"{"reviews": [{"rating": 5, "summary": "Great"}]}"#);

        let resp = fake.get_response("org.gimp.GIMP");
        assert!(resp.is_some());
        assert!(resp.unwrap().contains("Great"));

        assert!(fake.get_response("org.nonexistent").is_none());
    }

    #[test]
    fn bl306_fake_server_make_cache_seeds_ratings() {
        let fake = FakeOdrsServer::new();
        fake.set_response("firefox-esr", r#"{"reviews": [
            {"id": 1, "rating": 5, "summary": "Fast browser", "description": "", "reviewer": "a", "date": ""},
            {"id": 2, "rating": 4, "summary": "Good", "description": "", "reviewer": "b", "date": ""}
        ]}"#);

        let cache = fake.make_cache();
        let ratings = cache.get_or_fetch("firefox-esr");
        assert_eq!(ratings.summary.total_reviews, 2);
        assert!((ratings.summary.average - 4.5).abs() < f32::EPSILON);
    }

    #[test]
    fn bl306_cache_returns_cached_on_second_call() {
        let fake = FakeOdrsServer::new();
        fake.set_response("gedit", r#"{"reviews": [{"id": 1, "rating": 3, "summary": "OK", "description": "", "reviewer": "c", "date": ""}]}"#);

        let cache = fake.make_cache();

        // First call populates cache.
        let r1 = cache.get_or_fetch("gedit");
        assert_eq!(r1.summary.total_reviews, 1);

        // Second call should return same data from cache.
        let r2 = cache.get_or_fetch("gedit");
        assert_eq!(r2.summary.total_reviews, 1);
        assert_eq!(r1.reviews[0].summary, r2.reviews[0].summary);
    }

    #[test]
    fn bl306_cache_unknown_app_returns_default() {
        let fake = FakeOdrsServer::new();
        let cache = fake.make_cache();

        let ratings = cache.get_or_fetch("org.nonexistent.App");
        assert_eq!(ratings.summary.total_reviews, 0);
        assert_eq!(ratings.summary.average, 0.0);
        assert!(ratings.reviews.is_empty());
    }

    #[test]
    fn bl306_review_serde_roundtrip() {
        let review = sample_review(4, "Nice app");
        let json = serde_json::to_string(&review).unwrap();
        let parsed: Review = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, review);
    }

    /// What the real service sends (captured 26 Nov from odrs.gnome.org): rating 0-100, `review_id`, `user_display`, `date_created`
    /// (epoch seconds), `karma_up`/`karma_down`, and the per-app `user_skey`.
    const REAL_FETCH: &str = r#"[
      {"app_id":"org.gnome.Calculator","date_created":1794616616.0,"description":"This is all I need for a desktop calculator.","distro":"Fedora Linux","karma_down":1,"karma_up":4,"locale":"en_US.UTF-8","rating":100,"reported":0,"review_id":685927,"score":31,"summary":"Great Calculator","user_display":"RW","user_hash":"2222222222222222222222222222222222222222","user_skey":"1111111111111111111111111111111111111111","version":"51.0"},
      {"app_id":"org.gnome.Calculator","date_created":1789813560.0,"description":"ok","distro":"Fedora Linux","karma_down":0,"karma_up":0,"locale":"en_US.UTF-8","rating":60,"review_id":685738,"score":3,"summary":"Fine","user_display":"unknown","user_hash":"29a8","user_skey":"1111111111111111111111111111111111111111","version":"51.1"}
    ]"#;

    #[test]
    fn the_real_review_format_is_parsed() {
        let r = parse_odrs_response(REAL_FETCH);
        assert_eq!(r.reviews.len(), 2);
        let a = &r.reviews[0];
        assert_eq!((a.id, a.rating, a.summary.as_str(), a.reviewer.as_str(), a.karma_up, a.karma_down), (685927, 5, "Great Calculator", "RW", 4, 1));
        assert!(a.date.starts_with("2026-"), "the epoch date becomes YYYY-MM-DD: {}", a.date);
        assert_eq!(r.reviews[1].rating, 3, "60 of 100 is three stars");
        assert_eq!(r.user_skey, "1111111111111111111111111111111111111111");
        assert_eq!(r.summary.total_reviews, 2);
    }

    #[test]
    fn the_ratings_endpoint_gives_the_distribution() {
        let sm = parse_ratings_response(r#"{"star0":0,"star1":87,"star2":11,"star3":20,"star4":41,"star5":114,"total":273}"#).unwrap();
        assert_eq!(sm.star_counts, [87, 11, 20, 41, 114]);
        assert_eq!(sm.total_reviews, 273);
        assert!((sm.average - 3.31).abs() < 0.01, "weighted average {}", sm.average);
        assert_eq!(parse_ratings_response(r#"{"star1":0,"star2":0,"star3":0,"star4":0,"star5":0,"total":0}"#).unwrap().total_reviews, 0);
        assert!(parse_ratings_response("[]").is_none());
    }

    #[test]
    fn payloads_match_the_services_api_and_ids_are_tried_both_ways() {
        let f = fetch_payload("org.kde.kalk", &"a".repeat(40));
        assert_eq!(f["app_id"], "org.kde.kalk");
        assert_eq!(f["version"], "unknown", "the service insists on a version");
        assert_eq!(f["limit"], 25);
        let s = submit_payload("org.kde.kalk", "skey", &"b".repeat(40), "", 4, "Nice", "Works well", "robin");
        assert_eq!((s["rating"].as_u64(), s["summary"].as_str(), s["user_display"].as_str(), s["user_skey"].as_str()), (Some(80), Some("Nice"), Some("robin"), Some("skey")));
        assert_eq!(submit_payload("a", "k", "h", "1.0", 9, "x", "", "n")["rating"], 100, "capped at five stars");
        let u = upvote_payload("org.kde.kalk", 42, "skey", &"c".repeat(40));
        assert_eq!((u["review_id"].as_u64(), u["app_id"].as_str()), (Some(42), Some("org.kde.kalk")));
        assert_eq!(id_candidates("org.kde.kalk"), vec!["org.kde.kalk".to_string(), "org.kde.kalk.desktop".to_string()]);
        assert_eq!(id_candidates("x.desktop"), vec!["x.desktop".to_string(), "x".to_string()]);
    }

    #[test]
    fn the_user_hash_is_anonymous_stable_and_forty_hex_digits() {
        let d = tempfile::tempdir().unwrap();
        let old = std::env::var("HOME").ok();
        std::env::set_var("HOME", d.path());
        let a = user_hash();
        let b = user_hash();
        assert_eq!(a, b, "kept after the first time");
        assert_eq!(a.len(), 40);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        if let Some(h) = old {
            std::env::set_var("HOME", h);
        }
    }

    #[test]
    fn a_failed_request_is_offline_and_is_not_repeated_every_frame() {
        let fake = FakeOdrsServer::new();
        let cache = OdrsCache::new_fake(&fake);
        assert_eq!(cache.status("x"), OdrsStatus::Unknown);
        cache.seed_offline("x", "no route");
        cache.request("x"); // does not start another request
        assert_eq!(cache.status("x"), OdrsStatus::Offline("no route".into()));
        cache.seed("y", AppRatings::default());
        assert_eq!(cache.status("y"), OdrsStatus::Ready);
    }
}