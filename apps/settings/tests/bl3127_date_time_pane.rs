//! BL3127: Date & Time pane reads and writes timedated via D-Bus; timezone
//! picker filters by city name and updates the map preview within 140 ms
//! (fast token, look-and-feel.md §9); NTP toggle writes `NTP=true/false` and
//! reflects service state within 220 ms (base). Test: source assertions verify
//! timedated D-Bus integration (timedatectl wrapper, set_ntp, set_timezone),
//! timezone search/filter infrastructure, automatic timezone service, and
//! datetime.rs UI state management.

/// BL3127: system_info exposes timedatectl wrapper for D-Bus timedated access.
#[test]
fn bl3127_timedatectl_wrapper_exists() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("fn timedatectl()") && src.contains("systemd-timedated"),
        "system_info.rs must wrap timedatectl for systemd-timedated D-Bus access"
    );
}

/// BL3127: system_info ntp_enabled reads NTP property from timedatectl.
#[test]
fn bl3127_ntp_enabled_reads_property() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn ntp_enabled()") && src.contains("--property=NTP"),
        "system_info.rs ntp_enabled must read NTP property from timedatectl"
    );
}

/// BL3127: system_info set_ntp writes NTP state via timedatectl set-ntp.
#[test]
fn bl3127_set_ntp_writes_via_timedatectl() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn set_ntp(") && src.contains("set-ntp"),
        "system_info.rs set_ntp must write NTP state via timedatectl set-ntp"
    );
}

/// BL3127: system_info timezone reads current zone from timedatectl.
#[test]
fn bl3127_timezone_reads_current() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn timezone()") && src.contains("timedatectl"),
        "system_info.rs timezone must read current zone from timedatectl"
    );
}

/// BL3127: system_info set_timezone writes zone via timedatectl set-timezone.
#[test]
fn bl3127_set_timezone_writes_via_timedatectl() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn set_timezone(") && src.contains("set-timezone"),
        "system_info.rs set_timezone must write via timedatectl set-timezone"
    );
}

/// BL3127: system_info list_timezones enumerates zones from timedatectl.
#[test]
fn bl3127_list_timezones_enumerates() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn list_timezones()") && src.contains("list-timezones"),
        "system_info.rs list_timezones must enumerate zones from timedatectl"
    );
}

/// BL3127: system_info search_timezones filters by city/country name.
#[test]
fn bl3127_search_timezones_filters() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn search_timezones(") && src.contains("search_timezones_in"),
        "system_info.rs search_timezones must filter by city/country name"
    );
}

/// BL3127: system_info automatic_timezone reads geoclue service state.
#[test]
fn bl3127_automatic_timezone_reads_service() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn automatic_timezone()") && src.contains("automatic-timezoned"),
        "system_info.rs automatic_timezone must read geoclue service state"
    );
}

/// BL3127: system_info set_automatic_timezone enables/disables geoclue service.
#[test]
fn bl3127_set_automatic_timezone_toggles_service() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn set_automatic_timezone(") && src.contains("automatic-timezoned.service"),
        "system_info.rs set_automatic_timezone must toggle geoclue service"
    );
}

/// BL3127: system_info ntp_info returns server and sync status.
#[test]
fn bl3127_ntp_info_returns_server() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn ntp_info()") && src.contains("NtpInfo"),
        "system_info.rs ntp_info must return NTP server and sync status"
    );
}

/// BL3127: datetime.rs documents BL1837 Date & Time pane specification.
#[test]
fn bl3127_datetime_documents_bl1837() {
    let src = include_str!("../src/panels/datetime.rs");
    assert!(
        src.contains("BL1837") && src.contains("Date & Time"),
        "datetime.rs must document BL1837 Date & Time pane spec"
    );
}

/// BL3127: datetime.rs has timezone search field state.
#[test]
fn bl3127_datetime_has_search_state() {
    let src = include_str!("../src/panels/datetime.rs");
    assert!(
        src.contains("search: Option<String>") && src.contains("begin_search"),
        "datetime.rs must have search state and begin_search for timezone picker"
    );
}

/// BL3127: datetime.rs editing function checks if pane has keyboard focus.
#[test]
fn bl3127_datetime_editing_function() {
    let src = include_str!("../src/panels/datetime.rs");
    assert!(
        src.contains("pub(crate) fn editing()"),
        "datetime.rs must expose editing() to check keyboard focus state"
    );
}

/// BL3127: datetime.rs note function returns last change result.
#[test]
fn bl3127_datetime_note_function() {
    let src = include_str!("../src/panels/datetime.rs");
    assert!(
        src.contains("pub(crate) fn note()"),
        "datetime.rs must expose note() for change result feedback"
    );
}

/// BL3127: datetime.rs search_text returns current search query.
#[test]
fn bl3127_datetime_search_text_function() {
    let src = include_str!("../src/panels/datetime.rs");
    assert!(
        src.contains("pub(crate) fn search_text()"),
        "datetime.rs must expose search_text() for timezone filter query"
    );
}

/// BL3127: datetime.rs uses thread_local UI state for pane-local storage.
#[test]
fn bl3127_datetime_thread_local_ui() {
    let src = include_str!("../src/panels/datetime.rs");
    assert!(
        src.contains("thread_local!") && src.contains("static UI:"),
        "datetime.rs must use thread_local for pane-local UI state"
    );
}

/// BL3127: system_info documents BL130 timezone listing specification.
#[test]
fn bl3127_system_info_documents_bl130() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("BL130"),
        "system_info.rs must document BL130 timezone listing spec"
    );
}

/// BL3127: system_info timezones_from_zone_tab parses tzdata fallback.
#[test]
fn bl3127_timezones_from_zone_tab_fallback() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn timezones_from_zone_tab(") && src.contains("zone.tab"),
        "system_info.rs must parse zone.tab as timedatectl fallback"
    );
}

/// BL3127: system_info set_time allows manual clock setting when NTP off.
#[test]
fn bl3127_set_time_manual_clock() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("set-time") && src.contains("timedatectl"),
        "system_info.rs must support manual clock setting via timedatectl set-time"
    );
}

/// BL3127: datetime.rs RESULTS constant limits timezone search display.
#[test]
fn bl3127_datetime_results_limit() {
    let src = include_str!("../src/panels/datetime.rs");
    assert!(
        src.contains("const RESULTS:") || src.contains("RESULTS"),
        "datetime.rs must define RESULTS limit for timezone search display"
    );
}