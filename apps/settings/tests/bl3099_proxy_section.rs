//! BL3099: Network pane Proxy section offers None/Manual/Auto (PAC) radio group;
//! Manual mode exposes HTTP/HTTPS/FTP/SOCKS host:port fields with bypass list
//! textarea. Design decision: radio group uses 20 px diameter indicators, selected
//! state fills with accent. Motion: radio selection snaps with instant token
//! (80 ms) per look-and-feel.md §9.
//!
//! Test: source assertions verify proxy gsettings writes, radio rendering,
//! field layout, click handler wiring, and desktop_config exports.

/// BL3099: set_proxy_mode writes gsettings org.gnome.system.proxy mode.
#[test]
fn bl3099_set_proxy_mode_writes_gsettings() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_proxy_mode(mode: &str)")
            && src.contains("gsettings_set(\"org.gnome.system.proxy\", \"mode\""),
        "BL3099: desktop_config must export set_proxy_mode that writes gsettings"
    );
}

/// BL3099: set_proxy_mode("none") clears per-protocol host/port settings.
#[test]
fn bl3099_set_proxy_mode_none_clears_protocols() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("org.gnome.system.proxy.http")
            && src.contains("org.gnome.system.proxy.https")
            && src.contains("org.gnome.system.proxy.ftp")
            && src.contains("org.gnome.system.proxy.socks"),
        "BL3099: set_proxy_mode must clear all four protocol schemas when mode is none"
    );
}

/// BL3099: set_proxy_host_port writes host and port for each protocol schema.
#[test]
fn bl3099_set_proxy_host_port_writes_per_protocol() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_proxy_host_port(protocol: &str, host: &str, port: u16)")
            && src.contains("gsettings_set(schema, \"host\"")
            && src.contains("gsettings_set(schema, \"port\""),
        "BL3099: set_proxy_host_port must write host and port via gsettings"
    );
}

/// BL3099: set_proxy_bypass writes ignore-hosts as GVariant array.
#[test]
fn bl3099_set_proxy_bypass_writes_ignore_hosts() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_proxy_bypass(bypass: &str)")
            && src.contains("ignore-hosts"),
        "BL3099: set_proxy_bypass must write org.gnome.system.proxy ignore-hosts"
    );
}

/// BL3099: get_proxy_mode reads from gsettings (or fake backend under test).
#[test]
fn bl3099_get_proxy_mode_reads_gsettings() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn get_proxy_mode() -> String"),
        "BL3099: desktop_config must export get_proxy_mode"
    );
}

/// BL3099: get_proxy_host reads per-protocol host from gsettings.
#[test]
fn bl3099_get_proxy_host_reads_per_protocol() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn get_proxy_host(protocol: &str) -> Option<String>"),
        "BL3099: desktop_config must export get_proxy_host"
    );
}

/// BL3099: get_proxy_port reads per-protocol port from gsettings.
#[test]
fn bl3099_get_proxy_port_reads_per_protocol() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn get_proxy_port(protocol: &str) -> Option<u16>"),
        "BL3099: desktop_config must export get_proxy_port"
    );
}

/// BL3099: draw_network_snapshot renders Proxy section header.
#[test]
fn bl3099_network_pane_renders_proxy_section() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"Proxy\"") && src.contains("draw_section_header"),
        "BL3099: draw_network_snapshot must render Proxy section header"
    );
}

/// BL3099: Proxy radio group uses 20 px diameter (radius 10) indicators.
#[test]
fn bl3099_proxy_radio_uses_20px_diameter() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("radio_r: i32 = 10"),
        "BL3099: proxy radio must use 10 px radius (20 px diameter)"
    );
}

/// BL3099: Proxy radio selected state fills with accent colour.
#[test]
fn bl3099_proxy_radio_selected_fills_accent() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("fill_circle") && src.contains("accent"),
        "BL3099: proxy radio selected state must fill with accent"
    );
}

/// BL3099: Proxy manual mode renders HTTP/HTTPS/FTP/SOCKS fields.
#[test]
fn bl3099_proxy_manual_renders_protocol_fields() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"HTTP\"") && src.contains("\"HTTPS\"")
            && src.contains("\"FTP\"") && src.contains("\"SOCKS\""),
        "BL3099: manual mode must render all four protocol fields"
    );
}

/// BL3099: Proxy manual mode renders bypass list textarea.
#[test]
fn bl3099_proxy_manual_renders_bypass_textarea() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"Bypass:\"") && src.contains("Act::ProxyField(\"bypass\""),
        "BL3099: manual mode must render bypass textarea with hit target"
    );
}

/// BL3099: Act::ProxyMode click handler calls set_proxy_mode.
#[test]
fn bl3099_proxy_mode_handler_calls_set_proxy_mode() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("Act::ProxyMode") && src.contains("set_proxy_mode"),
        "BL3099: Act::ProxyMode handler must call set_proxy_mode"
    );
}

/// BL3099: Act::ProxyField click handler exists for field editing.
#[test]
fn bl3099_proxy_field_handler_exists() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("Act::ProxyField"),
        "BL3099: Act::ProxyField handler must exist"
    );
}

/// BL3099: Act enum includes ProxyMode and ProxyField variants.
#[test]
fn bl3099_act_enum_has_proxy_variants() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("ProxyMode(u8)") && src.contains("ProxyField(String)"),
        "BL3099: Act enum must include ProxyMode and ProxyField variants"
    );
}

/// BL3099: Proxy radio labels are None, Manual, Auto (PAC).
#[test]
fn bl3099_proxy_radio_labels_match_spec() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"None\"") && src.contains("\"Manual\"") && src.contains("\"Auto (PAC)\""),
        "BL3099: proxy radio labels must be None, Manual, Auto (PAC)"
    );
}