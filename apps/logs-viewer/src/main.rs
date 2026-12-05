//! BL2838, BL2839: the Logs Viewer: journald entries in a filterable table (priority, source, time range, free text), per-app filtering with
//! crash and restart markers, auto-refresh and export. The data is `sankasi-logs` (journalctl -o json, the filters, the export) and
//! `sankasi-logs-viewer` (the per-app view: the 1000-line limit, the markers, the retention); this crate is the window.

mod a11y;
mod app;
mod model;
mod ui;
mod bl3540_leftovers;
mod dialogs;
#[cfg(test)]
mod ui_tests;

fn main() {
    env_logger::init();
    app::run();
}
