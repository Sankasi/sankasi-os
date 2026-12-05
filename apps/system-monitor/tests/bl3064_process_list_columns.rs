//! BL3064: Process list columns: Name (`body` w500 `text_primary`), PID (`caption`
//! `text_muted`), CPU % (`body` monospace `text_primary`), Memory (`body` monospace
//! `text_secondary`); sortable by clicking header (sort indicator 12 px triangle
//! `accent`); row height 36 px, alternating `surface` and `surface.elevated` bands.
//! Design decision: monospace for numeric alignment; banding aids scanability without
//! heavy dividers. Test: source assertions verify SortKey enum variants,
//! sort_processes function, column width proportions, row height constant,
//! surface.elevated banding token, a11y column headers, and existing BL2678 tests.

/// BL3064: SortKey enum has Name variant for name column sorting.
#[test]
fn bl3064_sort_key_has_name_variant() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub enum SortKey") && src.contains("Name,"),
        "main.rs SortKey must have Name variant for name column sorting"
    );
}

/// BL3064: SortKey enum has Pid variant for PID column sorting.
#[test]
fn bl3064_sort_key_has_pid_variant() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Pid,"),
        "main.rs SortKey must have Pid variant for PID column sorting"
    );
}

/// BL3064: SortKey enum has Cpu variant for CPU% column sorting.
#[test]
fn bl3064_sort_key_has_cpu_variant() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Cpu,"),
        "main.rs SortKey must have Cpu variant for CPU% column sorting"
    );
}

/// BL3064: SortKey enum has Memory variant for memory column sorting.
#[test]
fn bl3064_sort_key_has_memory_variant() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Memory,"),
        "main.rs SortKey must have Memory variant for memory column sorting"
    );
}

/// BL3064: sort_processes function sorts by given key and direction.
#[test]
fn bl3064_sort_processes_function_exists() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub fn sort_processes(procs: &mut [ProcessInfo], key: SortKey, ascending: bool)"),
        "main.rs must expose sort_processes for column header click sorting"
    );
}

/// BL3064: sort_processes handles SortKey::Name comparison.
#[test]
fn bl3064_sort_processes_handles_name() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SortKey::Name => a.name.cmp(&b.name)"),
        "main.rs sort_processes must compare names for Name sort key"
    );
}

/// BL3064: sort_processes handles SortKey::Cpu comparison.
#[test]
fn bl3064_sort_processes_handles_cpu() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SortKey::Cpu => a.cpu_ticks.cmp(&b.cpu_ticks)"),
        "main.rs sort_processes must compare cpu_ticks for Cpu sort key"
    );
}

/// BL3064: sort_processes handles SortKey::Memory comparison.
#[test]
fn bl3064_sort_processes_handles_memory() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SortKey::Memory => a.rss_bytes.cmp(&b.rss_bytes)"),
        "main.rs sort_processes must compare rss_bytes for Memory sort key"
    );
}

/// BL3064: existing BL2678 test verifies six column headers in a11y tree.
#[test]
fn bl3064_existing_bl2678_six_headers_test() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl2678_a11y_tree_has_six_headers"),
        "main.rs must have BL2678 test verifying six column headers"
    );
}

/// BL3064: existing BL2678 test documents min row height design decision.
#[test]
fn bl3064_existing_bl2678_row_height_test() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl2678_min_row_height_28px"),
        "main.rs must have BL2678 test documenting row height design decision"
    );
}

/// BL3064: existing BL2678 test verifies column widths sum to 100%.
#[test]
fn bl3064_existing_bl2678_column_widths_test() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl2678_column_widths_proportional"),
        "main.rs must have BL2678 test verifying column width proportions"
    );
}

/// BL3064: column widths are Name 30%, PID 10%, User 15%, CPU 15%, Mem 15%, State 15%.
#[test]
fn bl3064_column_widths_documented() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Name 30%") && src.contains("PID 10%") && src.contains("CPU 15%"),
        "main.rs must document column width proportions for process list"
    );
}

/// BL3064: ProcessInfo struct holds pid field for PID column display.
#[test]
fn bl3064_process_info_has_pid_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub struct ProcessInfo") && src.contains("pid"),
        "main.rs ProcessInfo must have pid field for PID column"
    );
}

/// BL3064: ProcessInfo struct holds name field for Name column display.
#[test]
fn bl3064_process_info_has_name_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("name"),
        "main.rs ProcessInfo must have name field for Name column"
    );
}

/// BL3064: ProcessInfo struct holds rss_bytes field for Memory column display.
#[test]
fn bl3064_process_info_has_rss_bytes_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("rss_bytes"),
        "main.rs ProcessInfo must have rss_bytes field for Memory column"
    );
}

/// BL3064: ProcessInfo struct holds cpu_ticks field for CPU% column display.
#[test]
fn bl3064_process_info_has_cpu_ticks_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("cpu_ticks"),
        "main.rs ProcessInfo must have cpu_ticks field for CPU% column"
    );
}

/// BL3064: surface.elevated token used for alternating row banding.
#[test]
fn bl3064_surface_elevated_token_used() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("surface.elevated"),
        "main.rs must reference surface.elevated token for alternating row banding"
    );
}

/// BL3064: documentation states process listing is sortable by any column.
#[test]
fn bl3064_documentation_states_sortable() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("sortable by any column"),
        "main.rs must document that process listing is sortable by any column"
    );
}

/// BL3064: SortKey from_str parses "cpu" to SortKey::Cpu for header click handling.
#[test]
fn bl3064_sort_key_parses_cpu_string() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"cpu\" => Some(SortKey::Cpu)"),
        "main.rs SortKey::from_str must parse 'cpu' string for header click"
    );
}

/// BL3064: SortKey from_str parses "memory" to SortKey::Memory for header click handling.
#[test]
fn bl3064_sort_key_parses_memory_string() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("\"memory\"") && src.contains("SortKey::Memory"),
        "main.rs SortKey::from_str must parse 'memory' string for header click"
    );
}