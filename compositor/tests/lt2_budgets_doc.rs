//! BL750 (LT2): the budgets in docs/budgets.md and the defaults built into tools/pc3/check-lt2-budgets.sh are the same numbers,
//! every budget has a row, and the numbers are the ones the other checks (SC3, SC4) already use.

use std::collections::BTreeMap;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn doc_budgets() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(root().join("docs/budgets.md")).expect("docs/budgets.md");
    text.lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| key") && !l.starts_with("|---"))
        .filter_map(|l| {
            let cells: Vec<_> = l.split('|').map(|c| c.trim()).collect();
            (cells.len() > 3).then(|| (cells[1].to_string(), cells[2].to_string()))
        })
        .collect()
}

#[test]
fn every_lt2_budget_has_a_row_and_the_script_defaults_match_the_doc() {
    let doc = doc_budgets();
    let script = std::fs::read_to_string(root().join("tools/pc3/check-lt2-budgets.sh")).expect("check-lt2-budgets.sh");
    let defaults_line = script
        .lines()
        .find(|l| l.starts_with("B_BINARY_KIB="))
        .expect("the built-in budget defaults");
    let defaults: BTreeMap<String, String> = defaults_line
        .split(';')
        .filter_map(|kv| kv.trim().split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let pairs = [
        ("compositor_binary_kib", "B_BINARY_KIB"),
        ("compositor_idle_rss_mib", "B_COMP_RSS_MIB"),
        ("top_bar_idle_rss_mib", "B_BAR_RSS_MIB"),
        ("compositor_idle_cpu_pct", "B_CPU_PCT"),
        ("first_frame_ms", "B_FIRST_FRAME_MS"),
        ("launch_to_first_frame_ms", "B_LAUNCH_MS"),
    ];
    for (key, var) in pairs {
        let d = doc.get(key).unwrap_or_else(|| panic!("docs/budgets.md has no row {key}"));
        let s = defaults.get(var).unwrap_or_else(|| panic!("the script has no default {var}"));
        assert_eq!(d, s, "{key}: the doc says {d}, the script's default {var} is {s}");
    }
    // the same figures SC3 and SC4 enforce
    assert_eq!(doc["compositor_idle_rss_mib"], "120");
    assert_eq!(doc["top_bar_idle_rss_mib"], "25");
    assert_eq!(doc["first_frame_ms"], "500");
}
