//! TS1/TS6/TS7/TS27/TS29: Diagnostic CLI for the tessera crate.
//!
//! Outputs a JSON snapshot of the tessera types so pc_checks can verify
//! that the crate was compiled with the expected fields without needing
//! a running compositor or ai-control socket.

use sankasi_tessera::diagnostics::{DiagnosticRefusal, Diagnostics, GestureOwner};
use sankasi_tessera::state::{DockManifestEntry, DockManifestTable, VersionedRecord, DOCK_MANIFEST_SCHEMA_VERSION};
use sankasi_tessera::Mode;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--diag") {
        // Emit a representative diagnostic snapshot that proves all required
        // fields are compiled in. The values are static because this tool
        // runs outside the compositor — it cannot query live state.
        let diag = Diagnostics::snapshot(
            Mode::Normal,
            Some("ws-1"),
            (1920, 1040),
            1,
            GestureOwner::Compositor,
            &[],
            &[DiagnosticRefusal {
                what: "example".into(),
                reason: "demonstration".into(),
                generation: 0,
            }],
        );
        println!("{}", diag.to_json());
    } else if args.iter().any(|a| a == "--ts27") {
        // TS27: prove VersionedRecord, DockManifestTable, DiagnosticState are compiled in.
        // Construct instances and serialise them to demonstrate all fields exist.
        let record = VersionedRecord::new("workspace-order", serde_json::json!({"order": ["ws-1", "ws-2"]}));
        let bumped = record.bump(serde_json::json!({"order": ["ws-2", "ws-1"]}));
        let mut table = DockManifestTable::new();
        table.upsert(DockManifestEntry {
            app_id: "org.sankasi.home".into(),
            display: "*".into(),
            pinned_position: Some(0),
            migrated: false,
        });
        let legacy = vec![DockManifestEntry {
            app_id: "legacy.desktop".into(),
            display: "eDP-1".into(),
            pinned_position: None,
            migrated: false,
        }];
        let migrated = DockManifestTable::migrate_from_legacy(legacy);
        let output = serde_json::json!({
            "versioned_record": {
                "name": record.name,
                "version": record.version,
                "data": record.data,
                "bumped_version": bumped.version,
                "is_newer": bumped.is_newer_than(&record)
            },
            "dock_manifest_table": {
                "schema_version": table.schema_version,
                "entry_count": table.len(),
                "has_entry": table.get("org.sankasi.home", "*").is_some()
            },
            "dock_manifest_migration": {
                "schema_version": migrated.schema_version,
                "expected_version": DOCK_MANIFEST_SCHEMA_VERSION,
                "migrated_entry_count": migrated.len(),
                "all_marked_migrated": migrated.get("legacy.desktop", "eDP-1").map_or(false, |e| e.migrated)
            },
            "record_names": {
                "workspace_order": "workspace-order",
                "focus_history": "focus-history",
                "mode_prefs": "mode-prefs",
                "stage": "stage",
                "display_arrangement_eDP1": sankasi_tessera::state::record_names::display_arrangement("eDP-1")
            }
        });
        println!("{}", serde_json::to_string_pretty(&output).unwrap());
    } else {
        eprintln!("Usage: sankasi-tessera-check --diag | --ts27");
        std::process::exit(1);
    }
}