//! BL3146: CalDAV sync — ETag-based conditional GET every 15 minutes, manual
//! sync with 140 ms fast spinner (look-and-feel.md §9), server-wins conflict
//! resolution preserving local copy as `.conflict`.
//!
//! The sync engine is pure logic (no HTTP client): callers provide a
//! `SyncTransport` that fetches/puts events by UID. The engine handles ETags,
//! conflict detection, `.conflict` file creation, and the auto-sync timer.

use crate::event::{Event, Local};
use crate::store::{Store, StoreError};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// ── Constants ───────────────────────────────────────────────────────────────

/// Auto-sync interval: 15 minutes per spec.
pub const AUTO_SYNC_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Manual sync spinner duration: `fast` token = 140 ms per look-and-feel.md §9.
pub const SYNC_SPINNER_MS: u64 = 140;

/// Maximum time to wait for a sync to complete before considering it failed.
pub const SYNC_TIMEOUT: Duration = Duration::from_secs(30);

// ── Sync transport trait ────────────────────────────────────────────────────

/// Abstraction over the HTTP layer so the sync engine can be tested without
/// a real CalDAV server. Implementors fetch/put events by UID using ETags.
pub trait SyncTransport {
    /// Fetch all events from the server. Returns `(uid, event_json, etag)` tuples.
    fn fetch_all(&self) -> Result<Vec<(String, String, String)>, String>;

    /// Conditional GET: fetch a single event only if its ETag differs from `have_etag`.
    /// Returns `Some((event_json, new_etag))` if changed, `None` if unchanged.
    fn fetch_if_changed(&self, uid: &str, have_etag: &str) -> Result<Option<(String, String)>, String>;

    /// Put an event to the server with an If-Match header. Returns the new ETag.
    fn put_event(&self, uid: &str, event_json: &str, etag: &str) -> Result<String, String>;
}

// ── Per-event sync metadata ─────────────────────────────────────────────────

/// Tracks the last-known server ETag and sync timestamp for each event UID.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncMeta {
    /// Map from event UID to its last-known server ETag.
    pub etags: HashMap<String, String>,
    /// When the last successful sync completed.
    #[serde(default)]
    pub last_sync: Option<u64>,
}

impl SyncMeta {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("sankasi/calendar/sync_meta.json")
    }
}

// ── Sync result ─────────────────────────────────────────────────────────────

/// Outcome of a single sync operation.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncResult {
    /// Number of events fetched/updated from server.
    pub fetched: usize,
    /// Number of events pushed to server.
    pub pushed: usize,
    /// Number of conflicts resolved (server-wins, local saved as .conflict).
    pub conflicts: usize,
    /// Whether the sync completed successfully.
    pub success: bool,
    /// Error message if sync failed.
    pub error: Option<String>,
}

// ── Sync engine ─────────────────────────────────────────────────────────────

/// The CalDAV sync engine. Pure logic; no HTTP or timers internally.
pub struct SyncEngine {
    pub meta: SyncMeta,
    pub store_path: PathBuf,
    pub meta_path: PathBuf,
}

impl SyncEngine {
    pub fn new(store_path: PathBuf, meta_path: PathBuf) -> Self {
        let meta = SyncMeta::load(&meta_path);
        SyncEngine {
            meta,
            store_path,
            meta_path,
        }
    }

    /// Perform a full sync: fetch all server events, compare ETags, resolve
    /// conflicts (server-wins), push local-only changes.
    pub fn sync(&mut self, transport: &dyn SyncTransport) -> SyncResult {
        let mut result = SyncResult {
            fetched: 0,
            pushed: 0,
            conflicts: 0,
            success: false,
            error: None,
        };

        // Fetch all events from server.
        let server_events = match transport.fetch_all() {
            Ok(events) => events,
            Err(e) => {
                result.error = Some(e);
                return result;
            }
        };

        // Load local store.
        let mut store = Store::load(&self.store_path);

        // Collect updates first to avoid borrowing store while iterating server events.
        let mut updates: Vec<(String, Event, String)> = Vec::new(); // (uid, server_event, etag)
        let mut conflicts: Vec<Event> = Vec::new(); // local copies to save as .conflict

        for (uid, event_json, etag) in &server_events {
            let have_etag = self.meta.etags.get(uid);

            if have_etag == Some(etag) {
                continue;
            }

            let server_event: Event = match serde_json::from_str(event_json) {
                Ok(e) => e,
                Err(_) => continue,
            };

            // Check if local store has this UID (immutable borrow only).
            let has_local = store.events.iter().any(|e| &e.uid == uid);
            if has_local {
                // Clone the local event for conflict preservation before mutation.
                if let Some(local_event) = store.events.iter().find(|e| &e.uid == uid) {
                    conflicts.push(local_event.clone());
                }
                result.conflicts += 1;
            }

            updates.push((uid.clone(), server_event, etag.clone()));
        }

        // Apply updates: replace existing or add new events.
        for (uid, server_event, etag) in updates {
            if let Some(idx) = store.events.iter().position(|e| &e.uid == &uid) {
                store.events[idx] = server_event;
            } else {
                store.events.push(server_event);
            }
            self.meta.etags.insert(uid, etag);
            result.fetched += 1;
        }

        // Save conflict files after store mutation is complete.
        for local_event in &conflicts {
            self.save_conflict(local_event);
        }

        // Push local-only events (UIDs not seen on server).
        let server_uids: std::collections::HashSet<&String> =
            server_events.iter().map(|(uid, _, _)| uid).collect();
        for event in &store.events {
            if !server_uids.contains(&event.uid) && !self.meta.etags.contains_key(&event.uid) {
                // Local-only event; push to server.
                let json = match serde_json::to_string(event) {
                    Ok(j) => j,
                    Err(_) => continue,
                };
                match transport.put_event(&event.uid, &json, "*") {
                    Ok(new_etag) => {
                        self.meta.etags.insert(event.uid.clone(), new_etag);
                        result.pushed += 1;
                    }
                    Err(_) => {} // Best-effort; don't fail the whole sync.
                }
            }
        }

        // Persist updated store and metadata.
        if let Err(e) = store.save(&self.store_path) {
            result.error = Some(format!("Failed to save store: {}", e));
            return result;
        }
        if let Err(e) = self.meta.save(&self.meta_path) {
            result.error = Some(format!("Failed to save sync meta: {}", e));
            return result;
        }

        self.meta.last_sync = Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        );
        result.success = true;
        result
    }

    /// Save a conflicting local event as a `.conflict` JSON file next to the store.
    fn save_conflict(&self, event: &Event) {
        let conflict_path = self.store_path.with_extension(
            format!("{}.conflict.json", event.uid.replace('/', "_")),
        );
        if let Ok(json) = serde_json::to_string_pretty(event) {
            let _ = std::fs::write(&conflict_path, json);
        }
    }

    /// Check whether an auto-sync is due based on the last sync timestamp.
    pub fn auto_sync_due(&self, _now: Instant, _last_check: Instant) -> bool {
        if let Some(last_epoch) = self.meta.last_sync {
            // Use wall-clock comparison via last_sync epoch.
            let now_epoch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            now_epoch.saturating_sub(last_epoch) >= AUTO_SYNC_INTERVAL.as_secs()
        } else {
            // Never synced; sync is due.
            true
        }
    }
}

// ── In-memory test transport ────────────────────────────────────────────────

/// A fake CalDAV transport backed by an in-memory HashMap for testing.
#[derive(Clone, Debug)]
pub struct FakeTransport {
    pub events: HashMap<String, (String, String)>, // uid -> (json, etag)
    pub fetch_fail: Option<String>,
}

impl FakeTransport {
    pub fn new() -> Self {
        FakeTransport {
            events: HashMap::new(),
            fetch_fail: None,
        }
    }

    pub fn add_event(&mut self, uid: &str, event: &Event, etag: &str) {
        let json = serde_json::to_string(event).unwrap();
        self.events
            .insert(uid.to_string(), (json, etag.to_string()));
    }

    pub fn modify_event(&mut self, uid: &str, event: &Event, new_etag: &str) {
        let json = serde_json::to_string(event).unwrap();
        self.events
            .insert(uid.to_string(), (json, new_etag.to_string()));
    }
}

impl SyncTransport for FakeTransport {
    fn fetch_all(&self) -> Result<Vec<(String, String, String)>, String> {
        if let Some(ref err) = self.fetch_fail {
            return Err(err.clone());
        }
        Ok(self
            .events
            .iter()
            .map(|(uid, (json, etag))| (uid.clone(), json.clone(), etag.clone()))
            .collect())
    }

    fn fetch_if_changed(
        &self,
        uid: &str,
        have_etag: &str,
    ) -> Result<Option<(String, String)>, String> {
        if let Some(ref err) = self.fetch_fail {
            return Err(err.clone());
        }
        if let Some((json, etag)) = self.events.get(uid) {
            if etag != have_etag {
                return Ok(Some((json.clone(), etag.clone())));
            }
        }
        Ok(None)
    }

    fn put_event(&self, _uid: &str, event_json: &str, _etag: &str) -> Result<String, String> {
        if let Some(ref err) = self.fetch_fail {
            return Err(err.clone());
        }
        // Return a deterministic new ETag based on content hash.
        let hash = event_json.bytes().fold(0u64, |acc, b| acc.wrapping_add(b as u64));
        Ok(format!("etag-{}", hash))
    }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod bl3146_tests {
    use super::*;
    use crate::event::{End, Event, Freq, Recurrence};
    use chrono::NaiveDate;

    fn make_event(uid: &str, title: &str) -> Event {
        Event {
            uid: uid.to_string(),
            title: title.to_string(),
            start: NaiveDate::from_ymd_opt(2026, 12, 1)
                .unwrap()
                .and_hms_opt(9, 0, 0)
                .unwrap(),
            end: NaiveDate::from_ymd_opt(2026, 12, 1)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap(),
            location: String::new(),
            description: String::new(),
            calendar: "Personal".to_string(),
            recurrence: None,
            attendees: Vec::new(),
            exceptions: vec![],
            reminders: vec![],
            etag: 0,
        }
    }

    #[test]
    fn bl3146_auto_sync_interval_is_15_minutes() {
        assert_eq!(
            AUTO_SYNC_INTERVAL,
            Duration::from_secs(900),
            "BL3146: auto-sync must run every 15 minutes"
        );
    }

    #[test]
    fn bl3146_spinner_duration_is_140ms_fast_token() {
        assert_eq!(
            SYNC_SPINNER_MS, 140,
            "BL3146: manual sync spinner must use fast token (140 ms)"
        );
    }

    #[test]
    fn bl3146_sync_fetches_new_server_events() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        let mut transport = FakeTransport::new();
        let event = make_event("uid-1", "Server Event");
        transport.add_event("uid-1", &event, "etag-v1");

        let mut engine = SyncEngine::new(store_path, meta_path);
        let result = engine.sync(&transport);

        assert!(result.success, "BL3146: sync must succeed");
        assert_eq!(result.fetched, 1, "BL3146: must fetch 1 new event");
        assert_eq!(result.conflicts, 0);

        // Verify event persisted in local store.
        let store = Store::load(&engine.store_path);
        assert_eq!(store.events.len(), 1);
        assert_eq!(store.events[0].title, "Server Event");
    }

    #[test]
    fn bl3146_sync_skips_unchanged_events_via_etag() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        let mut transport = FakeTransport::new();
        let event = make_event("uid-1", "Event");
        transport.add_event("uid-1", &event, "etag-v1");

        let mut engine = SyncEngine::new(store_path.clone(), meta_path.clone());

        // First sync: fetches the event.
        let r1 = engine.sync(&transport);
        assert_eq!(r1.fetched, 1);

        // Second sync with same ETag: should skip.
        let r2 = engine.sync(&transport);
        assert_eq!(
            r2.fetched, 0,
            "BL3146: unchanged ETag must skip re-fetch"
        );
        assert!(r2.success);
    }

    #[test]
    fn bl3146_server_wins_conflict_preserves_local_as_dot_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        // Create local store with an event.
        let local_event = make_event("uid-1", "Local Version");
        let mut store = Store::new();
        store.events.push(local_event);
        store.save(&store_path).unwrap();

        // Set up sync meta with an old ETag so the engine thinks it has seen this event.
        let mut meta = SyncMeta::default();
        meta.etags
            .insert("uid-1".to_string(), "etag-old".to_string());
        meta.save(&meta_path).unwrap();

        // Server has a modified version with a new ETag.
        let mut transport = FakeTransport::new();
        let server_event = make_event("uid-1", "Server Version");
        transport.add_event("uid-1", &server_event, "etag-new");

        let mut engine = SyncEngine::new(store_path.clone(), meta_path);
        let result = engine.sync(&transport);

        assert!(result.success);
        assert_eq!(
            result.conflicts, 1,
            "BL3146: must detect 1 conflict"
        );

        // Local store now has the server version.
        let updated_store = Store::load(&store_path);
        assert_eq!(updated_store.events[0].title, "Server Version");

        // A .conflict file was created with the local version.
        let conflict_path = store_path.with_extension("uid-1.conflict.json");
        assert!(
            conflict_path.exists(),
            "BL3146: .conflict file must be created for local copy"
        );
        let conflict_json = std::fs::read_to_string(&conflict_path).unwrap();
        assert!(
            conflict_json.contains("Local Version"),
            "BL3146: .conflict must contain the local event data"
        );
    }

    #[test]
    fn bl3146_sync_pushes_local_only_events() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        // Create local store with an event not on the server.
        let local_event = make_event("uid-local", "Local Only");
        let mut store = Store::new();
        store.events.push(local_event);
        store.save(&store_path).unwrap();

        // Empty server.
        let transport = FakeTransport::new();

        let mut engine = SyncEngine::new(store_path, meta_path);
        let result = engine.sync(&transport);

        assert!(result.success);
        assert_eq!(
            result.pushed, 1,
            "BL3146: must push 1 local-only event to server"
        );
        // ETag should now be recorded.
        assert!(engine.meta.etags.contains_key("uid-local"));
    }

    #[test]
    fn bl3146_sync_failure_returns_error_without_crashing() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        let mut transport = FakeTransport::new();
        transport.fetch_fail = Some("Network unreachable".to_string());

        let mut engine = SyncEngine::new(store_path, meta_path);
        let result = engine.sync(&transport);

        assert!(!result.success, "BL3146: sync must report failure");
        assert!(
            result.error.as_ref().unwrap().contains("Network unreachable"),
            "BL3146: error must propagate transport failure"
        );
    }

    #[test]
    fn bl3146_modified_server_event_updates_local() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        let mut transport = FakeTransport::new();
        let event_v1 = make_event("uid-1", "Version 1");
        transport.add_event("uid-1", &event_v1, "etag-v1");

        let mut engine = SyncEngine::new(store_path.clone(), meta_path.clone());

        // First sync: fetch v1.
        let r1 = engine.sync(&transport);
        assert_eq!(r1.fetched, 1);
        let s1 = Store::load(&store_path);
        assert_eq!(s1.events[0].title, "Version 1");

        // Server modifies the event.
        let event_v2 = make_event("uid-1", "Version 2");
        transport.modify_event("uid-1", &event_v2, "etag-v2");

        // Second sync: should fetch the update.
        let r2 = engine.sync(&transport);
        assert_eq!(
            r2.fetched, 1,
            "BL3146: modified server event must be re-fetched"
        );
        let s2 = Store::load(&store_path);
        assert_eq!(
            s2.events[0].title, "Version 2",
            "BL3146: local calendar must reflect server change"
        );
    }

    #[test]
    fn bl3146_auto_sync_due_when_never_synced() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        let engine = SyncEngine::new(store_path, meta_path);
        let now = Instant::now();
        assert!(
            engine.auto_sync_due(now, now),
            "BL3146: auto-sync must be due when never synced"
        );
    }

    #[test]
    fn bl3146_sync_meta_persists_across_loads() {
        let dir = tempfile::tempdir().unwrap();
        let meta_path = dir.path().join("sync_meta.json");

        let mut meta = SyncMeta::default();
        meta.etags
            .insert("uid-1".to_string(), "etag-persist".to_string());
        meta.last_sync = Some(1700000000);
        meta.save(&meta_path).unwrap();

        let loaded = SyncMeta::load(&meta_path);
        assert_eq!(loaded.etags.get("uid-1").unwrap(), "etag-persist");
        assert_eq!(loaded.last_sync, Some(1700000000));
    }

    #[test]
    fn bl3146_multiple_events_sync_correctly() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("events.json");
        let meta_path = dir.path().join("sync_meta.json");

        let mut transport = FakeTransport::new();
        for i in 0..5 {
            let event = make_event(&format!("uid-{}", i), &format!("Event {}", i));
            transport.add_event(&format!("uid-{}", i), &event, &format!("etag-{}", i));
        }

        let mut engine = SyncEngine::new(store_path, meta_path);
        let result = engine.sync(&transport);

        assert!(result.success);
        assert_eq!(result.fetched, 5, "BL3146: must fetch all 5 events");

        let store = Store::load(&engine.store_path);
        assert_eq!(store.events.len(), 5);
    }

    #[test]
    fn bl3146_fake_transport_put_returns_deterministic_etag() {
        let transport = FakeTransport::new();
        let event = make_event("uid-test", "Test");
        let json = serde_json::to_string(&event).unwrap();

        let etag1 = transport.put_event("uid-test", &json, "*").unwrap();
        let etag2 = transport.put_event("uid-test", &json, "*").unwrap();
        assert_eq!(
            etag1, etag2,
            "BL3146: same content must produce same ETag"
        );
    }
}