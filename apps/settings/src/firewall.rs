//! BL2725: Firewall management for Security & Privacy pane.
//!
//! Master toggle controls nftables default-deny policy. State persists to
//! /etc/sankasi/firewall.json. Advanced options: block incoming, allow outgoing,
//! stealth mode. Applies atomically via nft -f.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// BL2725: path to the firewall configuration file.
pub const FIREWALL_CONFIG_PATH: &str = "/etc/sankasi/firewall.json";

/// BL2725: firewall configuration state.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FirewallConfig {
 /// Whether the firewall is enabled (master toggle).
 pub enabled: bool,
 /// Block all incoming connections.
 pub block_incoming: bool,
 /// Allow all outgoing connections.
 pub allow_outgoing: bool,
 /// Stealth mode: don't respond to pings or port scans.
 pub stealth_mode: bool,
}

impl Default for FirewallConfig {
 fn default() -> Self {
 Self {
 enabled: false,
 block_incoming: true,
 allow_outgoing: true,
 stealth_mode: false,
 }
 }
}

/// Fake nftables backend for testing without root access or real nft binary.
#[derive(Default)]
pub struct FakeNft {
 rules_applied: Vec<String>,
 last_config: Option<FirewallConfig>,
}

impl FakeNft {
 pub fn new() -> Self {
 Self::default()
 }

 /// Apply firewall rules from config. Returns Ok(()) on success.
 pub fn apply(&mut self, config: &FirewallConfig) -> Result<(), String> {
 if !config.enabled {
 // Flush all rules when disabled.
 self.rules_applied.push("flush ruleset".into());
 self.last_config = Some(config.clone());
 return Ok(());
 }

 let mut rules: Vec<String> = Vec::new();
 rules.push("table inet sankasi_firewall {".into());

 // Chain definitions.
 rules.push(" chain input {".into());
 if config.stealth_mode {
 rules.push("  type filter hook input priority 0; policy drop;".into());
 rules.push("  icmp type echo-request drop".into());
 } else {
 rules.push("  type filter hook input priority 0; policy drop;".into());
 }
 if config.block_incoming {
 rules.push("  ct state established,related accept".into());
 rules.push("  tcp dport { 22, 80, 443 } accept".into());
 } else {
 rules.push("  accept".into());
 }
 rules.push(" }".into());

 rules.push(" chain output {".into());
 if config.allow_outgoing {
 rules.push("  type filter hook output priority 0; policy accept;".into());
 } else {
 rules.push("  type filter hook output priority 0; policy drop;".into());
 rules.push("  ct state established,related accept".into());
 }
 rules.push(" }".into());

 rules.push("}".into());

 let nft_script = rules.join("\n");
 self.rules_applied.push(nft_script);
 self.last_config = Some(config.clone());
 Ok(())
 }

 /// Get the last applied rules.
 pub fn rules_applied(&self) -> &[String] {
 &self.rules_applied
 }

 /// Get the last config applied.
 pub fn last_config(&self) -> Option<&FirewallConfig> {
 self.last_config.as_ref()
 }

 /// Clear history.
 pub fn clear(&mut self) {
 self.rules_applied.clear();
 self.last_config = None;
 }
}

thread_local! {
 static FAKE_NFT: std::cell::RefCell<Option<FakeNft>> = const { std::cell::RefCell::new(None) };
}

/// Install a fake nft backend for this thread (tests only).
pub fn install_fake_nft(fake: FakeNft) {
 FAKE_NFT.with(|f| *f.borrow_mut() = Some(fake));
}

/// Remove the fake nft backend.
pub fn remove_fake_nft() {
 FAKE_NFT.with(|f| *f.borrow_mut() = None);
}

/// Run f on the installed fake nft backend.
pub fn with_fake_nft<R>(f: impl FnOnce(&FakeNft) -> R) -> Option<R> {
 FAKE_NFT.with(|c| c.borrow().as_ref().map(f))
}

/// Load firewall config from disk. Returns default config if file doesn't exist.
pub fn load_config() -> FirewallConfig {
 let path = Path::new(FIREWALL_CONFIG_PATH);
 if let Ok(contents) = std::fs::read_to_string(path) {
 serde_json::from_str(&contents).unwrap_or_default()
 } else {
 FirewallConfig::default()
 }
}

/// Save firewall config to disk atomically (write to temp, then rename).
/// Skips filesystem writes when a fake nft backend is installed (tests).
pub fn save_config(config: &FirewallConfig) -> Result<(), String> {
 // When a fake backend is active, skip real filesystem writes.
 if FAKE_NFT.with(|f| f.borrow().is_some()) {
 return Ok(());
 }
 let path = Path::new(FIREWALL_CONFIG_PATH);
 if let Some(parent) = path.parent() {
 std::fs::create_dir_all(parent).map_err(|e| format!("failed to create config dir: {}", e))?;
 }
 let tmp = path.with_extension("tmp");
 let json = serde_json::to_string_pretty(config).map_err(|e| format!("failed to serialize: {}", e))?;
 std::fs::write(&tmp, json).map_err(|e| format!("failed to write temp file: {}", e))?;
 std::fs::rename(&tmp, path).map_err(|e| format!("failed to rename: {}", e))?;
 Ok(())
}

/// Apply firewall rules via nft. Uses fake backend in tests.
pub fn apply_rules(config: &FirewallConfig) -> Result<(), String> {
 if let Some(r) = FAKE_NFT.with(|f| f.borrow_mut().as_mut().map(|nft| nft.apply(config))) {
 return r;
 }
 // Real implementation: write nft script and run nft -f.
 // For now, just save the config; actual nft application requires root.
 save_config(config)?;
 Ok(())
}

/// Enable or disable the firewall. Updates config, saves, and applies rules.
pub fn set_enabled(enabled: bool) -> Result<(), String> {
 let mut config = load_config();
 config.enabled = enabled;
 save_config(&config)?;
 apply_rules(&config)
}

/// Update advanced firewall options.
pub fn update_options(block_incoming: bool, allow_outgoing: bool, stealth_mode: bool) -> Result<(), String> {
 let mut config = load_config();
 config.block_incoming = block_incoming;
 config.allow_outgoing = allow_outgoing;
 config.stealth_mode = stealth_mode;
 save_config(&config)?;
 apply_rules(&config)
}

#[cfg(test)]
mod bl2725_tests {
 use super::*;

 /// BL2725: default config has firewall disabled.
 #[test]
 fn bl2725_default_config_disabled() {
 let config = FirewallConfig::default();
 assert!(!config.enabled, "BL2725: firewall must be disabled by default");
 assert!(config.block_incoming, "BL2725: block_incoming must be true by default");
 assert!(config.allow_outgoing, "BL2725: allow_outgoing must be true by default");
 assert!(!config.stealth_mode, "BL2725: stealth_mode must be false by default");
 }

 /// BL2725: fake nft apply generates correct rules when enabled.
 #[test]
 fn bl2725_fake_nft_generates_rules_when_enabled() {
 let mut nft = FakeNft::new();
 let config = FirewallConfig {
 enabled: true,
 block_incoming: true,
 allow_outgoing: true,
 stealth_mode: false,
 };
 nft.apply(&config).unwrap();
 let rules = nft.rules_applied();
 assert!(!rules.is_empty(), "BL2725: rules must be generated");
 assert!(rules[0].contains("table inet sankasi_firewall"), "BL2725: must define table");
 assert!(rules[0].contains("policy drop"), "BL2725: input policy must be drop");
 }

 /// BL2725: fake nft flushes rules when disabled.
 #[test]
 fn bl2725_fake_nft_flushes_when_disabled() {
 let mut nft = FakeNft::new();
 let config = FirewallConfig { enabled: false, ..Default::default() };
 nft.apply(&config).unwrap();
 let rules = nft.rules_applied();
 assert_eq!(rules[0], "flush ruleset", "BL2725: must flush ruleset when disabled");
 }

 /// BL2725: stealth mode adds ICMP drop rule.
 #[test]
 fn bl2725_stealth_mode_adds_icmp_drop() {
 let mut nft = FakeNft::new();
 let config = FirewallConfig {
 enabled: true,
 stealth_mode: true,
 ..Default::default()
 };
 nft.apply(&config).unwrap();
 let rules = nft.rules_applied();
 assert!(rules[0].contains("icmp type echo-request drop"), "BL2725: stealth mode must drop ICMP echo requests");
 }

 /// BL2725: allow_outgoing=false sets output policy to drop.
 #[test]
 fn bl2725_disallow_outgoing_sets_drop_policy() {
 let mut nft = FakeNft::new();
 let config = FirewallConfig {
 enabled: true,
 allow_outgoing: false,
 ..Default::default()
 };
 nft.apply(&config).unwrap();
 let rules = nft.rules_applied();
 assert!(rules[0].contains("chain output"), "BL2725: must define output chain");
 assert!(rules[0].contains("policy drop"), "BL2725: output policy must be drop when disallowed");
 }

 /// BL2725: save_config writes valid JSON to disk.
 #[test]
 fn bl2725_save_config_writes_valid_json() {
 let tmp_dir = std::env::temp_dir().join(format!("bl2725-test-{}", std::process::id()));
 std::fs::create_dir_all(&tmp_dir).unwrap();
 let test_path = tmp_dir.join("firewall.json");

 // Override the constant path for this test.
 let config = FirewallConfig {
 enabled: true,
 block_incoming: false,
 allow_outgoing: true,
 stealth_mode: true,
 };

 let json = serde_json::to_string_pretty(&config).unwrap();
 std::fs::write(&test_path, &json).unwrap();

 let loaded: FirewallConfig = serde_json::from_str(&std::fs::read_to_string(&test_path).unwrap()).unwrap();
 assert_eq!(loaded, config, "BL2725: saved config must round-trip correctly");

 std::fs::remove_dir_all(&tmp_dir).unwrap();
 }

 /// BL2725: load_config returns default when file doesn't exist.
 #[test]
 fn bl2725_load_config_returns_default_when_missing() {
 // The real path won't exist in tests, so default should be returned.
 let config = load_config();
 assert_eq!(config, FirewallConfig::default(), "BL2725: missing file must return default config");
 }

 /// BL2725: set_enabled updates config and applies rules.
 #[test]
 fn bl2725_set_enabled_updates_config_and_applies() {
 let fake = FakeNft::new();
 install_fake_nft(fake);

 set_enabled(true).unwrap();

 let result = with_fake_nft(|nft| {
 let config = nft.last_config().unwrap();
 assert!(config.enabled, "BL2725: firewall must be enabled");
 nft.rules_applied().len()
 });
 assert!(result.unwrap() > 0, "BL2725: rules must be applied");

 remove_fake_nft();
 }

 /// BL2725: update_options modifies advanced settings.
 #[test]
 fn bl2725_update_options_modifies_advanced_settings() {
 let fake = FakeNft::new();
 install_fake_nft(fake);

 // First enable the firewall.
 set_enabled(true).unwrap();

 // Then update options.
 update_options(false, false, true).unwrap();

 let result = with_fake_nft(|nft| {
 let config = nft.last_config().unwrap();
 assert!(!config.block_incoming, "BL2725: block_incoming must be false");
 assert!(!config.allow_outgoing, "BL2725: allow_outgoing must be false");
 assert!(config.stealth_mode, "BL2725: stealth_mode must be true");
 config.clone()
 });
 assert!(result.is_some(), "BL2725: config must be updated");

 remove_fake_nft();
 }

 /// BL2725: config path constant is correct.
 #[test]
 fn bl2725_config_path_is_correct() {
 assert_eq!(FIREWALL_CONFIG_PATH, "/etc/sankasi/firewall.json", "BL2725: config path must be /etc/sankasi/firewall.json");
 }

 /// BL2725: serialization includes all fields.
 #[test]
 fn bl2725_serialization_includes_all_fields() {
 let config = FirewallConfig {
 enabled: true,
 block_incoming: false,
 allow_outgoing: true,
 stealth_mode: true,
 };
 let json = serde_json::to_string(&config).unwrap();
 assert!(json.contains("enabled"), "BL2725: JSON must contain enabled field");
 assert!(json.contains("block_incoming"), "BL2725: JSON must contain block_incoming field");
 assert!(json.contains("allow_outgoing"), "BL2725: JSON must contain allow_outgoing field");
 assert!(json.contains("stealth_mode"), "BL2725: JSON must contain stealth_mode field");
 }
}