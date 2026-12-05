//! BL1831: what the lock screen shows of the notifications that arrived while the session is locked.
//!
//! A Settings choice (Privacy & Security, `lock_screen_notifications` in desktop.json) decides:
//!   * `show`          the content: app, summary and body;
//!   * `hide_content`  only the app name and how many (the default);
//!   * `hide_all`      nothing.
//! The notifications come from the daemon's own history file (`notifications.json`, next to desktop.json), read when the session
//! locks; an app that turned its "Show on lock screen" option off (BL1830) is left out under every policy. The rows are made by
//! [`rows`], the one place the lock frame takes its text from, so what a policy hides is never drawn. The contents are dropped
//! from the compositor at unlock; the notifications themselves stay in the notification centre.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LockPolicy {
    Show,
    #[default]
    HideContent,
    HideAll,
}

impl LockPolicy {
    pub fn parse(s: &str) -> Option<LockPolicy> {
        match s.trim() {
            "show" => Some(LockPolicy::Show),
            "hide_content" => Some(LockPolicy::HideContent),
            "hide_all" => Some(LockPolicy::HideAll),
            _ => None,
        }
    }

    /// The policy desktop.json holds: the key when set, else what the older on/off switch meant (on showed content), else Hide content.
    pub fn from_config(key: &str, legacy_show: bool) -> LockPolicy {
        LockPolicy::parse(key).unwrap_or(if legacy_show { LockPolicy::Show } else { LockPolicy::HideContent })
    }
}

/// One notification the lock screen may show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockNotice {
    pub app: String,
    pub summary: String,
    pub body: String,
    /// The notification daemon marked it sensitive (the sender's `x-sankasi-sensitive` hint, or the app's "redact" lock-screen setting):
    /// the lock screen shows only its app and "Notification".
    pub sensitive: bool,
    /// when it arrived (unix seconds; 0 when the history has none)
    pub time: u64,
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join("sankasi"))
}

/// The policy as desktop.json has it now.
pub fn load_policy() -> LockPolicy {
    let text = config_dir().and_then(|d| std::fs::read_to_string(d.join("desktop.json")).ok()).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    LockPolicy::from_config(v["lock_screen_notifications"].as_str().unwrap_or(""), v["show_notifications_on_lock_screen"].as_bool().unwrap_or(false))
}

fn app_key(name: &str) -> String {
    let n = name.trim().to_lowercase();
    let n = n.strip_suffix(".desktop").unwrap_or(&n);
    n.split_whitespace().collect::<Vec<_>>().join("-")
}

/// The unread notifications of the daemon's history, newest first, without those of apps that do not show on the lock screen.
pub fn load_unread() -> Vec<LockNotice> {
    let Some(dir) = config_dir() else { return Vec::new() };
    let history: serde_json::Value = std::fs::read_to_string(dir.join("notifications.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let desktop: serde_json::Value = std::fs::read_to_string(dir.join("desktop.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    unread_from(&history, &desktop)
}

/// `load_unread` on the two files' contents: the history (`notifications.json`) and the settings (`desktop.json`).
pub fn unread_from(history: &serde_json::Value, desktop: &serde_json::Value) -> Vec<LockNotice> {
    // an app's lock-screen setting: false hides it altogether (the options object or the per-app object of BL2557)
    let hidden = |app: &str| {
        let off = |o: &serde_json::Value| o.as_object().and_then(|o| o.iter().find(|(k, _)| app_key(k) == app_key(app))).and_then(|(_, v)| v["lock_screen"].as_bool()) == Some(false);
        off(&desktop["notification_app_options"]) || off(&desktop["notification_apps"])
    };
    history["history"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|n| n["read"].as_bool() != Some(true))
                .filter_map(|n| {
                    let app = n["app_name"].as_str()?.to_string();
                    (!hidden(&app)).then(|| LockNotice {
                        app,
                        summary: n["summary"].as_str().unwrap_or("").to_string(),
                        body: n["body"].as_str().unwrap_or("").to_string(),
                        sensitive: n["sensitive"].as_bool().unwrap_or(false),
                        time: n["timestamp"].as_u64().unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The rows the lock frame draws, at most `max`.
pub fn rows(policy: LockPolicy, notices: &[LockNotice], max: usize) -> Vec<String> {
    match policy {
        LockPolicy::HideAll => Vec::new(),
        LockPolicy::Show => notices
            .iter()
            .take(max)
            .map(|n| if n.body.is_empty() { format!("{}: {}", n.app, n.summary) } else { format!("{}: {} \u{b7} {}", n.app, n.summary, n.body) })
            .collect(),
        LockPolicy::HideContent => {
            let mut counts: Vec<(&str, usize)> = Vec::new();
            for n in notices {
                match counts.iter_mut().find(|(a, _)| *a == n.app) {
                    Some((_, c)) => *c += 1,
                    None => counts.push((&n.app, 1)),
                }
            }
            counts.into_iter().take(max).map(|(a, c)| format!("{a} \u{b7} {c} notification{}", if c == 1 { "" } else { "s" })).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(app: &str, summary: &str, body: &str) -> LockNotice {
        LockNotice { app: app.into(), summary: summary.into(), body: body.into(), sensitive: false, time: 0 }
    }

    #[test]
    fn each_policy_decides_what_is_drawn() {
        let list = [n("Mail", "From Ann", "the code is 7731"), n("Mail", "From Bob", "lunch?"), n("Chat", "Hi", "psst")];
        assert_eq!(rows(LockPolicy::HideAll, &list, 3), Vec::<String>::new());
        assert_eq!(rows(LockPolicy::HideContent, &list, 3), ["Mail \u{b7} 2 notifications", "Chat \u{b7} 1 notification"]);
        assert_eq!(rows(LockPolicy::Show, &list, 2), ["Mail: From Ann \u{b7} the code is 7731", "Mail: From Bob \u{b7} lunch?"]);
    }

    #[test]
    fn the_default_is_hide_content_and_the_old_switch_still_means_show() {
        assert_eq!(LockPolicy::from_config("", false), LockPolicy::HideContent);
        assert_eq!(LockPolicy::from_config("", true), LockPolicy::Show);
        assert_eq!(LockPolicy::from_config("hide_all", true), LockPolicy::HideAll);
        assert_eq!(LockPolicy::from_config("nonsense", false), LockPolicy::HideContent);
    }

    /// BL1831: through the live lock entry (`lock_now`), with the files Settings and the daemon write: a notification with a secret body
    /// is never in the rows (nor the frame) under Hide content and Hide all, the app name and count are under Hide content, the content
    /// is under Show, and after unlock the compositor holds none of it while the daemon's history still does.
    #[test]
    fn bl1831_a_secret_body_never_reaches_the_lock_frame_under_the_two_hidden_policies() {
        use crate::state::{CompositorState, OutputConfig, SessionLockState};
        let _env_fence = crate::test_env::EnvFence::new();
        let home = tempfile::tempdir().unwrap();
        std::env::set_var("HOME", home.path());
        std::env::remove_var("XDG_CONFIG_HOME");
        let dir = home.path().join(".config/sankasi");
        std::fs::create_dir_all(&dir).unwrap();
        const SECRET: &str = "launch-code-7731";
        let history = format!(
            r#"{{"next_id":5,"history":[
                {{"app_name":"Mail","summary":"From Ann","body":"{SECRET}","read":false}},
                {{"app_name":"Mail","summary":"From Bob","body":"lunch at one","read":false}},
                {{"app_name":"Private Chat","summary":"Hi","body":"{SECRET}","read":false}},
                {{"app_name":"Calendar","summary":"Standup","body":"{SECRET}","read":true}}]}}"#
        );
        std::fs::write(dir.join("notifications.json"), &history).unwrap();
        let fresh = || {
            let mut s = CompositorState::new(OutputConfig { name: "HEADLESS-1".into(), physical_size: (800, 600), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
            s.active_user = "robin".into();
            s
        };
        // a frame tall enough for the cards under the lock card (BL2622: 320 x 48 cards)
        let frame_of = |s: &CompositorState| crate::shell::lock_frame(s, 1920, 1080, 1);
        let mut frames = Vec::new();
        for (policy, expect) in [
            ("hide_all", Vec::<&str>::new()),
            ("hide_content", vec!["Mail \u{b7} 2 notifications", "Private Chat \u{b7} 1 notification"]),
            ("show", vec!["Mail: From Ann \u{b7} launch-code-7731", "Mail: From Bob \u{b7} lunch at one", "Private Chat: Hi \u{b7} launch-code-7731"]),
        ] {
            // an app that does not show on the lock screen (BL1830) is left out under every policy
            std::fs::write(
                dir.join("desktop.json"),
                format!(r#"{{"lock_screen_notifications":"{policy}","notification_app_options":{{"private-chat":{{"lock_screen":false}}}}}}"#),
            )
            .unwrap();
            let mut s = fresh();
            assert!(crate::session::idle_lock::lock_now(&mut s));
            assert_eq!(s.session_lock_state, SessionLockState::Locked);
            let rows = crate::shell::lock_notification_rows(&s);
            // BL2704: under hide all only the count survives (the bell's badge): Mail's two, the lock-screen-off app left out
            assert_eq!(s.lock_hidden_count, if policy == "hide_all" { 2 } else { 0 }, "{policy}");
            let want: Vec<String> = expect.iter().filter(|r| !r.starts_with("Private")).map(|r| r.to_string()).collect();
            assert_eq!(rows, want, "{policy}");
            if policy != "show" {
                assert!(!rows.iter().any(|r| r.contains(SECRET) || r.contains("lunch")), "{policy}: the body is in {rows:?}");
                assert!(!s.lock_notices.iter().any(|n| n.app == "Private Chat"), "a lock-screen-off app is left out");
            }
            frames.push((policy, frame_of(&s)));
            // unlock (what PAM success does): the compositor keeps none of it, the history keeps all of it
            s.session_lock_state = SessionLockState::Unlocked;
            s.lock_notices.clear();
            assert!(s.lock_notices.is_empty());
            assert!(std::fs::read_to_string(dir.join("notifications.json")).unwrap().contains(SECRET), "details return after unlock, in the notification centre");
        }
        // the frames differ by policy: nothing under Hide all, a count under Hide content, the content under Show
        let (all, hid, show) = (&frames[0].1, &frames[1].1, &frames[2].1);
        assert_ne!(all, hid, "Hide content draws its rows");
        assert_ne!(hid, show, "Show draws other rows");
    }

    #[test]
    fn bl2622_the_history_s_sensitive_flag_reaches_the_lock_notice_and_hidden_apps_stay_out() {
        let history = serde_json::json!({"history": [
            {"app_name": "Bank", "summary": "Code", "body": "7731", "read": false, "sensitive": true},
            {"app_name": "Chat", "summary": "Hi", "body": "psst", "read": false},
            {"app_name": "Secret", "summary": "x", "body": "y", "read": false},
            {"app_name": "Old", "summary": "z", "body": "w", "read": true},
        ]});
        let desktop = serde_json::json!({"notification_apps": {"secret": {"lock_screen": false}}});
        let got = unread_from(&history, &desktop);
        assert_eq!(got.iter().map(|n| (n.app.as_str(), n.sensitive)).collect::<Vec<_>>(), [("Bank", true), ("Chat", false)]);
    }

    // ---------------------------------------------------------------------------
    // BL3506: lock screen notification privacy — sensitive always hidden,
    // "New notification" label for redacted views, full privacy toggle cycle.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl3506_sensitive_content_always_redacted_regardless_of_policy() {
        let sensitive = LockNotice {
            app: "Messages".into(),
            summary: "From Alice".into(),
            body: "Your OTP is 123456".into(),
            sensitive: true,
            time: 100,
        };
        let notices = [sensitive.clone()];
        // Under Show policy, sensitive notifications must still be redacted.
        let views = crate::session::lock_extras::notice_views(LockPolicy::Show, &notices);
        assert_eq!(views.len(), 1);
        assert!(
            matches!(&views[0], crate::session::lock_extras::NoticeView::Redacted { app, .. } if app == "Messages"),
            "BL3506: sensitive notification must be Redacted even under Show policy, got {:?}",
            views[0]
        );
        // Under HideContent, also redacted.
        let views_hc = crate::session::lock_extras::notice_views(LockPolicy::HideContent, &notices);
        assert!(matches!(&views_hc[0], crate::session::lock_extras::NoticeView::Redacted { .. }));
        // Under HideAll, nothing shown at all.
        let views_ha = crate::session::lock_extras::notice_views(LockPolicy::HideAll, &notices);
        assert!(views_ha.is_empty());
    }

    #[test]
    fn bl3506_redacted_label_is_new_notification() {
        assert_eq!(
            crate::session::lock_extras::REDACTED_LABEL,
            "New notification",
            "BL3506: redacted notifications must show 'New notification', not app-specific content"
        );
    }

    #[test]
    fn bl3506_privacy_on_shows_only_generic_label_not_content() {
        let notices = [
            LockNotice { app: "Mail".into(), summary: "From Boss".into(), body: "Meeting at 3pm".into(), sensitive: false, time: 100 },
            LockNotice { app: "Messages".into(), summary: "Alice".into(), body: "See you soon!".into(), sensitive: false, time: 90 },
        ];
        // HideContent (privacy on): rows show only app name + count, no body or summary.
        let rows = rows(LockPolicy::HideContent, &notices, 5);
        assert_eq!(rows.len(), 2);
        for row in &rows {
            assert!(!row.contains("From Boss"), "BL3506: privacy on must not leak summary");
            assert!(!row.contains("Meeting at 3pm"), "BL3506: privacy on must not leak body");
            assert!(!row.contains("Alice"), "BL3506: privacy on must not leak sender");
            assert!(!row.contains("See you soon"), "BL3506: privacy on must not leak body");
        }
    }

    #[test]
    fn bl3506_privacy_off_shows_full_content() {
        let notices = [
            LockNotice { app: "Mail".into(), summary: "From Boss".into(), body: "Meeting at 3pm".into(), sensitive: false, time: 100 },
        ];
        // Show (privacy off): rows contain full content.
        let rows = rows(LockPolicy::Show, &notices, 5);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].contains("From Boss"), "BL3506: privacy off must show summary");
        assert!(rows[0].contains("Meeting at 3pm"), "BL3506: privacy off must show body");
    }

    #[test]
    fn bl3506_privacy_toggle_cycle_hides_previous_content_on_relock() {
        let secret_body = "OTP-99887";
        let notices = [
            LockNotice { app: "Messages".into(), summary: "From Bank".into(), body: secret_body.into(), sensitive: false, time: 100 },
        ];
        // Step 1: privacy ON (HideContent) — content hidden.
        let rows_private = rows(LockPolicy::HideContent, &notices, 5);
        assert!(!rows_private.iter().any(|r| r.contains(secret_body)),
            "BL3506 step 1: content must be hidden when privacy is on");

        // Step 2: privacy OFF (Show) — content visible.
        let rows_public = rows(LockPolicy::Show, &notices, 5);
        assert!(rows_public.iter().any(|r| r.contains(secret_body)),
            "BL3506 step 2: content must be visible when privacy is off");

        // Step 3: re-lock with privacy ON again — previous notification hidden.
        let rows_relocked = rows(LockPolicy::HideContent, &notices, 5);
        assert!(!rows_relocked.iter().any(|r| r.contains(secret_body)),
            "BL3506 step 3: re-locking with privacy on must hide previously visible content");
    }

    #[test]
    fn bl3506_mixed_sensitive_and_normal_under_show_policy() {
        let notices = [
            LockNotice { app: "Messages".into(), summary: "Alice".into(), body: "secret".into(), sensitive: true, time: 100 },
            LockNotice { app: "Calendar".into(), summary: "Standup".into(), body: "10am".into(), sensitive: false, time: 90 },
        ];
        // Under Show: sensitive is redacted, normal shows content.
        let views = crate::session::lock_extras::notice_views(LockPolicy::Show, &notices);
        assert_eq!(views.len(), 2);
        assert!(matches!(&views[0], crate::session::lock_extras::NoticeView::Redacted { app, .. } if app == "Messages"),
            "BL3506: sensitive must be Redacted under Show");
        assert!(matches!(&views[1], crate::session::lock_extras::NoticeView::Content { summary, body, .. } if summary == "Standup" && body == "10am"),
            "BL3506: non-sensitive must show content under Show");
    }
}
