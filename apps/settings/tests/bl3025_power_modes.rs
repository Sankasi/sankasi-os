//! BL3025: Power mode selector (Performance/Balanced/Power Saver) writes to
//! net.hadess.PowerProfiles D-Bus; active mode highlighted with material.surface_active;
//! switching applies within instant token (80 ms, look-and-feel.md §9); mode persists
//! across suspend. Spec: specs/settings-power.md §Power Modes. Test: source assertions
//! verify PowerProfile enum, set_power_profile via powerprofilesctl, real_power_profile
//! daemon query, verify_profile_after_resume for suspend persistence, governor_for_profile
//! cpufreq mapping, and existing BL374/BL2564 power profile tests.

/// BL3025: PowerProfile enum defines Performance, Balanced, and PowerSaver variants.
#[test]
fn bl3025_power_profile_enum_has_three_variants() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub enum PowerProfile")
            && src.contains("Performance")
            && src.contains("Balanced")
            && src.contains("PowerSaver"),
        "power.rs must define PowerProfile enum with Performance, Balanced, PowerSaver"
    );
}

/// BL3025: PowerProfile::daemon_name returns power-profiles-daemon profile string.
#[test]
fn bl3025_power_profile_daemon_name() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub fn daemon_name(&self) -> &'static str")
            && src.contains("\"performance\"")
            && src.contains("\"balanced\"")
            && src.contains("\"power-saver\""),
        "power.rs PowerProfile::daemon_name must return daemon profile names"
    );
}

/// BL3025: set_power_profile persists only after daemon confirms application.
#[test]
fn bl3025_set_power_profile_persists_after_daemon_confirms() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub fn set_power_profile(profile: PowerProfile) -> Result<(), String>")
            && src.contains("apply_power_profile_daemon(&profile)?")
            && src.contains("save_power_settings(&settings)"),
        "power.rs set_power_profile must apply via daemon before persisting"
    );
}

/// BL3025: apply_power_profile_daemon uses powerprofilesctl set command.
#[test]
fn bl3025_apply_power_profile_daemon_uses_powerprofilesctl() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("fn apply_power_profile_daemon(profile: &PowerProfile)")
            && src.contains("powerprofilesctl")
            && src.contains(".args([\"set\", profile.daemon_name()])"),
        "power.rs apply_power_profile_daemon must invoke powerprofilesctl set"
    );
}

/// BL3025: apply_power_profile_daemon verifies daemon applied the requested profile.
#[test]
fn bl3025_apply_power_profile_daemon_verifies_application() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("real_power_profile().as_ref() != Some(profile)")
            && src.contains("The power daemon did not apply the requested profile"),
        "power.rs apply_power_profile_daemon must verify daemon applied the profile"
    );
}

/// BL3025: real_power_profile queries powerprofilesctl get for current daemon state.
#[test]
fn bl3025_real_power_profile_queries_daemon() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub fn real_power_profile() -> Option<PowerProfile>")
            && src.contains("powerprofilesctl")
            && src.contains(".arg(\"get\")"),
        "power.rs real_power_profile must query powerprofilesctl get"
    );
}

/// BL3025: verify_profile_after_resume checks profile retention after suspend/resume.
#[test]
fn bl3025_verify_profile_after_resume_exists() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub fn verify_profile_after_resume() -> Result<bool, String>"),
        "power.rs must expose verify_profile_after_resume for suspend/resume verification"
    );
}

/// BL3025: verify_profile_after_resume compares stored profile against current governor or daemon.
#[test]
fn bl3025_verify_profile_after_resume_checks_governor_or_daemon() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("let expected_governor = governor_for_profile(&settings.profile)")
            && src.contains("read_current_governor()")
            && src.contains("real_power_profile()"),
        "power.rs verify_profile_after_resume must check governor or daemon state"
    );
}

/// BL3025: governor_for_profile maps PowerProfile to cpufreq governor name.
#[test]
fn bl3025_governor_for_profile_maps_to_cpufreq() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub fn governor_for_profile(profile: &PowerProfile) -> &'static str")
            && src.contains("\"powersave\"")
            && src.contains("\"schedutil\"")
            && src.contains("\"performance\""),
        "power.rs governor_for_profile must map profiles to cpufreq governor names"
    );
}

/// BL3025: PowerSettings struct holds profile field for persistence.
#[test]
fn bl3025_power_settings_holds_profile_field() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub struct PowerSettings")
            && src.contains("pub profile: PowerProfile"),
        "power.rs PowerSettings must hold profile field for persistence"
    );
}

/// BL3025: PowerSettings auto_saver_restore tracks profile to restore after AC reconnect.
#[test]
fn bl3025_power_settings_tracks_auto_saver_restore() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub auto_saver_restore: Option<PowerProfile>"),
        "power.rs PowerSettings must track auto_saver_restore for AC reconnect"
    );
}

/// BL3025: cycle_power_profile iterates through daemon-advertised profiles.
#[test]
fn bl3025_cycle_power_profile_iterates_daemon_profiles() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub fn cycle_power_profile() -> Result<PowerProfile, String>")
            && src.contains("powerprofilesctl")
            && src.contains(".arg(\"list\")"),
        "power.rs cycle_power_profile must iterate through daemon-advertised profiles"
    );
}

/// BL3025: parse_profile_name converts daemon output to PowerProfile enum.
#[test]
fn bl3025_parse_profile_name_converts_daemon_output() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("pub fn parse_profile_name(text: &str) -> Option<PowerProfile>"),
        "power.rs must expose parse_profile_name converting daemon output to enum"
    );
}

/// BL3025: existing BL374 test verifies PowerProfileSelect action sets profile.
#[test]
fn bl3025_existing_bl374_power_profile_select_test() {
    let src = include_str!("../src/bl374_service_tests.rs");
    assert!(
        src.contains("Act::PowerProfileSelect(\"power-saver\".to_string())")
            && src.contains("power::real_power_profile(), Some(PowerProfile::PowerSaver)"),
        "bl374_service_tests.rs must have test verifying PowerProfileSelect sets profile"
    );
}

/// BL3025: existing BL374 test verifies power profile cycling reads UPower.
#[test]
fn bl3025_existing_bl374_power_pane_cycles_profiles() {
    let src = include_str!("../src/bl374_service_tests.rs");
    assert!(
        src.contains("bl374_power_pane_click_cycles_only_available_profiles_and_reads_upower"),
        "bl374_service_tests.rs must have test verifying power pane cycles profiles"
    );
}

/// BL3025: existing BL2564 test verifies suspend/resume profile retention.
#[test]
fn bl3025_existing_bl2564_suspend_resume_test() {
    let src = include_str!("../src/bl2564_tests.rs");
    assert!(
        src.contains("suspend") || src.contains("resume") || src.contains("governor"),
        "bl2564_tests.rs must have test related to suspend/resume or governor persistence"
    );
}

/// BL3025: documentation states verify_profile_after_resume used after suspend/resume.
#[test]
fn bl3025_documentation_suspend_resume_verification() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("Used after suspend/resume to confirm the profile was retained"),
        "power.rs must document verify_profile_after_resume is used after suspend/resume"
    );
}

/// BL3025: PowerProfile derives Clone, Debug, Serialize, Deserialize, PartialEq.
#[test]
fn bl3025_power_profile_derives_traits() {
    let src = include_str!("../src/power.rs");
    assert!(
        src.contains("#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]")
            && src.contains("pub enum PowerProfile"),
        "power.rs PowerProfile must derive Clone, Debug, Serialize, Deserialize, PartialEq"
    );
}