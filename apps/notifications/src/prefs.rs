//! What Settings wrote to `~/.config/sankasi/desktop.json` that the daemon honours: the per-app switches
//! (`notification_apps`) and Do Not Disturb (`do_not_disturb`). Before this the Settings toggles were stored and never read.

use std::collections::HashMap;
use std::path::PathBuf;

/// The key Settings and the daemon share for an app: the lowercase app name (or `.desktop` stem) with spaces as `-`.
pub fn app_key(name: &str) -> String {
    let n = name.trim().to_lowercase();
    let n = n.strip_suffix(".desktop").unwrap_or(&n);
    n.split_whitespace().collect::<Vec<_>>().join("-")
}

#[derive(Debug, Default, PartialEq)]
pub struct Prefs {
    pub do_not_disturb: Option<bool>,
    /// BL1828: the Do Not Disturb schedule (`dnd_schedule` in desktop.json: enabled, from, to as "HH:MM", days Mon..Sun).
    pub dnd_schedule: Option<crate::model::DndSchedule>,
    pub apps: HashMap<String, bool>,
    /// BL1830: the per-app options beyond the on/off switch (`notification_app_options` in desktop.json).
    pub options: HashMap<String, AppOptions>,
    /// BL2557: per app, whether its banners are persistent (`banner_style` "persistent") and whether its badges are on.
    pub styles: HashMap<String, AppStyle>,
}

/// BL2557: the part of an app's settings object the toast and the badge count read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppStyle {
    pub persistent: bool,
    pub badges: bool,
}

impl Default for AppStyle {
    fn default() -> Self {
        AppStyle { persistent: false, badges: true }
    }
}

/// BL1830: what Settings lets a person decide per app besides whether it notifies at all (the banner switch above):
/// its sounds, whether it shows on the lock screen, and whether its critical alerts may break through Do Not Disturb.
/// Every option is on unless Settings turned it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppOptions {
    pub sounds: bool,
    pub lock_screen: bool,
    /// The app's lock-screen setting is "redact": it shows on the lock screen as the app and "Notification" only (every notification of it is sensitive).
    pub lock_redact: bool,
    pub critical_override: bool,
}

impl Default for AppOptions {
    fn default() -> Self {
        AppOptions { sounds: true, lock_screen: true, lock_redact: false, critical_override: true }
    }
}

impl Prefs {
    /// Parse desktop.json text; anything unreadable gives empty prefs (nothing muted).
    pub fn parse(text: &str) -> Prefs {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Prefs::default() };
        // BL2557: `notification_apps.<id>` is the object {banners, banner_style, sound, badges, lock_screen}; a plain true/false from before
        // is the banners switch; `sounds` and `lock_screen` of `notification_app_options` (also before) fill what the object leaves out
        let mut apps: HashMap<String, bool> = HashMap::new();
        let mut options: HashMap<String, AppOptions> = HashMap::new();
        let mut styles: HashMap<String, AppStyle> = HashMap::new();
        if let Some(o) = v.get("notification_app_options").and_then(|a| a.as_object()) {
            for (k, v) in o {
                if let Some(v) = v.as_object() {
                    let on = |key: &str| v.get(key).and_then(|b| b.as_bool()).unwrap_or(true);
                    let redact = |key: &str| v.get(key).and_then(|b| b.as_str()) == Some("redact");
                    options.insert(app_key(k), AppOptions { sounds: on("sounds"), lock_screen: on("lock_screen") || redact("lock_screen"), lock_redact: redact("lock_screen"), critical_override: on("critical_override") });
                }
            }
        }
        if let Some(o) = v.get("notification_apps").and_then(|a| a.as_object()) {
            for (k, val) in o {
                let key = app_key(k);
                match val {
                    serde_json::Value::Bool(b) => {
                        apps.insert(key, *b);
                    }
                    serde_json::Value::Object(f) => {
                        let on = |name: &str| f.get(name).and_then(|b| b.as_bool());
                        apps.insert(key.clone(), on("banners").unwrap_or(true));
                        let opt = options.entry(key.clone()).or_default();
                        if let Some(s) = on("sound") {
                            opt.sounds = s;
                        }
                        if let Some(l) = on("lock_screen") {
                            opt.lock_screen = l;
                        }
                        // "redact": on the lock screen, as the app and "Notification" only
                        if f.get("lock_screen").and_then(|b| b.as_str()) == Some("redact") {
                            opt.lock_screen = true;
                            opt.lock_redact = true;
                        }
                        styles.insert(key, AppStyle { persistent: f.get("banner_style").and_then(|s| s.as_str()) == Some("persistent"), badges: on("badges").unwrap_or(true) });
                    }
                    _ => {}
                }
            }
        }
        Prefs { do_not_disturb: v.get("do_not_disturb").and_then(|d| d.as_bool()), dnd_schedule: v.get("dnd_schedule").and_then(parse_schedule), apps, options, styles }
    }

    /// BL1830: the options of `app_name` (all on when Settings never changed them).
    pub fn options_of(&self, app_name: &str) -> AppOptions {
        self.options.get(&app_key(app_name)).copied().unwrap_or_default()
    }

    /// BL2557: the banner style and badge switch of `app_name` (transient, badges on, when Settings never changed them).
    pub fn style_of(&self, app_name: &str) -> AppStyle {
        self.styles.get(&app_key(app_name)).copied().unwrap_or_default()
    }

    /// Whether notifications from `app_name` are switched off (apps not listed are on).
    pub fn muted(&self, app_name: &str) -> bool {
        self.apps.get(&app_key(app_name)).map(|on| !on).unwrap_or(false)
    }
}

/// "HH:MM" to (hour, minute).
fn hhmm(t: &str) -> Option<(u8, u8)> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

fn parse_schedule(v: &serde_json::Value) -> Option<crate::model::DndSchedule> {
    let (start_hour, start_minute) = hhmm(v.get("from")?.as_str()?)?;
    let (end_hour, end_minute) = hhmm(v.get("to")?.as_str()?)?;
    let mut days = [true; 7];
    if let Some(a) = v.get("days").and_then(|d| d.as_array()) {
        for (i, d) in a.iter().take(7).enumerate() {
            days[i] = d.as_bool().unwrap_or(true);
        }
    }
    Some(crate::model::DndSchedule { enabled: v.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false), start_hour, start_minute, end_hour, end_minute, days })
}

pub fn desktop_json_path() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config/sankasi/desktop.json")
}

pub fn load() -> Prefs {
    std::fs::read_to_string(desktop_json_path()).map(|t| Prefs::parse(&t)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_match_the_settings_side() {
        assert_eq!(app_key("Firefox"), "firefox");
        assert_eq!(app_key("Evolution Mail"), "evolution-mail");
        assert_eq!(app_key("org.gnome.Calendar.desktop"), "org.gnome.calendar");
    }

    #[test]
    fn muted_apps_and_dnd_come_from_desktop_json() {
        let p = Prefs::parse(r#"{"do_not_disturb":true,"notification_apps":{"slack":false,"Firefox":true,"Evolution Mail":false}}"#);
        assert_eq!(p.do_not_disturb, Some(true));
        assert!(p.muted("Slack") && p.muted("evolution mail") && !p.muted("Firefox") && !p.muted("unlisted"));
        assert_eq!(Prefs::parse("not json"), Prefs::default());
        assert_eq!(Prefs::parse("{}").do_not_disturb, None);
    }

    #[test]
    fn bl1828_the_schedule_comes_from_desktop_json() {
        let p = Prefs::parse(r#"{"dnd_schedule":{"enabled":true,"from":"22:30","to":"07:15","days":[true,true,false,true,true,true,true]}}"#);
        let s = p.dnd_schedule.expect("schedule");
        assert!(s.enabled);
        assert_eq!((s.start_hour, s.start_minute, s.end_hour, s.end_minute), (22, 30, 7, 15));
        assert_eq!(s.days, [true, true, false, true, true, true, true]);
        assert!(Prefs::parse(r#"{"dnd_schedule":{"enabled":true,"from":"25:00","to":"07:00"}}"#).dnd_schedule.is_none());
        assert!(Prefs::parse("{}").dnd_schedule.is_none());
    }

    #[test]
    fn bl1830_app_options_come_from_desktop_json_and_default_on() {
        let p = Prefs::parse(r#"{"notification_app_options":{"Slack":{"sounds":false},"Mail":{"lock_screen":false,"critical_override":false}}}"#);
        assert_eq!(p.options_of("slack"), AppOptions { sounds: false, lock_screen: true, lock_redact: false, critical_override: true });
        assert_eq!(p.options_of("Mail"), AppOptions { sounds: true, lock_screen: false, lock_redact: false, critical_override: false });
        assert_eq!(p.options_of("unlisted"), AppOptions::default());
        assert!(AppOptions::default().sounds && AppOptions::default().lock_screen && AppOptions::default().critical_override);
    }

    /// BL2557: the per-app object is read (banners, banner_style, sound, badges, lock_screen) and the older forms still are.
    #[test]
    fn bl2557_the_per_app_object_and_the_older_forms_are_read() {
        let p = Prefs::parse(r#"{"notification_apps":{"slack":{"banners":false,"banner_style":"persistent","sound":false,"badges":false,"lock_screen":false},"old":false,"mail":{}},
            "notification_app_options":{"old":{"sounds":false,"critical_override":false},"mail":{"lock_screen":false}}}"#);
        assert!(p.muted("Slack") && p.muted("old") && !p.muted("mail"));
        assert_eq!(p.options_of("slack"), AppOptions { sounds: false, lock_screen: false, lock_redact: false, critical_override: true });
        assert_eq!(p.style_of("slack"), AppStyle { persistent: true, badges: false });
        assert_eq!(p.options_of("old"), AppOptions { sounds: false, lock_screen: true, lock_redact: false, critical_override: false }, "the older options still apply");
        assert_eq!(p.options_of("mail").lock_screen, false, "an object that leaves a key out keeps the older option");
        assert_eq!(p.style_of("mail"), AppStyle::default());
        assert_eq!(p.style_of("unlisted"), AppStyle { persistent: false, badges: true });
    }

    /// BL2622: an app whose lock-screen setting is "redact" shows on the lock screen as sensitive; true and false still mean shown and hidden.
    #[test]
    fn bl2622_the_redact_lock_screen_setting_is_read() {
        let p = Prefs::parse(r#"{"notification_apps":{"bank":{"lock_screen":"redact"},"chat":{"lock_screen":true},"spy":{"lock_screen":false}}}"#);
        let (bank, chat, spy) = (p.options_of("bank"), p.options_of("chat"), p.options_of("spy"));
        assert!(bank.lock_screen && bank.lock_redact, "redact: shown, redacted");
        assert!(chat.lock_screen && !chat.lock_redact);
        assert!(!spy.lock_screen && !spy.lock_redact, "false: hidden altogether");
    }
}
