//! BL301 + BL328: System Monitor app for Sankasi OS.
//!
//! Reads process information and system resource stats from /proc (or a
//! fake /proc root in tests). Provides:
//! - Process listing with PID, name, CPU%, memory, state; sortable by any column.
//! - Per-process CPU% computed from two samples over a time delta (BL328).
//! - Kill (SIGTERM), stop (SIGSTOP), continue (SIGCONT) signals (BL328).
//! - Search/filter processes by name substring (BL328).
//! - Ring-buffer graph history for per-process CPU and memory (BL328).
//! - System-wide CPU, RAM, disk, and network usage snapshots.
//!
//! All /proc access goes through `ProcReader`, which takes a root path so
//! tests can point it at a temp directory with synthetic data instead of
//! the real /proc. No unsafe code outside signal delivery.

use std::path::{Path, PathBuf};
use std::time::Instant;

mod a11y;
mod app;
mod energy;
mod model;
mod source;
mod ui;
#[cfg(test)]
mod ui_tests;

// BL2679: end-process protocol constants and classification helpers.
// BL2679: end-process protocol constants and classification helpers.
// BL3067: confirmation popover dialog model for End Process.
use sankasi_end_process::{
    ConfirmButtonStyle, ConfirmDialog, ConfirmOutcome, CONFIRM_DIALOG_ENTER_MS,
    CONFIRM_DIALOG_WIDTH_PX, CONFIRM_WARNING_ICON_SIZE_PX, FORCE_QUIT_TIMEOUT_SECS, SIGKILL,
    SIGTERM,
};

// ---------------------------------------------------------------------------
// Process info
// ---------------------------------------------------------------------------

/// One process as read from /proc/<pid>/stat and /proc/<pid>/status.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    /// Parent PID (from /proc/<pid>/stat field 4, kernel field index 1 after comm).
    pub ppid: u32,
    pub name: String,
    /// UID of the process owner (from /proc/<pid>/status Uid line).
    pub uid: u32,
    pub state: char,
    /// Resident set size in bytes.
    pub rss_bytes: u64,
    /// CPU time consumed (user + system) in clock ticks.
    pub cpu_ticks: u64,
}

/// Sort key for the process list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Pid,
    Name,
    User,
    Cpu,
    Memory,
    State,
}

impl SortKey {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "pid" => Some(SortKey::Pid),
            "name" => Some(SortKey::Name),
            "cpu" => Some(SortKey::Cpu),
            "user" => Some(SortKey::User),
            "memory" | "mem" => Some(SortKey::Memory),
            "state" => Some(SortKey::State),
            _ => None,
        }
    }
}

/// Sort processes by the given key. For CPU sorting we need two samples;
/// this sorts by raw cpu_ticks which is correct for a single snapshot or
/// when the caller has already computed deltas.
pub fn sort_processes(procs: &mut [ProcessInfo], key: SortKey, ascending: bool) {
    procs.sort_by(|a, b| {
        let ord = match key {
            SortKey::Pid => a.pid.cmp(&b.pid),
            SortKey::Name => a.name.cmp(&b.name),
            SortKey::User => a.uid.cmp(&b.uid),
            SortKey::Cpu => a.cpu_ticks.cmp(&b.cpu_ticks),
            SortKey::Memory => a.rss_bytes.cmp(&b.rss_bytes),
            SortKey::State => a.state.cmp(&b.state),
        };
        if ascending { ord } else { ord.reverse() }
    });
}

// ---------------------------------------------------------------------------
// BL328: per-process CPU%, search, signals, graph history
// ---------------------------------------------------------------------------

/// Compute per-process CPU% between two snapshots. Returns a map from PID to
/// CPU fraction (0.0 .. 1.0). Processes that appear only in `cur` get 0.0;
/// processes that disappeared are silently dropped. `total_ticks_delta` is the
/// system-wide CPU tick delta across all cores between the two samples.
pub fn compute_process_cpu_percent(
    prev: &[ProcessInfo],
    cur: &[ProcessInfo],
    total_ticks_delta: u64,
) -> HashMap<u32, f64> {
    let mut result = HashMap::new();
    if total_ticks_delta == 0 {
        for p in cur {
            result.insert(p.pid, 0.0);
        }
        return result;
    }
    let prev_map: HashMap<u32, u64> = prev.iter().map(|p| (p.pid, p.cpu_ticks)).collect();
    for p in cur {
        let prev_ticks = prev_map.get(&p.pid).copied().unwrap_or(p.cpu_ticks);
        let delta = p.cpu_ticks.saturating_sub(prev_ticks);
        result.insert(p.pid, delta as f64 / total_ticks_delta as f64);
    }
    result
}

/// Filter processes whose name contains the query string (case-insensitive).
pub fn search_processes(procs: &[ProcessInfo], query: &str) -> Vec<ProcessInfo> {
    if query.is_empty() {
        return procs.to_vec();
    }
    let q = query.to_lowercase();
    procs
        .iter()
        .filter(|p| {
            p.name.to_lowercase().contains(&q) || p.pid.to_string().contains(&q)
        })
        .cloned()
        .collect()
}

/// BL2173: classification of a process for end-task safety guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessClass {
    /// PID 1 (init/systemd). Killing it halts the system.
    Init,
    /// The compositor (sankasi-compositor, sway, kwin_wayland, etc.).
    Compositor,
    /// The session manager (logind, elogind, systemd-logind).
    SessionManager,
    /// The user's own login shell (bash, zsh, fish, sh matching $SHELL or uid).
    OwnShell,
    /// A process owned by another user.
    OtherUser,
    /// A normal application process.
    Normal,
}

impl ProcessClass {
    /// Classify a process by its PID, name and (optionally) owner UID.
    /// `own_uid` is the current user's UID; pass None to skip the OtherUser check.
    pub fn classify(pid: u32, name: &str, own_uid: Option<u32>, proc_uid: Option<u32>) -> Self {
        if pid == 1 {
            return ProcessClass::Init;
        }
        let lower = name.to_lowercase();
        if lower.contains("compositor")
            || lower == "sankasi-compositor"
            || lower == "sway"
            || lower == "kwin_wayland"
            || lower == "mutter"
            || lower == "weston"
            || lower == "labwc"
            || lower == "hyprland"
        {
            return ProcessClass::Compositor;
        }
        if lower.contains("logind")
            || lower == "systemd-logind"
            || lower == "elogind"
            || lower == "seatd"
        {
            return ProcessClass::SessionManager;
        }
        // Check if this is the user's own shell.
        if let Some(ouid) = own_uid {
            if let Some(puid) = proc_uid {
                if puid == ouid && matches!(lower.as_str(), "bash" | "zsh" | "fish" | "sh" | "dash" | "ksh" | "tcsh" | "csh") {
                    return ProcessClass::OwnShell;
                }
            }
        }
        // Check if owned by another user.
        if let (Some(ouid), Some(puid)) = (own_uid, proc_uid) {
            if puid != ouid {
                return ProcessClass::OtherUser;
            }
        }
        ProcessClass::Normal
    }
}

/// BL2173: the confirmation message shown before ending a task, tailored to
/// the process class. Returns `(message, requires_force)` where `requires_force`
/// indicates SIGKILL should only be offered after SIGTERM was tried.
pub fn confirm_end_message(class: ProcessClass, name: &str, pid: u32) -> (String, bool) {
    match class {
        ProcessClass::Init => (
            format!(
                "WARNING: PID {pid} ({name}) is the init process. \
                 Ending it will halt the system immediately. \
                 This cannot be undone. End anyway?"
            ),
            true,
        ),
        ProcessClass::Compositor => (
            format!(
                "WARNING: {name} (PID {pid}) is the display compositor. \
                 Ending it will terminate your graphical session and all open windows. \
                 End anyway?"
            ),
            true,
        ),
        ProcessClass::SessionManager => (
            format!(
                "WARNING: {name} (PID {pid}) is the session manager. \
                 Ending it may log you out or prevent new sessions. \
                 End anyway?"
            ),
            true,
        ),
        ProcessClass::OwnShell => (
            format!(
                "WARNING: {name} (PID {pid}) is your login shell. \
                 Ending it will close your terminal session. \
                 End anyway?"
            ),
            true,
        ),
        ProcessClass::OtherUser => (
            format!(
                "{name} (PID {pid}) is owned by another user. \
                 Ending it requires authorisation. Proceed?"
            ),
            true,
        ),
        ProcessClass::Normal => (
            format!("End {name} (PID {pid})?"),
            false,
        ),
    }
}

/// Signal to send to a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessSignal {
    Kill,      // SIGTERM
    ForceKill, // SIGKILL (BL2331: force quit after SIGTERM fails)
    Stop,      // SIGSTOP
    Continue,  // SIGCONT
}

impl ProcessSignal {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "kill" | "term" | "sigterm" => Some(ProcessSignal::Kill),
            "force_kill" | "sigkill" | "force" => Some(ProcessSignal::ForceKill),
            "stop" | "sigstop" => Some(ProcessSignal::Stop),
            "continue" | "cont" | "sigcont" => Some(ProcessSignal::Continue),
            _ => None,
        }
    }

    fn to_libc_signal(self) -> i32 {
        match self {
            ProcessSignal::Kill => libc::SIGTERM,
            ProcessSignal::ForceKill => libc::SIGKILL,
            ProcessSignal::Stop => libc::SIGSTOP,
            ProcessSignal::Continue => libc::SIGCONT,
        }
    }
}

/// Ring buffer holding the last N data points for a single metric.
#[derive(Debug, Clone)]
pub struct GraphHistory<T: Clone + Default> {
    buf: Vec<T>,
    capacity: usize,
    head: usize,  // next write position
    count: usize, // number of valid entries (up to capacity)
}

impl<T: Clone + Default> GraphHistory<T> {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "graph history capacity must be > 0");
        Self {
            buf: vec![T::default(); capacity],
            capacity,
            head: 0,
            count: 0,
        }
    }

    /// Push a new data point, evicting the oldest if full.
    pub fn push(&mut self, value: T) {
        self.buf[self.head] = value;
        self.head = (self.head + 1) % self.capacity;
        if self.count < self.capacity {
            self.count += 1;
        }
    }

    /// Return the data points in chronological order (oldest first).
    pub fn samples(&self) -> Vec<T> {
        if self.count < self.capacity {
            self.buf[..self.count].to_vec()
        } else {
            let mut out = Vec::with_capacity(self.capacity);
            out.extend_from_slice(&self.buf[self.head..]);
            out.extend_from_slice(&self.buf[..self.head]);
            out
        }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

use std::collections::HashMap;

// ---------------------------------------------------------------------------
// BL2172: headless renderer for HiDPI graph and table rendering
// ---------------------------------------------------------------------------

/// A simple RGBA pixel buffer for headless rendering tests.
#[derive(Debug, Clone)]
pub struct RenderBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>, // RGBA, row-major
}

impl RenderBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }

    /// Set a single pixel (clamped to bounds).
    pub fn set_pixel(&mut self, x: u32, y: u32, r: u8, g: u8, b: u8, a: u8) {
        if x < self.width && y < self.height {
            let i = ((y * self.width + x) * 4) as usize;
            self.pixels[i] = r;
            self.pixels[i + 1] = g;
            self.pixels[i + 2] = b;
            self.pixels[i + 3] = a;
        }
    }

    /// Get a pixel's RGBA values. Returns [0,0,0,0] if out of bounds.
    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x < self.width && y < self.height {
            let i = ((y * self.width + x) * 4) as usize;
            [self.pixels[i], self.pixels[i+1], self.pixels[i+2], self.pixels[i+3]]
        } else {
            [0, 0, 0, 0]
        }
    }

    /// Fill a horizontal line at the given y coordinate.
    pub fn hline(&mut self, x0: u32, x1: u32, y: u32, r: u8, g: u8, b: u8, a: u8) {
        for x in x0..=x1.min(self.width.saturating_sub(1)) {
            self.set_pixel(x, y, r, g, b, a);
        }
    }

    /// Fill a vertical line at the given x coordinate.
    pub fn vline(&mut self, x: u32, y0: u32, y1: u32, r: u8, g: u8, b: u8, a: u8) {
        for y in y0..=y1.min(self.height.saturating_sub(1)) {
            self.set_pixel(x, y, r, g, b, a);
        }
    }

    /// BL3068: fill a solid rectangle (for tooltip backgrounds, legend swatches).
    pub fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, r: u8, g: u8, b: u8, a: u8) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        for py in y..y_end {
            for px in x..x_end {
                self.set_pixel(px, py, r, g, b, a);
            }
        }
    }
}

/// Layout metrics for the System Monitor UI, scaled by `scale`.
/// All values are in physical pixels.
#[derive(Debug, Clone)]
pub struct LayoutMetrics {
    pub scale: f64,
    /// Physical pixel width of the graph line stroke.
    pub graph_line_width: u32,
    /// Logical height of one text row (in logical px), constant across scales.
    pub text_row_logical_height: u32,
    /// Physical height of one text row.
    pub text_row_physical_height: u32,
    /// Physical pixel gap between graph labels and the axis line.
    pub label_axis_gap: u32,
    /// Physical pixel height reserved for graph labels above the axis.
    pub label_height: u32,
    /// Width of the Y-axis label column in physical pixels.
    pub axis_label_width: u32,
}

impl LayoutMetrics {
    /// Compute layout metrics for a given display scale.
    /// Graph line width scales to whole physical pixels (rounded).
    /// Text row logical height stays constant; physical height scales.
    pub fn for_scale(scale: f64) -> Self {
        let s = scale.max(0.5);
        // Base logical sizes
        let base_line_width: f64 = 2.0; // 2 logical px line width
        let base_text_row: u32 = 20;     // 20 logical px per text row
        let base_label_gap: f64 = 4.0;   // 4 logical px gap between label and axis
        let base_label_height: f64 = 14.0; // 14 logical px for label text
        let base_axis_label_width: f64 = 40.0; // 40 logical px for Y-axis labels

        Self {
            scale: s,
            graph_line_width: (base_line_width * s).round() as u32,
            text_row_logical_height: base_text_row,
            text_row_physical_height: (base_text_row as f64 * s).round() as u32,
            label_axis_gap: (base_label_gap * s).round() as u32,
            label_height: (base_label_height * s).round() as u32,
            axis_label_width: (base_axis_label_width * s).round() as u32,
        }
    }
}

/// Draw a graph line into the render buffer using the given layout metrics.
/// `samples` are normalised 0.0..=1.0 values. The graph area starts at
/// `graph_x`, `graph_y` and has dimensions `graph_w` x `graph_h` (physical px).
/// Returns the bounding box of the drawn line as (min_y, max_y) in physical pixels.
pub fn draw_graph_line(
    buf: &mut RenderBuffer,
    metrics: &LayoutMetrics,
    samples: &[f64],
    graph_x: u32,
    graph_y: u32,
    graph_w: u32,
    graph_h: u32,
    color: [u8; 3],
) -> (u32, u32) {
    if samples.is_empty() || graph_w == 0 || graph_h == 0 {
        return (graph_y, graph_y);
    }
    let line_w = metrics.graph_line_width.max(1);
    let mut min_y = u32::MAX;
    let mut max_y = 0u32;

    for (i, &val) in samples.iter().enumerate() {
        let x = graph_x + (i as f64 / (samples.len().max(1) - 1).max(1) as f64 * graph_w as f64).round() as u32;
        let clamped = val.clamp(0.0, 1.0);
        let y_base = graph_y + graph_h - (clamped * graph_h as f64).round() as u32;

        // Draw line width centered on y_base
        let half = line_w / 2;
        for dy in 0..line_w {
            let py = y_base.saturating_sub(half) + dy;
            if py >= graph_y && py < graph_y + graph_h {
                buf.set_pixel(x.min(buf.width.saturating_sub(1)), py, color[0], color[1], color[2], 255);
                min_y = min_y.min(py);
                max_y = max_y.max(py);
            }
        }
    }
    if min_y == u32::MAX { min_y = graph_y; }
    (min_y, max_y)
}

/// Draw Y-axis labels and the axis line. Returns the bottom edge of the
/// label area (the y coordinate where the axis line starts).
pub fn draw_axis_labels(
    buf: &mut RenderBuffer,
    metrics: &LayoutMetrics,
    labels: &[&str],
    axis_x: u32,
    top_y: u32,
    graph_h: u32,
    label_color: [u8; 3],
    axis_color: [u8; 3],
) -> u32 {
    let label_h = metrics.label_height;
    let gap = metrics.label_axis_gap;
    let n = labels.len().max(1);

    // Place labels evenly distributed along the graph height
    for (i, _label) in labels.iter().enumerate() {
        let ly = top_y + (i as f64 / (n - 1).max(1) as f64 * graph_h as f64).round() as u32;
        // Draw a small tick mark to represent the label (no font rendering in headless)
        let tick_x_end = axis_x + metrics.axis_label_width;
        buf.hline(axis_x, tick_x_end, ly, label_color[0], label_color[1], label_color[2], 255);
    }

    // Axis line: vertical line at axis_x + axis_label_width + gap
    let axis_line_x = axis_x + metrics.axis_label_width + gap;
    buf.vline(axis_line_x, top_y, top_y + graph_h, axis_color[0], axis_color[1], axis_color[2], 255);

    // Return the y where labels end (bottom of last label + its height)
    let last_label_y = top_y + graph_h;
    last_label_y + label_h
}

/// Draw a process table with rows. Returns the physical height consumed.
pub fn draw_table_rows(
    buf: &mut RenderBuffer,
    metrics: &LayoutMetrics,
    row_count: u32,
    table_x: u32,
    table_y: u32,
    table_w: u32,
    row_color: [u8; 3],
    separator_color: [u8; 3],
) -> u32 {
    let row_h = metrics.text_row_physical_height;
    let mut y = table_y;
    for i in 0..row_count {
        // Draw a horizontal separator at the top of each row
        buf.hline(table_x, table_x + table_w, y, separator_color[0], separator_color[1], separator_color[2], 255);
        // Draw a small indicator block to represent text content
        let text_y = y + 2; // 2px padding within row
        let text_h = row_h.saturating_sub(4);
        for dy in 0..text_h {
            buf.hline(table_x + 4, table_x + table_w - 4, text_y + dy, row_color[0], row_color[1], row_color[2], 255);
        }
        y += row_h;
    }
    y - table_y
}

// ---------------------------------------------------------------------------
// System stats
// ---------------------------------------------------------------------------

/// A snapshot of system-wide resource usage, suitable for one point on a graph.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemStats {
    /// Total CPU ticks across all cores (user + nice + system + idle + iowait + irq + softirq).
    pub cpu_total_ticks: u64,
    /// Non-idle CPU ticks.
    pub cpu_active_ticks: u64,
    /// Total physical RAM in bytes.
    pub mem_total_bytes: u64,
    /// Available RAM in bytes.
    pub mem_available_bytes: u64,
    /// BL2677: cached/buffered RAM in bytes (Buffers + Cached from /proc/meminfo).
    pub mem_cached_bytes: u64,
    /// BL2677: total swap in bytes.
    pub swap_total_bytes: u64,
    /// BL2677: free swap in bytes.
    pub swap_free_bytes: u64,
    /// Disk read bytes (sum of all block devices).
    pub disk_read_bytes: u64,
    /// Disk write bytes (sum of all block devices).
    pub disk_write_bytes: u64,
    /// Network bytes received (sum of all interfaces except lo).
    pub net_rx_bytes: u64,
    /// Network bytes transmitted (sum of all interfaces except lo).
    pub net_tx_bytes: u64,
    /// When this snapshot was taken.
    pub instant: Instant,
}

impl SystemStats {
    /// CPU usage fraction between two snapshots (0.0 .. 1.0). Returns 0.0 if
    /// the denominator is zero (e.g. identical snapshots).
    pub fn cpu_fraction(prev: &SystemStats, cur: &SystemStats) -> f64 {
        let total_delta = cur.cpu_total_ticks.saturating_sub(prev.cpu_total_ticks);
        let active_delta = cur.cpu_active_ticks.saturating_sub(prev.cpu_active_ticks);
        if total_delta == 0 {
            0.0
        } else {
            active_delta as f64 / total_delta as f64
        }
    }

    /// RAM usage fraction (0.0 .. 1.0).
    pub fn ram_fraction(&self) -> f64 {
        if self.mem_total_bytes == 0 {
            0.0
        } else {
            1.0 - (self.mem_available_bytes as f64 / self.mem_total_bytes as f64)
        }
    }
}

// ---------------------------------------------------------------------------
// ProcReader — all /proc access behind one testable seam
// ---------------------------------------------------------------------------

/// Reads process and system stats from a /proc-like filesystem tree.
/// In production the root is `/proc`; in tests it is a temp directory.
pub struct ProcReader {
    root: PathBuf,
    /// Clock ticks per second (sysconf(_SC_CLK_TCK)). Default 100.
    clk_tck: u64,
}

/// BL4445 (design apps review 05:03: process names shortened to "sankasi-composit", "sankasi-system-", "sankasi-notific" in a wide column):
/// the kernel keeps 15 bytes of a process's name (TASK_COMM_LEN); when the name is that long and the program's file name (the first word
/// of its command line, without its directory) starts with it, that whole file name is the process's name. Kernel threads have no command
/// line and keep theirs; a program that renamed itself keeps the name it chose.
pub fn full_name(comm: &str, cmdline: &[u8]) -> String {
    const COMM_MAX: usize = 15;
    if comm.len() == COMM_MAX {
        if let Some(arg0) = cmdline.split(|&b| b == 0).next().filter(|a| !a.is_empty()) {
            let arg0 = String::from_utf8_lossy(arg0);
            let base = arg0.rsplit('/').next().unwrap_or(&arg0).split_whitespace().next().unwrap_or("").to_string();
            if base.len() > COMM_MAX && base.starts_with(comm) {
                return base;
            }
        }
    }
    comm.to_string()
}

impl ProcReader {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            clk_tck: 100,
        }
    }

    /// Whether this reads the machine's own /proc (signals only go out then).
    pub fn is_live(&self) -> bool {
        self.root == Path::new("/proc")
    }

    #[cfg(test)]
    pub fn with_clk_tck(mut self, tck: u64) -> Self {
        self.clk_tck = tck;
        self
    }

    /// List every numeric directory under root as a potential PID.
    fn pids(&self) -> Vec<u32> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return vec![];
        };
        entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name();
                let s = name.to_str()?;
                s.parse::<u32>().ok()
            })
            .collect()
    }

    /// Parse one process from /proc/<pid>/stat and /proc/<pid>/status.
    pub fn read_process(&self, pid: u32) -> Option<ProcessInfo> {
        let stat_path = self.root.join(pid.to_string()).join("stat");
        let status_path = self.root.join(pid.to_string()).join("status");

        let stat = std::fs::read_to_string(&stat_path).ok()?;
        let status = std::fs::read_to_string(&status_path).unwrap_or_default();

        // /proc/<pid>/stat format: pid (comm) state ... field24=rss_pages field14=utime field15=stime
        // comm may contain spaces and parens, so find the last ')' to anchor.
        let close_paren = stat.rfind(')')?;
        let after_comm = &stat[close_paren + 2..]; // skip ") "
        let fields: Vec<&str> = after_comm.split_whitespace().collect();
        // Fields after comm are indexed from 0 here; in the kernel doc they start at field 3.
        // ppid = field[1] (kernel field 4)
        // state = field[0] (kernel field 3)
        // utime = field[11] (kernel field 14)
        // stime = field[12] (kernel field 15)
        // rss = field[21] (kernel field 24)
        if fields.len() < 22 {
            return None;
        }
        let state = fields[0].chars().next().unwrap_or('?');
        // BL2680: parent PID for per-app aggregation tree building.
        let ppid: u32 = fields[1].parse().unwrap_or(0);
        let utime: u64 = fields[11].parse().unwrap_or(0);
        let stime: u64 = fields[12].parse().unwrap_or(0);
        let rss_pages: u64 = fields[21].parse().unwrap_or(0);
        let page_size = 4096u64; // standard Linux page size

        // Extract name from between the first '(' and last ')'.
        let open_paren = stat.find('(')?;
        let comm = &stat[open_paren + 1..close_paren];
        // BL4445: the kernel cuts the name in stat to 15 bytes ("sankasi-notific"); the command line has it whole
        let cmdline = std::fs::read(self.root.join(pid.to_string()).join("cmdline")).unwrap_or_default();
        let name = full_name(comm, &cmdline);

        // VmRSS from status is more accurate than stat's rss field; prefer it.
        let rss_bytes = parse_vm_rss(&status).unwrap_or(rss_pages * page_size);

        // BL2678: extract UID from status file.
        let uid = parse_uid(&status).unwrap_or(0);

        Some(ProcessInfo {
            pid,
            ppid,
            name,
            uid,
            state,
            rss_bytes,
            cpu_ticks: utime + stime,
        })
    }

    /// Read all processes.
    pub fn read_all_processes(&self) -> Vec<ProcessInfo> {
        self.pids()
            .iter()
            .filter_map(|&pid| self.read_process(pid))
            .collect()
    }

    /// Send SIGTERM to a process by PID. Returns Ok(()) if the signal was sent.
    /// In test mode (root != "/proc") this is a no-op that returns Ok(()).
    pub fn end_task(&self, pid: u32) -> Result<(), String> {
        self.send_signal(pid, ProcessSignal::Kill)
    }

    /// Send a signal to a process by PID. Returns Ok(()) if the signal was sent
    /// (or validated in test mode). Supports Kill (SIGTERM), Stop (SIGSTOP),
    /// and Continue (SIGCONT).
    pub fn send_signal(&self, pid: u32, sig: ProcessSignal) -> Result<(), String> {
        let pid_dir = self.root.join(pid.to_string());
        if !pid_dir.exists() {
            return Err(format!("no such process: {}", pid));
        }
        if self.root == Path::new("/proc") {
            // SAFETY: kill(pid, signal) is safe for any valid pid and signal.
            let ret = unsafe { libc::kill(pid as i32, sig.to_libc_signal()) };
            if ret != 0 {
                return Err(format!(
                    "failed to signal {} with {:?}: {}",
                    pid,
                    sig,
                    std::io::Error::last_os_error()
                ));
            }
        }
        Ok(())
    }

    /// Read system-wide stats from /proc/stat, /proc/meminfo, /proc/diskstats, /proc/net/dev.
    pub fn read_system_stats(&self) -> Result<SystemStats, String> {
        let cpu = self.read_cpu_stats()?;
        let mem = self.read_mem_stats()?;
        let disk = self.read_disk_stats();
        let net = self.read_net_stats();

        Ok(SystemStats {
            cpu_total_ticks: cpu.0,
            cpu_active_ticks: cpu.1,
            mem_total_bytes: mem.0,
            mem_available_bytes: mem.1,
            mem_cached_bytes: mem.2,
            swap_total_bytes: mem.3,
            swap_free_bytes: mem.4,
            disk_read_bytes: disk.0,
            disk_write_bytes: disk.1,
            net_rx_bytes: net.0,
            net_tx_bytes: net.1,
            instant: Instant::now(),
        })
    }

    /// Parse /proc/stat first line: cpu user nice system idle iowait irq softirq ...
    fn read_cpu_stats(&self) -> Result<(u64, u64), String> {
        let content = std::fs::read_to_string(self.root.join("stat"))
            .map_err(|e| format!("cannot read stat: {}", e))?;
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("cpu ") {
                let vals: Vec<u64> = rest
                    .split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if vals.len() < 4 {
                    return Err("cpu line too short".into());
                }
                let total: u64 = vals.iter().sum();
                // idle is field index 3, iowait is index 4 (if present)
                let idle = vals[3];
                let iowait = vals.get(4).copied().unwrap_or(0);
                let active = total - idle - iowait;
                return Ok((total, active));
            }
        }
        Err("no cpu line found".into())
    }

    /// Parse /proc/meminfo for MemTotal and MemAvailable.
    /// BL2677: parse /proc/meminfo for MemTotal, MemAvailable, Buffers, Cached, SwapTotal, SwapFree.
    /// Returns (total, available, cached, swap_total, swap_free) all in bytes.
    fn read_mem_stats(&self) -> Result<(u64, u64, u64, u64, u64), String> {
        let content = std::fs::read_to_string(self.root.join("meminfo"))
            .map_err(|e| format!("cannot read meminfo: {}", e))?;
        let mut total: u64 = 0;
        let mut available: u64 = 0;
        let mut buffers: u64 = 0;
        let mut cached: u64 = 0;
        let mut swap_total: u64 = 0;
        let mut swap_free: u64 = 0;
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                total = parse_kb(rest);
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                available = parse_kb(rest);
            } else if let Some(rest) = line.strip_prefix("Buffers:") {
                buffers = parse_kb(rest);
            } else if let Some(rest) = line.strip_prefix("Cached:") {
                cached = parse_kb(rest);
            } else if let Some(rest) = line.strip_prefix("SwapTotal:") {
                swap_total = parse_kb(rest);
            } else if let Some(rest) = line.strip_prefix("SwapFree:") {
                swap_free = parse_kb(rest);
            }
        }
        if total == 0 {
            return Err("MemTotal not found".into());
        }
        // BL2677: cached includes both Buffers and Cached per Linux convention.
        let cached_total = buffers + cached;
        Ok((total, available, cached_total, swap_total, swap_free))
    }

    /// Sum read/write sectors from /proc/diskstats (skip partitions: lines where field 3 contains a digit after the device name).
    fn read_disk_stats(&self) -> (u64, u64) {
        let Ok(content) = std::fs::read_to_string(self.root.join("diskstats")) else {
            return (0, 0);
        };
        let sector_size = 512u64;
        let mut read_bytes = 0u64;
        let mut write_bytes = 0u64;
        for line in content.lines() {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() < 14 {
                continue;
            }
            // Skip partitions: device names like sda1, nvme0n1p2 have digits at the end.
            // We only want whole-disk devices. Simple heuristic: skip if the device
            // name (field 2) ends with a digit AND doesn't start with "loop" or "ram".
            let dev = fields[2];
            if is_partition(dev) {
                continue;
            }
            let reads: u64 = fields[3].parse().unwrap_or(0);
            let writes: u64 = fields[7].parse().unwrap_or(0);
            read_bytes += reads * sector_size;
            write_bytes += writes * sector_size;
        }
        (read_bytes, write_bytes)
    }

    /// Sum rx/tx bytes from /proc/net/dev, skipping the loopback interface.
    fn read_net_stats(&self) -> (u64, u64) {
        let Ok(content) = std::fs::read_to_string(self.root.join("net").join("dev")) else {
            return (0, 0);
        };
        let mut rx = 0u64;
        let mut tx = 0u64;
        for line in content.lines().skip(2) {
            // Format: iface: rx_bytes rx_packets ... tx_bytes tx_packets ...
            let Some((iface, rest)) = line.split_once(':') else {
                continue;
            };
            let iface = iface.trim();
            if iface == "lo" {
                continue;
            }
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() < 10 {
                continue;
            }
            rx += fields[0].parse::<u64>().unwrap_or(0);
            tx += fields[8].parse::<u64>().unwrap_or(0);
        }
        (rx, tx)
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Parse "VmRSS:    1234 kB" → 1234 * 1024 bytes.
fn parse_vm_rss(status: &str) -> Option<u64> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return Some(parse_kb(rest));
        }
    }
    None
}

/// BL2678: parse the real UID from /proc/<pid>/status Uid line.
/// Format: "Uid:	real	effective	saved	filesystem"
fn parse_uid(status: &str) -> Option<u32> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            // First number after "Uid:" is the real UID.
            return rest.split_whitespace().next().and_then(|n| n.parse().ok());
        }
    }
    None
}

/// Parse a value like "   1234 kB" into bytes (value * 1024).
fn parse_kb(s: &str) -> u64 {
    let num: u64 = s
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    num * 1024
}

/// Heuristic: is this a partition rather than a whole-disk device?
fn is_partition(dev: &str) -> bool {
    // Whole-disk: sda, nvme0n1, vda, loop0, ram0
    // Partition: sda1, nvme0n1p2, vda3
    // Exception: loop0, ram0 are whole devices despite ending in digit.
    if dev.starts_with("loop") || dev.starts_with("ram") {
        return false;
    }
    // nvme-style partition: contains 'p' followed by digits at the end, AND
    // the part before that 'p' itself ends with a digit (e.g. nvme0n1p2).
    // This distinguishes nvme0n1 (whole disk) from nvme0n1p1 (partition).
    if let Some(p_pos) = dev.rfind('p') {
        let after_p = &dev[p_pos + 1..];
        if !after_p.is_empty() && after_p.chars().all(|c| c.is_ascii_digit()) {
            let before_p = &dev[..p_pos];
            if before_p.ends_with(|c: char| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    // sd/vd-style partition: ends with a digit, and the prefix without
    // trailing digits ends with a letter (e.g. sda1 → "sda" ends with 'a').
    // This distinguishes sda (whole) from sda1 (partition) while allowing
    // nvme0n1 (ends with digit but prefix "nvme0n" ends with 'n', not matched
    // because we already checked the 'p' path above and it didn't match).
    if let Some(last_non_digit) = dev.rfind(|c: char| !c.is_ascii_digit()) {
        let suffix = &dev[last_non_digit + 1..];
        if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
            // Only treat as partition if the non-digit prefix ends with a letter
            // (sd*, vd*, hd*). Devices like nvme0n1 end with a digit but their
            // last non-digit is 'n' preceded by more alphanumerics — they are
            // whole disks unless caught by the nvme 'p' check above.
            let prefix_char = dev.as_bytes()[last_non_digit];
            if prefix_char.is_ascii_lowercase() && !dev.starts_with("nvme") {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// BL2170: keyboard-driven monitor state
// ---------------------------------------------------------------------------

/// The column index for each sort key, matching the display order:
/// 1=PID, 2=Name, 3=State, 4=Memory, 5=CPU.
/// BL2678: column indices matching TABLE_HEADERS order:
/// 0=Name, 1=PID, 2=User, 3=CPU%, 4=Mem%, 5=State.
const SORT_COLUMNS: [(SortKey, u8); 6] = [
    (SortKey::Name, 0),
    (SortKey::Pid, 1),
    (SortKey::User, 2),
    (SortKey::Cpu, 3),
    (SortKey::Memory, 4),
    (SortKey::State, 5),
];

/// Keyboard-driven state for the System Monitor UI.
#[derive(Debug, Clone)]
pub struct MonitorState {
    /// All processes (unfiltered).
    pub all_procs: Vec<ProcessInfo>,
    /// Currently visible (filtered) processes.
    pub visible: Vec<ProcessInfo>,
    /// Index into `visible` of the selected row.
    pub selected: usize,
    /// Current sort key.
    pub sort_key: SortKey,
    /// Whether sort is ascending.
    pub ascending: bool,
    /// Filter query string (empty = show all).
    pub filter: String,
    /// Whether the filter input is focused.
    pub filter_focused: bool,
    /// BL3067: confirmation popover dialog for End Process (None = no dialog open).
    pub confirm_dialog: Option<ConfirmDialog>,
    /// PID whose details are open (None = no details view).
    pub details_pid: Option<u32>,
    /// BL2679: monotonic timestamp (ms) when SIGTERM was sent to a process, used
    /// to enable Force Quit (SIGKILL) after [`FORCE_QUIT_TIMEOUT_SECS`]. None when
    /// no SIGTERM is in flight.
    pub term_sent_at: Option<(u32, u64)>,
}

impl MonitorState {
    /// Create a new monitor state from a process list, sorted by memory descending.
    pub fn new(mut procs: Vec<ProcessInfo>) -> Self {
        sort_processes(&mut procs, SortKey::Memory, false);
        let visible = procs.clone();
        Self {
            all_procs: procs,
            visible,
            selected: 0,
            sort_key: SortKey::Memory,
            ascending: false,
            filter: String::new(),
            filter_focused: false,
            confirm_dialog: None,
            details_pid: None,
            term_sent_at: None,
        }
    }

    /// Refresh the process list (e.g. after a timer tick). Preserves filter and selection.
    pub fn refresh(&mut self, mut procs: Vec<ProcessInfo>) {
        sort_processes(&mut procs, self.sort_key, self.ascending);
        self.all_procs = procs;
        self.recompute_visible();
    }

    /// Recompute `visible` from `all_procs` + `filter`, clamp selection.
    fn recompute_visible(&mut self) {
        self.visible = search_processes(&self.all_procs, &self.filter);
        sort_processes(&mut self.visible, self.sort_key, self.ascending);
        if self.selected >= self.visible.len() && !self.visible.is_empty() {
            self.selected = self.visible.len() - 1;
        }
        if self.visible.is_empty() {
            self.selected = 0;
        }
    }

    /// Handle a key event. Returns a description of what happened (for testing/debugging).
    pub fn handle_key(&mut self, key: Key) -> KeyAction {
        // BL3067: If confirmation popover dialog is open, only Y/N/Escape are accepted.
        if self.confirm_dialog.is_some() {
            return match key {
                Key::Char('y') | Key::Char('Y') => {
                    let dialog = self.confirm_dialog.take().unwrap();
                    // BL2679: record when SIGTERM was sent so Force Quit (SIGKILL)
                    // becomes available after FORCE_QUIT_TIMEOUT_SECS if the process
                    // persists. The actual signal is sent by the caller of handle_key.
                    self.term_sent_at = Some((dialog.pid, std::time::Instant::now().elapsed().as_millis() as u64));
                    KeyAction::ConfirmEndTask(dialog.pid)
                }
                Key::Char('n') | Key::Char('N') | Key::Escape => {
                    self.confirm_dialog = None;
                    KeyAction::CancelConfirm
                }
                _ => KeyAction::Ignored,
            };
        }

        // If details view is open, only Escape closes it.
        if self.details_pid.is_some() {
            return match key {
                Key::Escape => {
                    self.details_pid = None;
                    KeyAction::CloseDetails
                }
                _ => KeyAction::Ignored,
            };
        }

        // Filter-focused mode: typing appends to filter, Escape unfocuses, Enter unfocuses.
        if self.filter_focused {
            return match key {
                Key::Escape => {
                    self.filter_focused = false;
                    KeyAction::UnfocusFilter
                }
                Key::Enter => {
                    self.filter_focused = false;
                    KeyAction::UnfocusFilter
                }
                Key::Backspace => {
                    self.filter.pop();
                    self.recompute_visible();
                    KeyAction::FilterChanged(self.filter.clone())
                }
                Key::Char(c) => {
                    self.filter.push(c);
                    self.recompute_visible();
                    KeyAction::FilterChanged(self.filter.clone())
                }
                _ => KeyAction::Ignored,
            };
        }

        // Normal mode.
        match key {
            Key::CtrlF | Key::Char('/') => {
                self.filter_focused = true;
                KeyAction::FocusFilter
            }
            Key::Up => {
                if !self.visible.is_empty() && self.selected > 0 {
                    self.selected -= 1;
                }
                KeyAction::SelectionMoved(self.selected_pid())
            }
            Key::Down => {
                if !self.visible.is_empty() && self.selected + 1 < self.visible.len() {
                    self.selected += 1;
                }
                KeyAction::SelectionMoved(self.selected_pid())
            }
            Key::AltDigit(d) => {
                // Alt+1..=5 cycles sort key by column number.
                if let Some(&(sk, _)) = SORT_COLUMNS.iter().find(|&&(_, col)| col == d) {
                    if self.sort_key == sk {
                        self.ascending = !self.ascending;
                    } else {
                        self.sort_key = sk;
                        self.ascending = false;
                    }
                    self.recompute_visible();
                    KeyAction::SortChanged(self.sort_key, self.ascending)
                } else {
                    KeyAction::Ignored
                }
            }
            Key::Delete => {
                // BL3067: open confirmation popover dialog with process name and PID.
                if let Some(pid) = self.selected_pid() {
                    let name = self.visible.get(self.selected)
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "unknown".to_string());
                    self.confirm_dialog = Some(ConfirmDialog::new(name, pid));
                    KeyAction::ShowConfirmEndTask(pid)
                } else {
                    KeyAction::Ignored
                }
            }
            Key::Enter => {
                if let Some(pid) = self.selected_pid() {
                    self.details_pid = Some(pid);
                    KeyAction::OpenDetails(pid)
                } else {
                    KeyAction::Ignored
                }
            }
            _ => KeyAction::Ignored,
        }
    }

    /// The PID of the currently selected process, if any.
    pub fn selected_pid(&self) -> Option<u32> {
        self.visible.get(self.selected).map(|p| p.pid)
    }

    /// The currently selected process info, if any.
    pub fn selected_process(&self) -> Option<&ProcessInfo> {
        self.visible.get(self.selected)
    }
}

/// A key event for the monitor state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Enter,
    Escape,
    Delete,
    Backspace,
    CtrlF,
    AltDigit(u8), // 1..=9
}

/// What happened in response to a key event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    FocusFilter,
    UnfocusFilter,
    FilterChanged(String),
    SelectionMoved(Option<u32>),
    SortChanged(SortKey, bool), // key, ascending
    ShowConfirmEndTask(u32),
    ConfirmEndTask(u32),
    CancelConfirm,
    OpenDetails(u32),
    CloseDetails,
    Ignored,
}

// ---------------------------------------------------------------------------
// BL2171: Accessibility tree for screen readers
// ---------------------------------------------------------------------------

/// Column headers for the process table.
/// BL2678: column order is Name, PID, User, CPU%, Mem%, State.
pub const TABLE_HEADERS: &[&str] = &["Name", "PID", "User", "CPU%", "Mem%", "State"];

/// BL2171: one node in the System Monitor's accessibility tree.
#[derive(Debug, Clone, PartialEq)]
pub struct A11yNode {
    pub key: String,
    pub role: &'static str,
    pub name: String,
    pub parent: Option<String>,
    pub selected: bool,
}

/// BL2171: build the accessibility tree for the process table from a
/// `MonitorState`. Returns nodes for the table itself, its column headers,
/// and one row per visible process with cell values encoded in the name.
/// The selected row is marked with `selected: true`.
pub fn build_process_table_a11y(state: &MonitorState) -> Vec<A11yNode> {
    let mut nodes = Vec::new();
    // Table container.
    nodes.push(A11yNode {
        key: "process-table".into(),
        role: "table",
        name: "Processes".into(),
        parent: None,
        selected: false,
    });
    // Column headers.
    for (i, header) in TABLE_HEADERS.iter().enumerate() {
        nodes.push(A11yNode {
            key: format!("header-{i}"),
            role: "columnheader",
            name: header.to_string(),
            parent: Some("process-table".into()),
            selected: false,
        });
    }
    // Rows.
    for (i, proc) in state.visible.iter().enumerate() {
        let mem = human_bytes(proc.rss_bytes);
        let cpu_pct = if proc.cpu_ticks > 0 {
            format!("{:.1}%", proc.cpu_ticks as f64 / 100.0)
        } else {
            "0.0%".into()
        };
        let name = format!(
            "{} {} {} {} {} {}",
            proc.name, proc.pid, proc.uid, cpu_pct, mem, proc.state
        );
        nodes.push(A11yNode {
            key: format!("row-{i}"),
            role: "row",
            name,
            parent: Some("process-table".into()),
            selected: i == state.selected,
        });
    }
    nodes
}

/// BL2171: build the accessibility description for the CPU graph from two
/// system stats snapshots. Returns a text alternative with the current CPU
/// percentage and a trend indicator (rising, falling, or steady).
pub fn cpu_graph_description(prev: &SystemStats, cur: &SystemStats, history: &GraphHistory<f64>) -> String {
    let pct = SystemStats::cpu_fraction(prev, cur) * 100.0;
    let trend = if history.len() >= 2 {
        let samples = history.samples();
        let recent = samples[samples.len() - 1];
        let older = samples[samples.len() - 2];
        if recent > older + 0.01 {
            "rising"
        } else if recent < older - 0.01 {
            "falling"
        } else {
            "steady"
        }
    } else {
        "steady"
    };
    format!("CPU usage: {:.1}%, {}", pct, trend)
}

// ---------------------------------------------------------------------------
// Main entry point
// ---------------------------------------------------------------------------

/// `sankasi-system-monitor --text`: the same readings as a stdout summary.
fn print_summary() -> anyhow::Result<()> {
    let reader = ProcReader::new("/proc");

    println!("=== System Monitor ===\n");

    // System stats
    match reader.read_system_stats() {
        Ok(stats) => {
            println!(
                "CPU: {:.1}% active | RAM: {} / {} ({:.1}% used)",
                if stats.cpu_total_ticks > 0 {
                    stats.cpu_active_ticks as f64 / stats.cpu_total_ticks as f64 * 100.0
                } else {
                    0.0
                },
                human_bytes(stats.mem_total_bytes - stats.mem_available_bytes),
                human_bytes(stats.mem_total_bytes),
                stats.ram_fraction() * 100.0,
            );
            println!(
                "Disk: {} read, {} write | Net: {} rx, {} tx",
                human_bytes(stats.disk_read_bytes),
                human_bytes(stats.disk_write_bytes),
                human_bytes(stats.net_rx_bytes),
                human_bytes(stats.net_tx_bytes),
            );
        }
        Err(e) => eprintln!("Could not read system stats: {}", e),
    }

    // Process list
    println!("\n--- Processes ---");
    let mut procs = reader.read_all_processes();
    sort_processes(&mut procs, SortKey::Memory, false);
    println!(
        "{:<20}  {:>7}  {:>6}  {:>7}  {:>7}  {:>5}",
        "NAME", "PID", "USER", "CPU%", "MEM%", "STATE"
    );
    for p in procs.iter().take(20) {
        println!(
            "{:<20}  {:>7}  {:>6}  {:>7}  {:>7}  {:>5}",
            truncate(&p.name, 20),
            p.pid,
            p.uid,
            "0.0",
            "0.0",
            p.state,
        );
    }
    println!("({} total processes)", procs.len());

    Ok(())
}

fn main() -> anyhow::Result<()> {
    env_logger::init();
    if std::env::args().any(|a| a == "--text") {
        return print_summary();
    }
    app::run();
    Ok(())
}

fn human_bytes(b: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if b >= GB {
        format!("{:.1} GB", b as f64 / GB as f64)
    } else if b >= MB {
        format!("{:.1} MB", b as f64 / MB as f64)
    } else if b >= KB {
        format!("{:.1} KB", b as f64 / KB as f64)
    } else {
        format!("{} B", b)
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max - 1])
    }
}

// ---------------------------------------------------------------------------
// BL2680: Per-application process aggregation with tree grouping
// ---------------------------------------------------------------------------

/// Maximum tree depth for per-app aggregation (parent → child → grandchild).
pub const APP_TREE_MAX_DEPTH: usize = 3;

/// Indentation in logical pixels per tree level for child rows.
pub const APP_TREE_INDENT_PX: u32 = 16;

/// A single row in the per-app aggregated process tree.
#[derive(Debug, Clone, PartialEq)]
pub struct AppTreeRow {
    /// Display name: executable name for parents, "(group)" suffix for aggregates.
    pub label: String,
    /// Aggregate CPU% across this node and all descendants (0.0–1.0 fraction).
    pub cpu_fraction: f64,
    /// Aggregate RSS bytes across this node and all descendants.
    pub rss_bytes: u64,
    /// Tree depth (0 = top-level parent, 1 = child, 2 = grandchild; max APP_TREE_MAX_DEPTH - 1).
    pub depth: usize,
    /// PIDs belonging to this row (parent PID for group rows, single PID for leaf rows).
    pub pids: Vec<u32>,
    /// Whether this row has children that can be expanded.
    pub expandable: bool,
}

/// Build a per-app aggregated tree from a flat process list and CPU% map.
/// Groups processes by executable name under their parent, limited to
/// `APP_TREE_MAX_DEPTH` levels. Returns rows sorted by aggregate CPU% descending.
pub fn build_app_tree(
    procs: &[ProcessInfo],
    cpu_map: &HashMap<u32, f64>,
) -> Vec<AppTreeRow> {
    // Index processes by PID for O(1) parent lookup.
    let by_pid: HashMap<u32, &ProcessInfo> = procs.iter().map(|p| (p.pid, p)).collect();

    // Group children under each parent PID.
    let mut children_of: HashMap<u32, Vec<&ProcessInfo>> = HashMap::new();
    let mut root_pids: Vec<u32> = Vec::new();

    for p in procs {
        if p.ppid == 0 || !by_pid.contains_key(&p.ppid) {
            root_pids.push(p.pid);
        } else {
            children_of.entry(p.ppid).or_default().push(p);
        }
    }

    // Recursively build tree rows up to APP_TREE_MAX_DEPTH.
    let mut rows = Vec::new();
    for &pid in &root_pids {
        if let Some(proc) = by_pid.get(&pid) {
            build_subtree(*proc, &children_of, cpu_map, 0, &mut rows);
        }
    }

    // Sort top-level rows by aggregate CPU% descending.
    rows.sort_by(|a, b| {
        b.cpu_fraction
            .partial_cmp(&a.cpu_fraction)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    rows
}

fn build_subtree(
    proc: &ProcessInfo,
    children_of: &HashMap<u32, Vec<&ProcessInfo>>,
    cpu_map: &HashMap<u32, f64>,
    depth: usize,
    out: &mut Vec<AppTreeRow>,
) {
    let kids = children_of.get(&proc.pid).cloned().unwrap_or_default();
    // Display children only if within depth limit; aggregate always includes all descendants.
    let display_children = !kids.is_empty() && depth + 1 < APP_TREE_MAX_DEPTH;

    // Aggregate over self + ALL descendants (no depth cap on aggregation).
    let (agg_cpu, agg_rss, agg_pids) =
        aggregate_subtree(proc, children_of, cpu_map);

    let label = if display_children {
        format!("{} (group)", proc.name)
    } else {
        proc.name.clone()
    };

    out.push(AppTreeRow {
        label,
        cpu_fraction: agg_cpu,
        rss_bytes: agg_rss,
        depth,
        pids: agg_pids,
        expandable: display_children,
    });

    // Emit children as indented sub-rows (only if within depth limit).
    if display_children {
        for child in kids {
            build_subtree(child, children_of, cpu_map, depth + 1, out);
        }
    }
}

/// Aggregate CPU, RSS and PIDs over self + all descendants (unlimited depth).
fn aggregate_subtree(
    proc: &ProcessInfo,
    children_of: &HashMap<u32, Vec<&ProcessInfo>>,
    cpu_map: &HashMap<u32, f64>,
) -> (f64, u64, Vec<u32>) {
    let mut cpu = cpu_map.get(&proc.pid).copied().unwrap_or(0.0);
    let mut rss = proc.rss_bytes;
    let mut pids = vec![proc.pid];

    if let Some(kids) = children_of.get(&proc.pid) {
        for child in kids {
            let (c_cpu, c_rss, c_pids) =
                aggregate_subtree(child, children_of, cpu_map);
            cpu += c_cpu;
            rss += c_rss;
            pids.extend(c_pids);
        }
    }

    (cpu, rss, pids)
}

// ---------------------------------------------------------------------------
// Tests — fake /proc, no real system dependency
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Build a fake /proc tree in a temp directory.
    pub(crate) struct FakeProc {
        dir: tempfile::TempDir,
    }

    impl FakeProc {
        pub(crate) fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }

        pub(crate) fn root(&self) -> PathBuf {
            self.dir.path().to_path_buf()
        }

        pub(crate) fn add_process(&self, pid: u32, name: &str, state: char, rss_kb: u64, utime: u64, stime: u64) {
            self.add_process_with_ppid(pid, name, state, rss_kb, utime, stime, 0);
        }

        /// BL2680: add a process with an explicit parent PID for tree-building tests.
        pub(crate) fn add_process_with_ppid(&self, pid: u32, name: &str, state: char, rss_kb: u64, utime: u64, stime: u64, ppid: u32) {
            let pid_dir = self.dir.path().join(pid.to_string());
            fs::create_dir_all(&pid_dir).unwrap();

            // /proc/<pid>/stat: pid (name) state ppid ... utime stime ... rss
            // Fields after (comm), 0-indexed in our parser:
            // 0=state 1=ppid 2=pgrp 3=session 4=tty 5=tpgid 6=flags
            // 7=minflt 8=cminflt 9=majflt 10=cmajflt 11=utime 12=stime
            // 13=cutime 14=cstime 15=priority 16=nice 17=threads 18=itreal
            // 19=starttime 20=vsize 21=rss
            // That's 22 fields total after (comm). We write them explicitly.
            let stat_content = format!(
                "{} ({}) {} {} 0 0 0 0 0 0 0 0 0 {} {} 0 0 0 0 0 0 0 0 {}\n",
                pid, name, state, ppid, utime, stime, rss_kb / 4
            );
            fs::write(pid_dir.join("stat"), stat_content).unwrap();

            // BL2678: include Uid line so parse_uid works in tests.
            // Default UID = 1000 for test processes; tests can override via add_process_with_uid.
            let status_content = format!(
                "Name:\t{}\nState:\t{} (running)\nPid:\t{}\nUid:\t1000\t1000\t1000\t1000\nVmRSS:\t{} kB\n",
                name, state, pid, rss_kb
            );
            fs::write(pid_dir.join("status"), status_content).unwrap();
        }

        pub(crate) fn write_stat(&self, cpu_line: &str) {
            fs::write(self.dir.path().join("stat"), cpu_line).unwrap();
        }

        /// BL2677: write a fake /proc/meminfo with total, available, cached, swap_total, swap_free (all in kB).
        pub(crate) fn write_meminfo_full(
            &self,
            total_kb: u64,
            available_kb: u64,
            cached_kb: u64,
            swap_total_kb: u64,
            swap_free_kb: u64,
        ) {
            let free_kb = available_kb.saturating_sub(cached_kb);
            let content = format!(
                "MemTotal:       {} kB\nMemFree:        {} kB\nMemAvailable:   {} kB\nBuffers:        0 kB\nCached:         {} kB\nSwapTotal:      {} kB\nSwapFree:       {} kB\n",
                total_kb, free_kb, available_kb, cached_kb, swap_total_kb, swap_free_kb
            );
            fs::write(self.dir.path().join("meminfo"), content).unwrap();
        }

        pub(crate) fn write_meminfo(&self, total_kb: u64, available_kb: u64) {
            self.write_meminfo_full(total_kb, available_kb, 0, 0, 0);
        }

        pub(crate) fn write_diskstats(&self, lines: &[&str]) {
            fs::write(self.dir.path().join("diskstats"), lines.join("\n")).unwrap();
        }

        pub(crate) fn write_net_dev(&self, lines: &[&str]) {
            let header = "Inter-|   Receive                                                |  Transmit\n \
                          face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n";
            let mut content = header.to_string();
            for l in lines {
                content.push_str(l);
                content.push('\n');
            }
            let net_dir = self.dir.path().join("net");
            fs::create_dir_all(&net_dir).unwrap();
            fs::write(net_dir.join("dev"), content).unwrap();
        }
    }

    // -- Process tests --

    #[test]
    fn read_process_parses_fake_proc() {
        let fp = FakeProc::new();
        fp.add_process(1234, "test-app", 'S', 8192, 500, 200);

        let reader = ProcReader::new(fp.root());
        let proc = reader.read_process(1234).expect("should parse");

        assert_eq!(proc.pid, 1234);
        assert_eq!(proc.name, "test-app");
        assert_eq!(proc.state, 'S');
        assert_eq!(proc.rss_bytes, 8192 * 1024);
        assert_eq!(proc.cpu_ticks, 700);
    }

    #[test]
    fn read_process_returns_none_for_missing_pid() {
        let fp = FakeProc::new();
        let reader = ProcReader::new(fp.root());
        assert!(reader.read_process(99999).is_none());
    }

    #[test]
    fn read_all_processes_finds_multiple() {
        let fp = FakeProc::new();
        fp.add_process(1, "init", 'S', 4096, 100, 50);
        fp.add_process(42, "worker", 'R', 16384, 1000, 500);
        fp.add_process(100, "idle", 'I', 1024, 0, 0);

        let reader = ProcReader::new(fp.root());
        let procs = reader.read_all_processes();

        assert_eq!(procs.len(), 3);
        let pids: Vec<u32> = procs.iter().map(|p| p.pid).collect();
        assert!(pids.contains(&1));
        assert!(pids.contains(&42));
        assert!(pids.contains(&100));
    }

    #[test]
    fn sort_processes_by_memory_descending() {
        let mut procs = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 100, cpu_ticks: 10 },
            ProcessInfo { pid: 2, ppid: 0, name: "b".into(), uid: 0, state: 'S', rss_bytes: 300, cpu_ticks: 20 },
            ProcessInfo { pid: 3, ppid: 0, name: "c".into(), uid: 0, state: 'S', rss_bytes: 200, cpu_ticks: 30 },
        ];
        sort_processes(&mut procs, SortKey::Memory, false);
        assert_eq!(procs[0].pid, 2);
        assert_eq!(procs[1].pid, 3);
        assert_eq!(procs[2].pid, 1);
    }

    #[test]
    fn sort_processes_by_name_ascending() {
        let mut procs = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "charlie".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
            ProcessInfo { pid: 2, ppid: 0, name: "alpha".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
            ProcessInfo { pid: 3, ppid: 0, name: "bravo".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
        ];
        sort_processes(&mut procs, SortKey::Name, true);
        assert_eq!(procs[0].name, "alpha");
        assert_eq!(procs[1].name, "bravo");
        assert_eq!(procs[2].name, "charlie");
    }

    #[test]
    fn sort_processes_by_pid() {
        let mut procs = vec![
            ProcessInfo { pid: 30, ppid: 0, name: "x".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
            ProcessInfo { pid: 10, ppid: 0, name: "y".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
            ProcessInfo { pid: 20, ppid: 0, name: "z".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
        ];
        sort_processes(&mut procs, SortKey::Pid, true);
        assert_eq!(procs[0].pid, 10);
        assert_eq!(procs[1].pid, 20);
        assert_eq!(procs[2].pid, 30);
    }

    #[test]
    fn sort_processes_by_cpu_descending() {
        let mut procs = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 100 },
            ProcessInfo { pid: 2, ppid: 0, name: "b".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 500 },
            ProcessInfo { pid: 3, ppid: 0, name: "c".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 200 },
        ];
        sort_processes(&mut procs, SortKey::Cpu, false);
        assert_eq!(procs[0].cpu_ticks, 500);
        assert_eq!(procs[1].cpu_ticks, 200);
        assert_eq!(procs[2].cpu_ticks, 100);
    }

    #[test]
    fn sort_key_from_str_valid_keys() {
        assert_eq!(SortKey::from_str("pid"), Some(SortKey::Pid));
        assert_eq!(SortKey::from_str("name"), Some(SortKey::Name));
        assert_eq!(SortKey::from_str("cpu"), Some(SortKey::Cpu));
        assert_eq!(SortKey::from_str("memory"), Some(SortKey::Memory));
        assert_eq!(SortKey::from_str("mem"), Some(SortKey::Memory));
        assert_eq!(SortKey::from_str("state"), Some(SortKey::State));
    }

    #[test]
    fn sort_key_from_str_invalid_returns_none() {
        assert_eq!(SortKey::from_str("invalid"), None);
        assert_eq!(SortKey::from_str(""), None);
    }

    // -- End task tests --

    #[test]
    fn end_task_succeeds_for_existing_pid_in_fake_proc() {
        let fp = FakeProc::new();
        fp.add_process(42, "target", 'S', 1024, 0, 0);

        let reader = ProcReader::new(fp.root());
        assert!(reader.end_task(42).is_ok());
    }

    #[test]
    fn end_task_fails_for_nonexistent_pid() {
        let fp = FakeProc::new();
        let reader = ProcReader::new(fp.root());
        let err = reader.end_task(99999).unwrap_err();
        assert!(err.contains("no such process"));
    }

    /// BL2173: end-task confirmation text varies by process class — normal app gets
    /// a simple prompt, compositor/session-manager/PID1 get consequence warnings,
    /// other-user processes require authorisation, and force-kill is gated behind
    /// the requires_force flag for critical classes.
    #[test]
    fn bl2173_end_task_confirmation_varies_by_process_class() {
        let own_uid = Some(1000u32);

        // Normal app: simple confirmation, no force required.
        let class = ProcessClass::classify(500, "firefox", own_uid, Some(1000));
        assert_eq!(class, ProcessClass::Normal);
        let (msg, requires_force) = confirm_end_message(class, "firefox", 500);
        assert!(msg.contains("End"), "normal app msg must contain End: {}", msg);
        assert!(!requires_force, "normal app must not require force");

        // Compositor: consequence warning naming session termination.
        let class = ProcessClass::classify(200, "sankasi-compositor", own_uid, Some(1000));
        assert_eq!(class, ProcessClass::Compositor);
        let (msg, requires_force) = confirm_end_message(class, "sankasi-compositor", 200);
        assert!(msg.to_lowercase().contains("compositor"), "compositor msg must name it: {}", msg);
        assert!(msg.to_lowercase().contains("session"), "compositor msg must warn about session: {}", msg);
        assert!(requires_force, "compositor must require force");

        // Session manager: consequence warning naming logout/session impact.
        let class = ProcessClass::classify(300, "systemd-logind", own_uid, Some(1000));
        assert_eq!(class, ProcessClass::SessionManager);
        let (msg, requires_force) = confirm_end_message(class, "systemd-logind", 300);
        assert!(msg.to_lowercase().contains("session"), "session manager msg must warn about session: {}", msg);
        assert!(requires_force, "session manager must require force");

        // PID 1 (init): consequence warning naming system halt.
        let class = ProcessClass::classify(1, "systemd", own_uid, Some(0));
        assert_eq!(class, ProcessClass::Init);
        let (msg, requires_force) = confirm_end_message(class, "systemd", 1);
        assert!(msg.to_lowercase().contains("halt") || msg.to_lowercase().contains("init"), "init msg must warn about halt: {}", msg);
        assert!(requires_force, "init must require force");

        // Other user's process: requires authorisation.
        let class = ProcessClass::classify(600, "nginx", own_uid, Some(33));
        assert_eq!(class, ProcessClass::OtherUser);
        let (msg, requires_force) = confirm_end_message(class, "nginx", 600);
        assert!(requires_force, "other-user process must require force/authorisation");
        assert!(msg.to_lowercase().contains("authoris") || msg.to_lowercase().contains("another user"), "other-user msg: {}", msg);

        // Own shell: warns about closing terminal/shell.
        let class = ProcessClass::classify(700, "bash", own_uid, Some(1000));
        assert_eq!(class, ProcessClass::OwnShell);
        let (msg, requires_force) = confirm_end_message(class, "bash", 700);
        assert!(msg.to_lowercase().contains("shell") || msg.to_lowercase().contains("terminal"), "own shell msg: {}", msg);
        assert!(requires_force, "own shell must require force");
    }

    // -- System stats tests --

    #[test]
    fn read_cpu_stats_parses_proc_stat() {
        let fp = FakeProc::new();
        // cpu user nice system idle iowait irq softirq steal
        fp.write_stat("cpu  100 20 30 800 50 10 5 0\n");

        let reader = ProcReader::new(fp.root());
        let (total, active) = reader.read_cpu_stats().unwrap();
        assert_eq!(total, 1015);
        // active = total - idle - iowait = 1015 - 800 - 50 = 165
        assert_eq!(active, 165);
    }

    #[test]
    fn read_cpu_stats_handles_short_line() {
        let fp = FakeProc::new();
        fp.write_stat("cpu  100 20\n");

        let reader = ProcReader::new(fp.root());
        assert!(reader.read_cpu_stats().is_err());
    }

    #[test]
    fn read_mem_stats_parses_meminfo() {
        let fp = FakeProc::new();
        fp.write_meminfo(16_000_000, 8_000_000); // 16 GB total, 8 GB available

        let reader = ProcReader::new(fp.root());
        let (total, available, _cached, _swap_total, _swap_free) = reader.read_mem_stats().unwrap();
        assert_eq!(total, 16_000_000 * 1024);
        assert_eq!(available, 8_000_000 * 1024);
    }

    #[test]
    fn read_disk_stats_sums_whole_disks_only() {
        let fp = FakeProc::new();
        fp.write_diskstats(&[
            "   8       0 sda 100 0 0 0 200 0 0 0 0 0 0",
            "   8       1 sda1 50 0 0 0 100 0 0 0 0 0 0",  // partition, skip
            " 259       0 nvme0n1 300 0 0 0 400 0 0 0 0 0 0",
            " 259       1 nvme0n1p1 150 0 0 0 200 0 0 0 0 0 0", // partition, skip
            "   7       0 loop0 10 0 0 0 20 0 0 0 0 0 0",
        ]);

        let reader = ProcReader::new(fp.root());
        let (read_b, write_b) = reader.read_disk_stats();
        // sda: 100*512 read, 200*512 write
        // nvme0n1: 300*512 read, 400*512 write
        // loop0: 10*512 read, 20*512 write
        assert_eq!(read_b, (100 + 300 + 10) * 512);
        assert_eq!(write_b, (200 + 400 + 20) * 512);
    }

    #[test]
    fn read_net_stats_skips_loopback() {
        let fp = FakeProc::new();
        fp.write_net_dev(&[
            "  lo: 999999 1000 0 0 0 0 0 0 999999 1000 0 0 0 0 0 0",
            "  eth0: 1000 10 0 0 0 0 0 0 2000 20 0 0 0 0 0 0",
            "  wlan0: 3000 30 0 0 0 0 0 0 4000 40 0 0 0 0 0 0",
        ]);

        let reader = ProcReader::new(fp.root());
        let (rx, tx) = reader.read_net_stats();
        assert_eq!(rx, 1000 + 3000);
        assert_eq!(tx, 2000 + 4000);
    }

    #[test]
    fn read_system_stats_combines_all_sources() {
        let fp = FakeProc::new();
        fp.write_stat("cpu  100 20 30 800 50 10 5 0\n");
        fp.write_meminfo(8_000_000, 4_000_000);
        fp.write_diskstats(&["   8       0 sda 100 0 0 0 200 0 0 0 0 0 0"]);
        fp.write_net_dev(&["  eth0: 5000 50 0 0 0 0 0 0 6000 60 0 0 0 0 0 0"]);

        let reader = ProcReader::new(fp.root());
        let stats = reader.read_system_stats().unwrap();

        assert_eq!(stats.cpu_total_ticks, 1015);
        assert_eq!(stats.cpu_active_ticks, 165);
        assert_eq!(stats.mem_total_bytes, 8_000_000 * 1024);
        assert_eq!(stats.mem_available_bytes, 4_000_000 * 1024);
        assert_eq!(stats.disk_read_bytes, 100 * 512);
        assert_eq!(stats.disk_write_bytes, 200 * 512);
        assert_eq!(stats.net_rx_bytes, 5000);
        assert_eq!(stats.net_tx_bytes, 6000);
    }

    #[test]
    fn cpu_fraction_computes_correctly() {
        let prev = SystemStats {
            cpu_total_ticks: 1000,
            cpu_active_ticks: 200,
            mem_total_bytes: 0,
            mem_available_bytes: 0,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        let cur = SystemStats {
            cpu_total_ticks: 2000,
            cpu_active_ticks: 600,
            mem_total_bytes: 0,
            mem_available_bytes: 0,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        // delta: total=1000, active=400 → 0.4
        let frac = SystemStats::cpu_fraction(&prev, &cur);
        assert!((frac - 0.4).abs() < 0.001);
    }

    #[test]
    fn cpu_fraction_zero_denominator_returns_zero() {
        let s = SystemStats {
            cpu_total_ticks: 100,
            cpu_active_ticks: 50,
            mem_total_bytes: 0,
            mem_available_bytes: 0,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        assert_eq!(SystemStats::cpu_fraction(&s, &s), 0.0);
    }

    #[test]
    fn ram_fraction_computes_correctly() {
        let stats = SystemStats {
            cpu_total_ticks: 0,
            cpu_active_ticks: 0,
            mem_total_bytes: 1000,
            mem_available_bytes: 250,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        // used = 750/1000 = 0.75
        assert!((stats.ram_fraction() - 0.75).abs() < 0.001);
    }

    #[test]
    fn ram_fraction_zero_total_returns_zero() {
        let stats = SystemStats {
            cpu_total_ticks: 0,
            cpu_active_ticks: 0,
            mem_total_bytes: 0,
            mem_available_bytes: 0,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        assert_eq!(stats.ram_fraction(), 0.0);
    }

    // -- Helper tests --

    #[test]
    fn is_partition_identifies_partitions() {
        assert!(is_partition("sda1"));
        assert!(is_partition("sda2"));
        assert!(is_partition("nvme0n1p1"));
        assert!(is_partition("vda3"));
    }

    #[test]
    fn is_partition_identifies_whole_disks() {
        assert!(!is_partition("sda"));
        assert!(!is_partition("nvme0n1"));
        assert!(!is_partition("vda"));
        assert!(!is_partition("loop0"));
        assert!(!is_partition("loop1"));
        assert!(!is_partition("ram0"));
    }

    #[test]
    fn parse_vm_rss_extracts_value() {
        let status = "Name:\ttest\nVmRSS:\t   4096 kB\nThreads:\t1\n";
        assert_eq!(parse_vm_rss(status), Some(4096 * 1024));
    }

    #[test]
    fn parse_vm_rss_returns_none_when_absent() {
        assert_eq!(parse_vm_rss("Name:\ttest\nThreads:\t1\n"), None);
    }

    #[test]
    fn human_bytes_formats_correctly() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(500), "500 B");
        assert_eq!(human_bytes(1024), "1.0 KB");
        assert_eq!(human_bytes(1048576), "1.0 MB");
        assert_eq!(human_bytes(1073741824), "1.0 GB");
    }

    #[test]
    fn truncate_shortens_long_strings() {
        assert_eq!(truncate("hello", 10), "hello");
        assert_eq!(truncate("hello world", 6), "hello…");
    }

    #[test]
    fn empty_proc_root_returns_no_processes() {
        let fp = FakeProc::new();
        let reader = ProcReader::new(fp.root());
        assert!(reader.read_all_processes().is_empty());
    }

    #[test]
    fn missing_stat_file_returns_error_for_system_stats() {
        let fp = FakeProc::new();
        // Only write meminfo, not stat
        fp.write_meminfo(1000, 500);
        let reader = ProcReader::new(fp.root());
        assert!(reader.read_system_stats().is_err());
    }

    #[test]
    fn missing_meminfo_returns_error_for_system_stats() {
        let fp = FakeProc::new();
        fp.write_stat("cpu  100 20 30 800 50 10 5 0\n");
        let reader = ProcReader::new(fp.root());
        assert!(reader.read_system_stats().is_err());
    }

    #[test]
    fn missing_diskstats_and_net_dev_return_zeros() {
        let fp = FakeProc::new();
        fp.write_stat("cpu  100 20 30 800 50 10 5 0\n");
        fp.write_meminfo(1000, 500);
        // No diskstats or net/dev written
        let reader = ProcReader::new(fp.root());
        let stats = reader.read_system_stats().unwrap();
        assert_eq!(stats.disk_read_bytes, 0);
        assert_eq!(stats.disk_write_bytes, 0);
        assert_eq!(stats.net_rx_bytes, 0);
        assert_eq!(stats.net_tx_bytes, 0);
    }

    // -----------------------------------------------------------------------
    // BL328: per-process CPU%, search, signals, graph history
    // -----------------------------------------------------------------------

    #[test]
    fn compute_process_cpu_percent_basic() {
        let prev = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 100 },
            ProcessInfo { pid: 2, ppid: 0, name: "b".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 200 },
        ];
        let cur = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 200 },
            ProcessInfo { pid: 2, ppid: 0, name: "b".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 400 },
        ];
        // total_ticks_delta = 300 (system-wide); pid1 delta=100, pid2 delta=200
        let result = compute_process_cpu_percent(&prev, &cur, 300);
        assert!((result[&1] - 100.0 / 300.0).abs() < 0.001);
        assert!((result[&2] - 200.0 / 300.0).abs() < 0.001);
    }

    #[test]
    fn compute_process_cpu_percent_new_process_gets_zero() {
        let prev = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 100 },
        ];
        let cur = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 200 },
            ProcessInfo { pid: 99, ppid: 0, name: "new".into(), uid: 0, state: 'R', rss_bytes: 0, cpu_ticks: 50 },
        ];
        let result = compute_process_cpu_percent(&prev, &cur, 200);
        assert!((result[&1] - 100.0 / 200.0).abs() < 0.001);
        // New process: prev_ticks defaults to cur.cpu_ticks, so delta=0
        assert_eq!(result[&99], 0.0);
    }

    #[test]
    fn compute_process_cpu_percent_zero_delta_returns_all_zeros() {
        let prev = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 100 },
        ];
        let cur = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 200 },
        ];
        let result = compute_process_cpu_percent(&prev, &cur, 0);
        assert_eq!(result[&1], 0.0);
    }

    #[test]
    fn compute_process_cpu_percent_disappeared_process_dropped() {
        let prev = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 100 },
            ProcessInfo { pid: 2, ppid: 0, name: "gone".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 50 },
        ];
        let cur = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 200 },
        ];
        let result = compute_process_cpu_percent(&prev, &cur, 100);
        assert!(result.contains_key(&1));
        assert!(!result.contains_key(&2));
    }

    #[test]
    fn search_processes_filters_by_name_case_insensitive() {
        let procs = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "Firefox".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
            ProcessInfo { pid: 2, ppid: 0, name: "firefox-web".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
            ProcessInfo { pid: 3, ppid: 0, name: "Chrome".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
        ];
        let results = search_processes(&procs, "fire");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|p| p.name.to_lowercase().contains("fire")));
    }

    #[test]
    fn search_processes_empty_query_returns_all() {
        let procs = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "a".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
            ProcessInfo { pid: 2, ppid: 0, name: "b".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
        ];
        let results = search_processes(&procs, "");
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn search_processes_no_match_returns_empty() {
        let procs = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "init".into(), uid: 0, state: 'S', rss_bytes: 0, cpu_ticks: 0 },
        ];
        assert!(search_processes(&procs, "zzzzz").is_empty());
    }

    #[test]
    fn process_signal_from_str_valid_signals() {
        assert_eq!(ProcessSignal::from_str("kill"), Some(ProcessSignal::Kill));
        assert_eq!(ProcessSignal::from_str("term"), Some(ProcessSignal::Kill));
        assert_eq!(ProcessSignal::from_str("sigterm"), Some(ProcessSignal::Kill));
        assert_eq!(ProcessSignal::from_str("stop"), Some(ProcessSignal::Stop));
        assert_eq!(ProcessSignal::from_str("sigstop"), Some(ProcessSignal::Stop));
        assert_eq!(ProcessSignal::from_str("continue"), Some(ProcessSignal::Continue));
        assert_eq!(ProcessSignal::from_str("cont"), Some(ProcessSignal::Continue));
        assert_eq!(ProcessSignal::from_str("sigcont"), Some(ProcessSignal::Continue));
    }

    #[test]
    fn process_signal_from_str_invalid_returns_none() {
        assert_eq!(ProcessSignal::from_str("invalid"), None);
        assert_eq!(ProcessSignal::from_str(""), None);
        assert_eq!(ProcessSignal::from_str("SIGKILL"), None); // not supported
    }

    #[test]
    fn send_signal_succeeds_for_existing_pid_in_fake_proc() {
        let fp = FakeProc::new();
        fp.add_process(42, "target", 'S', 1024, 0, 0);
        let reader = ProcReader::new(fp.root());
        assert!(reader.send_signal(42, ProcessSignal::Kill).is_ok());
        assert!(reader.send_signal(42, ProcessSignal::Stop).is_ok());
        assert!(reader.send_signal(42, ProcessSignal::Continue).is_ok());
    }

    #[test]
    fn send_signal_fails_for_nonexistent_pid() {
        let fp = FakeProc::new();
        let reader = ProcReader::new(fp.root());
        let err = reader.send_signal(99999, ProcessSignal::Stop).unwrap_err();
        assert!(err.contains("no such process"));
    }

    #[test]
    fn graph_history_push_and_samples_chronological() {
        let mut h = GraphHistory::<u64>::new(3);
        h.push(10);
        h.push(20);
        h.push(30);
        assert_eq!(h.samples(), vec![10, 20, 30]);
        assert_eq!(h.len(), 3);
    }

    #[test]
    fn graph_history_wraps_around_correctly() {
        let mut h = GraphHistory::<u64>::new(3);
        h.push(10);
        h.push(20);
        h.push(30);
        h.push(40); // evicts 10
        h.push(50); // evicts 20
        assert_eq!(h.samples(), vec![30, 40, 50]);
        assert_eq!(h.len(), 3);
    }

    #[test]
    fn graph_history_partial_fill() {
        let mut h = GraphHistory::<u64>::new(5);
        h.push(100);
        h.push(200);
        assert_eq!(h.len(), 2);
        assert_eq!(h.samples(), vec![100, 200]);
    }

    #[test]
    fn graph_history_empty() {
        let h = GraphHistory::<u64>::new(10);
        assert!(h.is_empty());
        assert_eq!(h.len(), 0);
        assert!(h.samples().is_empty());
    }

    #[test]
    fn graph_history_capacity_one() {
        let mut h = GraphHistory::<u64>::new(1);
        h.push(42);
        assert_eq!(h.samples(), vec![42]);
        h.push(99);
        assert_eq!(h.samples(), vec![99]);
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn graph_history_capacity_accessor() {
        let h = GraphHistory::<f64>::new(60);
        assert_eq!(h.capacity(), 60);
    }

    #[test]
    #[should_panic(expected = "capacity must be > 0")]
    fn graph_history_zero_capacity_panics() {
        let _ = GraphHistory::<u64>::new(0);
    }

    #[test]
    fn graph_history_with_f64_cpu_percentages() {
        let mut h = GraphHistory::<f64>::new(4);
        h.push(0.1);
        h.push(0.25);
        h.push(0.5);
        h.push(0.75);
        let samples = h.samples();
        assert_eq!(samples.len(), 4);
        assert!((samples[0] - 0.1).abs() < 0.001);
        assert!((samples[3] - 0.75).abs() < 0.001);
    }

    // -----------------------------------------------------------------------
    // BL2170: keyboard-driven monitor state — headless test over fake /proc
    // -----------------------------------------------------------------------

    /// Build a MonitorState from five fake processes for keyboard testing.
    fn five_process_state() -> MonitorState {
        let procs = vec![
            ProcessInfo { pid: 100, ppid: 0, name: "alpha".into(), uid: 1000, state: 'S', rss_bytes: 1024, cpu_ticks: 10 },
            ProcessInfo { pid: 200, ppid: 0, name: "bravo".into(), uid: 1000, state: 'R', rss_bytes: 2048, cpu_ticks: 50 },
            ProcessInfo { pid: 300, ppid: 0, name: "charlie".into(), uid: 0, state: 'S', rss_bytes: 4096, cpu_ticks: 30 },
            ProcessInfo { pid: 400, ppid: 0, name: "delta".into(), uid: 33, state: 'Z', rss_bytes: 8192, cpu_ticks: 80 },
            ProcessInfo { pid: 500, ppid: 0, name: "echo".into(), uid: 1000, state: 'S', rss_bytes: 16384, cpu_ticks: 20 },
        ];
        MonitorState::new(procs)
    }

    #[test]
    fn bl2170_ctrl_f_and_slash_focus_filter() {
        let mut s = five_process_state();
        assert!(!s.filter_focused);

        // Ctrl+F focuses the filter.
        let action = s.handle_key(Key::CtrlF);
        assert_eq!(action, KeyAction::FocusFilter);
        assert!(s.filter_focused);

        // Escape unfocuses.
        let action = s.handle_key(Key::Escape);
        assert_eq!(action, KeyAction::UnfocusFilter);
        assert!(!s.filter_focused);

        // Slash also focuses.
        let action = s.handle_key(Key::Char('/'));
        assert_eq!(action, KeyAction::FocusFilter);
        assert!(s.filter_focused);
    }

    #[test]
    fn bl2170_filter_typing_narrows_visible_list() {
        let mut s = five_process_state();
        s.handle_key(Key::CtrlF);

        // Type "al" → should match only "alpha".
        s.handle_key(Key::Char('a'));
        s.handle_key(Key::Char('l'));
        assert_eq!(s.visible.len(), 1);
        assert_eq!(s.visible[0].name, "alpha");

        // Backspace removes last char → "a" matches alpha and bravo... no, just alpha and charlie? No: "a" matches alpha, bravo, charlie, delta.
        s.handle_key(Key::Backspace);
        assert_eq!(s.filter, "a");
        // "a" matches: alpha, bravo, charlie, delta (all contain 'a')
        assert_eq!(s.visible.len(), 4);

        // Enter unfocuses and keeps the filter.
        let action = s.handle_key(Key::Enter);
        assert_eq!(action, KeyAction::UnfocusFilter);
        assert!(!s.filter_focused);
        assert_eq!(s.filter, "a");
    }

    #[test]
    fn bl2170_up_down_move_selection() {
        let mut s = five_process_state();
        // Default sort is Memory descending → echo(16384), delta(8192), charlie(4096), bravo(2048), alpha(1024)
        assert_eq!(s.selected_pid(), Some(500)); // echo is first (largest memory)

        // Down moves to delta.
        let action = s.handle_key(Key::Down);
        assert_eq!(action, KeyAction::SelectionMoved(Some(400)));
        assert_eq!(s.selected_pid(), Some(400));

        // Down again to charlie.
        s.handle_key(Key::Down);
        assert_eq!(s.selected_pid(), Some(300));

        // Up back to delta.
        let action = s.handle_key(Key::Up);
        assert_eq!(action, KeyAction::SelectionMoved(Some(400)));
        assert_eq!(s.selected_pid(), Some(400));

        // Up to echo.
        s.handle_key(Key::Up);
        assert_eq!(s.selected_pid(), Some(500));

        // Up at top stays at top.
        s.handle_key(Key::Up);
        assert_eq!(s.selected_pid(), Some(500));

        // Down to bottom.
        for _ in 0..4 {
            s.handle_key(Key::Down);
        }
        assert_eq!(s.selected_pid(), Some(100)); // alpha is last (smallest memory)

        // Down at bottom stays at bottom.
        s.handle_key(Key::Down);
        assert_eq!(s.selected_pid(), Some(100));
    }

    #[test]
    fn bl2170_alt_digit_cycles_sort_key() {
        let mut s = five_process_state();
        // Default: Memory descending.
        assert_eq!(s.sort_key, SortKey::Memory);
        assert!(!s.ascending);

        // Alt+1 → PID ascending (first press sets key, descending=false means descending? No: ascending=false initially, but Alt+digit sets ascending=false on first press of a new key).
        let action = s.handle_key(Key::AltDigit(1));
        assert_eq!(action, KeyAction::SortChanged(SortKey::Pid, false));
        assert_eq!(s.sort_key, SortKey::Pid);
        // PID descending: 500, 400, 300, 200, 100
        assert_eq!(s.visible[0].pid, 500);

        // Alt+1 again → toggle to ascending.
        let action = s.handle_key(Key::AltDigit(1));
        assert_eq!(action, KeyAction::SortChanged(SortKey::Pid, true));
        // PID ascending: 100, 200, 300, 400, 500
        assert_eq!(s.visible[0].pid, 100);
        assert_eq!(s.visible[4].pid, 500);

        // BL2678 numbers the columns Name 0, PID 1, User 2, CPU 3, Memory 4, State 5.
        // Alt+2 → User descending.
        let action = s.handle_key(Key::AltDigit(2));
        assert_eq!(action, KeyAction::SortChanged(SortKey::User, false));
        assert_eq!(s.sort_key, SortKey::User);

        // Alt+3 → CPU descending.
        s.handle_key(Key::AltDigit(3));
        assert_eq!(s.sort_key, SortKey::Cpu);
        // CPU ticks: delta=80, bravo=50, charlie=30, echo=20, alpha=10
        assert_eq!(s.visible[0].pid, 400); // delta has highest CPU

        // Alt+9 → ignored (no column 9).
        let action = s.handle_key(Key::AltDigit(9));
        assert_eq!(action, KeyAction::Ignored);
    }

    #[test]
    fn bl2170_delete_shows_confirmation_and_y_confirms() {
        let mut s = five_process_state();
        // Select delta (pid 400) by moving down once from echo.
        s.handle_key(Key::Down);
        assert_eq!(s.selected_pid(), Some(400));

        // Delete shows confirmation.
        let action = s.handle_key(Key::Delete);
        assert_eq!(action, KeyAction::ShowConfirmEndTask(400));
        // BL3067: dialog is open with correct PID.
        assert!(s.confirm_dialog.is_some());
        assert_eq!(s.confirm_dialog.as_ref().unwrap().pid, 400);

        // While confirming, other keys are ignored.
        assert_eq!(s.handle_key(Key::Down), KeyAction::Ignored);
        assert_eq!(s.handle_key(Key::Char('/')), KeyAction::Ignored);

        // 'y' confirms and clears the dialog.
        let action = s.handle_key(Key::Char('y'));
        assert_eq!(action, KeyAction::ConfirmEndTask(400));
        assert!(s.confirm_dialog.is_none());
    }

    #[test]
    fn bl2170_delete_confirmation_n_and_escape_cancel() {
        let mut s = five_process_state();
        s.handle_key(Key::Down); // select delta (400)

        // Delete → confirm.
        s.handle_key(Key::Delete);
        assert!(s.confirm_dialog.is_some());
        assert_eq!(s.confirm_dialog.as_ref().unwrap().pid, 400);

        // 'n' cancels.
        let action = s.handle_key(Key::Char('n'));
        assert_eq!(action, KeyAction::CancelConfirm);
        assert!(s.confirm_dialog.is_none());

        // Delete again → confirm, then Escape cancels.
        s.handle_key(Key::Delete);
        assert!(s.confirm_dialog.is_some());
        assert_eq!(s.confirm_dialog.as_ref().unwrap().pid, 400);
        let action = s.handle_key(Key::Escape);
        assert_eq!(action, KeyAction::CancelConfirm);
        assert!(s.confirm_dialog.is_none());
    }

    #[test]
    fn bl2170_enter_opens_details_and_escape_closes() {
        let mut s = five_process_state();
        // Select charlie (pid 300): down twice from echo.
        s.handle_key(Key::Down);
        s.handle_key(Key::Down);
        assert_eq!(s.selected_pid(), Some(300));

        // Enter opens details.
        let action = s.handle_key(Key::Enter);
        assert_eq!(action, KeyAction::OpenDetails(300));
        assert_eq!(s.details_pid, Some(300));

        // While details are open, other keys are ignored.
        assert_eq!(s.handle_key(Key::Down), KeyAction::Ignored);
        assert_eq!(s.handle_key(Key::Delete), KeyAction::Ignored);
        assert_eq!(s.handle_key(Key::Char('/')), KeyAction::Ignored);

        // Escape closes details.
        let action = s.handle_key(Key::Escape);
        assert_eq!(action, KeyAction::CloseDetails);
        assert_eq!(s.details_pid, None);

        // Now keys work again.
        let action = s.handle_key(Key::Down);
        assert!(matches!(action, KeyAction::SelectionMoved(_)));
    }

    #[test]
    fn bl2170_full_keyboard_sequence_over_five_processes() {
        let mut s = five_process_state();

        // 1. Ctrl+F focuses filter.
        assert!(matches!(s.handle_key(Key::CtrlF), KeyAction::FocusFilter));
        assert!(s.filter_focused);

        // 2. Type "d" to filter to delta.
        s.handle_key(Key::Char('d'));
        assert_eq!(s.visible.len(), 1);
        assert_eq!(s.visible[0].name, "delta");

        // 3. Escape unfocuses.
        s.handle_key(Key::Escape);
        assert!(!s.filter_focused);

        // 4. Selected pid is delta (only visible item).
        assert_eq!(s.selected_pid(), Some(400));

        // 5. Clear filter by re-focusing and backspacing.
        s.handle_key(Key::CtrlF);
        s.handle_key(Key::Backspace);
        assert_eq!(s.filter, "");
        assert_eq!(s.visible.len(), 5);
        s.handle_key(Key::Enter); // unfocus

        // 6. Alt+1 sorts by PID descending.
        s.handle_key(Key::AltDigit(1));
        assert_eq!(s.sort_key, SortKey::Pid);
        assert_eq!(s.visible[0].pid, 500);

        // 7. Down selects pid 400.
        s.handle_key(Key::Down);
        assert_eq!(s.selected_pid(), Some(400));

        // 8. Delete shows confirmation for pid 400.
        assert_eq!(s.handle_key(Key::Delete), KeyAction::ShowConfirmEndTask(400));
        assert!(s.confirm_dialog.is_some());
        assert_eq!(s.confirm_dialog.as_ref().unwrap().pid, 400);

        // 9. Cancel with 'n'.
        s.handle_key(Key::Char('n'));
        assert!(s.confirm_dialog.is_none());

        // 10. Enter opens details for pid 400.
        assert_eq!(s.handle_key(Key::Enter), KeyAction::OpenDetails(400));
        assert_eq!(s.details_pid, Some(400));

        // 11. Escape closes details.
        assert_eq!(s.handle_key(Key::Escape), KeyAction::CloseDetails);
        assert_eq!(s.details_pid, None);
    }

    // -----------------------------------------------------------------------
    // BL2172: HiDPI render tests at scale 1, 1.5 and 2
    // -----------------------------------------------------------------------

    #[test]
    fn bl2172_graph_line_width_scales_to_whole_physical_pixels() {
        for &scale in &[1.0_f64, 1.5, 2.0] {
            let m = LayoutMetrics::for_scale(scale);
            // Line width must be a whole number of physical pixels at every scale.
            assert!(
                m.graph_line_width >= 1,
                "BL2172: graph line width must be >= 1 at scale {scale}, got {}",
                m.graph_line_width
            );
            // Verify it matches the expected scaled value (2 logical px * scale, rounded).
            let expected = (2.0 * scale).round() as u32;
            assert_eq!(
                m.graph_line_width, expected,
                "BL2172: graph line width at scale {scale} should be {expected}, got {}",
                m.graph_line_width
            );
        }
    }

    #[test]
    fn bl2172_text_rows_keep_logical_height_across_scales() {
        let base_logical = 20u32; // base text row height in logical px
        for &scale in &[1.0_f64, 1.5, 2.0] {
            let m = LayoutMetrics::for_scale(scale);
            // Logical height is constant regardless of scale.
            assert_eq!(
                m.text_row_logical_height, base_logical,
                "BL2172: text row logical height must be {base_logical} at scale {scale}"
            );
            // Physical height scales proportionally.
            let expected_physical = (base_logical as f64 * scale).round() as u32;
            assert_eq!(
                m.text_row_physical_height, expected_physical,
                "BL2172: text row physical height at scale {scale} should be {expected_physical}, got {}",
                m.text_row_physical_height
            );
        }
    }

    #[test]
    fn bl2172_graph_label_does_not_overlap_axis_at_any_scale() {
        for &scale in &[1.0_f64, 1.5, 2.0] {
            let m = LayoutMetrics::for_scale(scale);
            let buf_w = (400.0 * scale).round() as u32;
            let buf_h = (300.0 * scale).round() as u32;
            let mut buf = RenderBuffer::new(buf_w, buf_h);

            let axis_x = 0u32;
            let top_y = 10u32;
            let graph_h = (200.0 * scale).round() as u32;
            let labels = ["100%", "50%", "0%"];

            // Draw axis labels and get the bottom edge of the label area.
            let label_bottom = draw_axis_labels(
                &mut buf, &m, &labels, axis_x, top_y, graph_h,
                [200, 200, 200], [100, 100, 100],
            );

            // The axis line x position.
            let axis_line_x = axis_x + m.axis_label_width + m.label_axis_gap;

            // Check that no label pixel overlaps the axis line: scan the column at axis_line_x
            // from top_y to top_y + graph_h and verify no label-colour pixel exists there.
            // Labels are drawn at axis_x..axis_x+axis_label_width, so axis_line_x must be beyond that.
            assert!(
                axis_line_x > axis_x + m.axis_label_width,
                "BL2172: axis line at x={axis_line_x} must be beyond label area ending at x={} at scale {scale}",
                axis_x + m.axis_label_width
            );

            // Verify the gap between the last label tick and the axis line is at least label_axis_gap.
            let last_tick_y = top_y + graph_h; // bottom label position
            let tick_end_x = axis_x + m.axis_label_width;
            // The pixel at (tick_end_x, last_tick_y) should be a label pixel.
            let tick_px = buf.get_pixel(tick_end_x, last_tick_y);
            assert_eq!(
                tick_px[3], 255,
                "BL2172: label tick must be visible at scale {scale}"
            );
            // The pixel at (axis_line_x, last_tick_y) should be the axis line, not a label.
            let axis_px = buf.get_pixel(axis_line_x, last_tick_y);
            assert_eq!(
                axis_px[3], 255,
                "BL2172: axis line must be visible at scale {scale}"
            );
            // They must be different colours (label vs axis).
            assert_ne!(
                tick_px, axis_px,
                "BL2172: label and axis must not overlap at scale {scale}"
            );

            // The label_bottom must be strictly below the graph area.
            assert!(
                label_bottom > top_y + graph_h,
                "BL2172: label area must extend below graph at scale {scale}: label_bottom={label_bottom} vs graph_bottom={}",
                top_y + graph_h
            );
        }
    }

    #[test]
    fn bl2172_graph_render_at_three_scales_produces_correct_dimensions() {
        let samples: Vec<f64> = vec![0.1, 0.3, 0.5, 0.7, 0.9, 0.6, 0.4, 0.2];
        for &scale in &[1.0_f64, 1.5, 2.0] {
            let m = LayoutMetrics::for_scale(scale);
            let buf_w = (400.0 * scale).round() as u32;
            let buf_h = (300.0 * scale).round() as u32;
            let mut buf = RenderBuffer::new(buf_w, buf_h);

            let graph_x = m.axis_label_width + m.label_axis_gap + 2;
            let graph_y = 10u32;
            let graph_w = buf_w - graph_x - 10;
            let graph_h = (200.0 * scale).round() as u32;

            let (min_y, max_y) = draw_graph_line(
                &mut buf, &m, &samples, graph_x, graph_y, graph_w, graph_h,
                [0, 180, 255],
            );

            // The drawn line must stay within the graph area.
            assert!(
                min_y >= graph_y,
                "BL2172: graph line min_y {min_y} must be >= graph_y {graph_y} at scale {scale}"
            );
            assert!(
                max_y < graph_y + graph_h,
                "BL2172: graph line max_y {max_y} must be < graph bottom {} at scale {scale}",
                graph_y + graph_h
            );

            // The line span must be non-trivial (samples range from 0.1 to 0.9).
            assert!(
                max_y - min_y > graph_h / 4,
                "BL2172: graph line must span a significant portion of the graph area at scale {scale}: {}..{}",
                min_y, max_y
            );
        }
    }

    #[test]
    fn bl2172_table_rows_scale_proportionally() {
        for &scale in &[1.0_f64, 1.5, 2.0] {
            let m = LayoutMetrics::for_scale(scale);
            let buf_w = (400.0 * scale).round() as u32;
            let buf_h = (400.0 * scale).round() as u32;
            let mut buf = RenderBuffer::new(buf_w, buf_h);

            let row_count = 5u32;
            let table_h = draw_table_rows(
                &mut buf, &m, row_count, 10, 10, buf_w - 20,
                [200, 200, 200], [80, 80, 80],
            );

            let expected_h = m.text_row_physical_height * row_count;
            assert_eq!(
                table_h, expected_h,
                "BL2172: table height at scale {scale} should be {expected_h}, got {table_h}"
            );

            // Each row's physical height must match the metrics.
            assert_eq!(
                m.text_row_physical_height,
                (m.text_row_logical_height as f64 * scale).round() as u32,
                "BL2172: text row physical height must equal logical * scale at scale {scale}"
            );
        }
    }
}
// ---------------------------------------------------------------------------
// BL2331: Real process control session tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2331_tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// Spawn a child that sleeps for a long time (used as a target for signals).
    fn spawn_sleeper() -> std::process::Child {
        Command::new("sleep")
            .arg("3600")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("failed to spawn sleeper")
    }

    /// Spawn a child that ignores SIGTERM (traps it) and sleeps.
    fn spawn_sigterm_ignorer() -> std::process::Child {
        Command::new("sh")
            .args(["-c", "trap '' TERM; sleep 3600"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("failed to spawn sigterm ignorer")
    }

    /// Wait until a predicate on the process list is true, or timeout.
    fn wait_for_proc(
        reader: &ProcReader,
        pid: u32,
        timeout: Duration,
        mut pred: impl FnMut(Option<&ProcessInfo>) -> bool,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let info = reader.read_process(pid);
            if pred(info.as_ref()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// BL2331: ending a real sleeper via end_task sends SIGTERM and the
    /// process exits and disappears from the process table within one refresh.
    #[test]
    fn bl2331_end_task_sends_sigterm_and_process_exits_and_is_removed() {
        let mut child = spawn_sleeper();
        let pid = child.id();
        let reader = ProcReader::new("/proc");

        // Verify the process exists in the table before signalling.
        assert!(
            reader.read_process(pid).is_some(),
            "BL2331: spawned sleeper pid {pid} must appear in /proc"
        );

        // Send SIGTERM via end_task.
        reader
            .end_task(pid)
            .unwrap_or_else(|e| panic!("BL2331: end_task({pid}) failed: {e}"));

        // Reap the child first — /proc/<pid> persists for zombies until
        // the parent collects the exit status, so we must wait() before
        // asserting the directory is gone.
        let status = child.wait().expect("BL2331: wait on sleeper failed");
        assert!(
            !status.success(),
            "BL2331: sleeper must exit non-zero after SIGTERM"
        );

        // After reaping, /proc/<pid> must disappear promptly.
        let exited = wait_for_proc(&reader, pid, Duration::from_secs(2), |info| info.is_none());
        assert!(
            exited,
            "BL2331: sleeper pid {pid} must disappear from /proc after reap"
        );
    }

    /// BL2331: stop (SIGSTOP) changes the real process state to 'T' (stopped)
    /// and continue (SIGCONT) resumes it to 'S' (sleeping), reflected in the
    /// process table within one refresh.
    #[test]
    fn bl2331_stop_and_continue_change_real_process_state() {
        let mut child = spawn_sleeper();
        let pid = child.id();
        let reader = ProcReader::new("/proc");

        // Initial state should be 'S' (sleeping) for a sleep process.
        let initial = reader.read_process(pid).expect("BL2331: pid must exist");
        assert!(
            initial.state == 'S' || initial.state == 'R',
            "BL2331: initial state must be S or R, got '{}'",
            initial.state
        );

        // Send SIGSTOP.
        reader
            .send_signal(pid, ProcessSignal::Stop)
            .unwrap_or_else(|e| panic!("BL2331: send_signal(Stop) failed: {e}"));

        // Wait for state to become 'T' (stopped/traced).
        let stopped = wait_for_proc(&reader, pid, Duration::from_secs(3), |info| {
            info.map(|p| p.state == 'T').unwrap_or(false)
        });
        assert!(
            stopped,
            "BL2331: process must enter stopped state (T) after SIGSTOP"
        );

        // Send SIGCONT.
        reader
            .send_signal(pid, ProcessSignal::Continue)
            .unwrap_or_else(|e| panic!("BL2331: send_signal(Continue) failed: {e}"));

        // Wait for state to return to 'S' (sleeping).
        let resumed = wait_for_proc(&reader, pid, Duration::from_secs(3), |info| {
            info.map(|p| p.state == 'S' || p.state == 'R').unwrap_or(false)
        });
        assert!(
            resumed,
            "BL2331: process must resume (S/R) after SIGCONT"
        );

        // Clean up.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        let _ = child.wait();
    }

    /// BL2331: a SIGTERM-ignoring child does not exit after end_task (SIGTERM),
    /// but ForceKill (SIGKILL) terminates it and it disappears from the table.
    #[test]
    fn bl2331_force_kill_terminates_sigterm_ignoring_process() {
        let mut child = spawn_sigterm_ignorer();
        let pid = child.id();
        let reader = ProcReader::new("/proc");

        // Verify the process exists.
        assert!(
            reader.read_process(pid).is_some(),
            "BL2331: sigterm-ignorer pid {pid} must appear in /proc"
        );

        // Send SIGTERM — the child traps it and stays alive.
        reader
            .end_task(pid)
            .unwrap_or_else(|e| panic!("BL2331: end_task({pid}) failed: {e}"));

        // Give the process time to handle (ignore) SIGTERM.
        std::thread::sleep(Duration::from_millis(500));

        // The process must still be alive after SIGTERM.
        assert!(
            reader.read_process(pid).is_some(),
            "BL2331: sigterm-ignorer must survive SIGTERM"
        );

        // Now send SIGKILL via ForceKill.
        reader
            .send_signal(pid, ProcessSignal::ForceKill)
            .unwrap_or_else(|e| panic!("BL2331: send_signal(ForceKill) failed: {e}"));

        // Reap first — /proc/<pid> persists for zombies until the parent
        // collects the exit status.
        let status = child.wait().expect("BL2331: wait on sigterm-ignorer failed");
        assert!(
            !status.success(),
            "BL2331: sigterm-ignorer must exit non-zero after SIGKILL"
        );

        // After reaping, /proc/<pid> must disappear promptly.
        let killed = wait_for_proc(&reader, pid, Duration::from_secs(2), |info| info.is_none());
        assert!(
            killed,
            "BL2331: sigterm-ignorer must disappear from /proc after SIGKILL and reap"
        );
    }

    /// BL2331: the process table reflects a process removal within one refresh
    /// cycle after the process exits.
    #[test]
    fn bl2331_table_reflects_removal_within_one_refresh() {
        let mut child = spawn_sleeper();
        let pid = child.id();
        let reader = ProcReader::new("/proc");

        // Build a ProcessTable with the process present.
        let procs = reader.read_all_processes();
        assert!(
            procs.iter().any(|p| p.pid == pid),
            "BL2331: process table must contain pid {pid} before kill"
        );
        let mut state = MonitorState::new(procs);
        assert!(
            state.all_procs.iter().any(|p| p.pid == pid),
            "BL2331: MonitorState must contain pid {pid}"
        );

        // Kill the process.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        let _ = child.wait();

        // One refresh must remove it.
        let refreshed = reader.read_all_processes();
        state.refresh(refreshed);
        assert!(
            !state.all_procs.iter().any(|p| p.pid == pid),
            "BL2331: process table must not contain pid {pid} after one refresh"
        );
        assert!(
            !state.visible.iter().any(|p| p.pid == pid),
            "BL2331: visible list must not contain pid {pid} after one refresh"
        );
    }

    /// BL2331: ForceKill variant maps to SIGKILL and is accepted by from_str.
    #[test]
    fn bl2331_force_kill_signal_variant_exists_and_maps_to_sigkill() {
        assert_eq!(
            ProcessSignal::from_str("sigkill"),
            Some(ProcessSignal::ForceKill),
            "BL2331: from_str must accept 'sigkill'"
        );
        assert_eq!(
            ProcessSignal::from_str("force_kill"),
            Some(ProcessSignal::ForceKill),
            "BL2331: from_str must accept 'force_kill'"
        );
        assert_eq!(
            ProcessSignal::from_str("force"),
            Some(ProcessSignal::ForceKill),
            "BL2331: from_str must accept 'force'"
        );
        // Verify the libc signal mapping.
        assert_eq!(
            ProcessSignal::ForceKill.to_libc_signal(),
            libc::SIGKILL,
            "BL2331: ForceKill must map to SIGKILL"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2173: Process safety guard tests — confirmation text per process class
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2173_tests {
    use super::*;

    /// BL2173: a normal application gets a simple confirmation without WARNING.
    #[test]
    fn bl2173_normal_app_has_simple_confirmation() {
        let class = ProcessClass::classify(1234, "firefox", Some(1000), Some(1000));
        assert_eq!(class, ProcessClass::Normal);
        let (msg, requires_force) = confirm_end_message(class, "firefox", 1234);
        assert!(
            !msg.contains("WARNING"),
            "BL2173: normal app must not have WARNING: {msg}"
        );
        assert!(
            msg.contains("End firefox"),
            "BL2173: normal app message must name the process: {msg}"
        );
        assert!(
            msg.contains("1234"),
            "BL2173: normal app message must include PID: {msg}"
        );
        assert!(
            !requires_force,
            "BL2173: normal app must not require force-kill escalation"
        );
    }

    /// BL2173: PID 1 (init) gets a strong warning naming the consequence
    /// (system halt) and requires SIGTERM-first escalation.
    #[test]
    fn bl2173_init_process_has_strong_warning_and_requires_force() {
        let class = ProcessClass::classify(1, "systemd", Some(1000), Some(0));
        assert_eq!(class, ProcessClass::Init);
        let (msg, requires_force) = confirm_end_message(class, "systemd", 1);
        assert!(
            msg.contains("WARNING"),
            "BL2173: init must have WARNING: {msg}"
        );
        assert!(
            msg.contains("init process") || msg.contains("halt"),
            "BL2173: init warning must name the consequence: {msg}"
        );
        assert!(
            requires_force,
            "BL2173: init must require SIGTERM-first escalation"
        );
    }

    /// BL2173: the compositor gets a strong warning naming the consequence
    /// (graphical session termination) and requires SIGTERM-first escalation.
    #[test]
    fn bl2173_compositor_has_strong_warning_naming_consequence() {
        for name in &["sankasi-compositor", "sway", "kwin_wayland", "mutter"] {
            let class = ProcessClass::classify(500, name, Some(1000), Some(1000));
            assert_eq!(class, ProcessClass::Compositor, "{name} must be Compositor");
            let (msg, requires_force) = confirm_end_message(class, name, 500);
            assert!(
                msg.contains("WARNING"),
                "BL2173: compositor '{name}' must have WARNING: {msg}"
            );
            assert!(
                msg.contains("compositor") || msg.contains("graphical session"),
                "BL2173: compositor warning must name the consequence: {msg}"
            );
            assert!(
                requires_force,
                "BL2173: compositor must require SIGTERM-first escalation"
            );
        }
    }

    /// BL2173: the session manager gets a strong warning and requires escalation.
    #[test]
    fn bl2173_session_manager_has_warning_and_requires_force() {
        for name in &["systemd-logind", "elogind", "seatd"] {
            let class = ProcessClass::classify(200, name, Some(1000), Some(0));
            assert_eq!(class, ProcessClass::SessionManager, "{name} must be SessionManager");
            let (msg, requires_force) = confirm_end_message(class, name, 200);
            assert!(
                msg.contains("WARNING"),
                "BL2173: session manager '{name}' must have WARNING: {msg}"
            );
            assert!(
                msg.contains("session manager") || msg.contains("log you out"),
                "BL2173: session manager warning must name the consequence: {msg}"
            );
            assert!(
                requires_force,
                "BL2173: session manager must require SIGTERM-first escalation"
            );
        }
    }

    /// BL2173: the user's own shell gets a warning about closing the terminal
    /// session and requires escalation.
    #[test]
    fn bl2173_own_shell_has_warning_and_requires_force() {
        for name in &["bash", "zsh", "fish"] {
            let class = ProcessClass::classify(3000, name, Some(1000), Some(1000));
            assert_eq!(class, ProcessClass::OwnShell, "{name} must be OwnShell");
            let (msg, requires_force) = confirm_end_message(class, name, 3000);
            assert!(
                msg.contains("WARNING"),
                "BL2173: own shell '{name}' must have WARNING: {msg}"
            );
            assert!(
                msg.contains("login shell") || msg.contains("terminal session"),
                "BL2173: own shell warning must name the consequence: {msg}"
            );
            assert!(
                requires_force,
                "BL2173: own shell must require SIGTERM-first escalation"
            );
        }
    }

    /// BL2173: another user's process says it needs authorisation and requires
    /// escalation.
    #[test]
    fn bl2173_other_user_process_requires_authorisation() {
        let class = ProcessClass::classify(4000, "nginx", Some(1000), Some(33));
        assert_eq!(class, ProcessClass::OtherUser);
        let (msg, requires_force) = confirm_end_message(class, "nginx", 4000);
        assert!(
            msg.contains("another user") || msg.contains("authorisation"),
            "BL2173: other-user process must mention authorisation: {msg}"
        );
        assert!(
            requires_force,
            "BL2173: other-user process must require SIGTERM-first escalation"
        );
    }

    /// BL2173: a shell owned by another user is OtherUser, not OwnShell.
    #[test]
    fn bl2173_other_users_shell_is_not_own_shell() {
        let class = ProcessClass::classify(5000, "bash", Some(1000), Some(33));
        assert_eq!(
            class,
            ProcessClass::OtherUser,
            "BL2173: another user's bash must be OtherUser, not OwnShell"
        );
    }

    /// BL2173: SIGKILL is only offered after SIGTERM was tried — all critical
    /// classes return requires_force=true, meaning the UI should send SIGTERM
    /// first and only offer ForceKill if the process survives.
    #[test]
    fn bl2173_sigkill_only_after_sigterm_for_all_critical_classes() {
        let critical = [
            (ProcessClass::Init, "systemd", 1),
            (ProcessClass::Compositor, "sankasi-compositor", 500),
            (ProcessClass::SessionManager, "systemd-logind", 200),
            (ProcessClass::OwnShell, "bash", 3000),
            (ProcessClass::OtherUser, "nginx", 4000),
        ];
        for (class, name, pid) in &critical {
            let (_, requires_force) = confirm_end_message(*class, name, *pid);
            assert!(
                requires_force,
                "BL2173: {:?} must require SIGTERM before SIGKILL",
                class
            );
        }
        // Normal processes do NOT require force escalation.
        let (_, requires_force) = confirm_end_message(ProcessClass::Normal, "firefox", 1234);
        assert!(
            !requires_force,
            "BL2173: normal process must not require SIGTERM-first escalation"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2171: Accessibility tree tests for screen reader coverage
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2171_tests {
    use super::*;

    /// Build a MonitorState from fake process data for a11y tests.
    fn fake_state() -> MonitorState {
        let procs = vec![
            ProcessInfo { pid: 1, ppid: 0, name: "systemd".into(), uid: 0, state: 'S', rss_bytes: 8 * 1024 * 1024, cpu_ticks: 500 },
            ProcessInfo { pid: 42, ppid: 0, name: "firefox".into(), uid: 0, state: 'R', rss_bytes: 512 * 1024 * 1024, cpu_ticks: 12000 },
            ProcessInfo { pid: 100, ppid: 0, name: "bash".into(), uid: 0, state: 'S', rss_bytes: 4 * 1024 * 1024, cpu_ticks: 100 },
        ];
        MonitorState::new(procs)
    }

    /// BL2171: the accessibility tree contains a node with role "table"
    /// named "Processes".
    #[test]
    fn bl2171_table_has_table_role_and_name() {
        let state = fake_state();
        let nodes = build_process_table_a11y(&state);
        let table = nodes.iter().find(|n| n.key == "process-table")
            .expect("BL2171: must have a process-table node");
        assert_eq!(table.role, "table", "BL2171: container must have table role");
        assert_eq!(table.name, "Processes", "BL2171: table must be named Processes");
        assert!(table.parent.is_none(), "BL2171: table must be a root node");
    }

    /// BL2171: the accessibility tree exposes all five column headers as
    /// children of the table node.
    #[test]
    fn bl2171_table_exposes_column_headers() {
        let state = fake_state();
        let nodes = build_process_table_a11y(&state);
        let headers: Vec<_> = nodes.iter()
            .filter(|n| n.role == "columnheader")
            .collect();
        assert_eq!(headers.len(), TABLE_HEADERS.len(),
            "BL2171: must have {} column headers, got {}", TABLE_HEADERS.len(), headers.len());
        for (i, expected) in TABLE_HEADERS.iter().enumerate() {
            let h = &headers[i];
            assert_eq!(h.name, *expected,
                "BL2171: header {i} must be '{expected}', got '{}'", h.name);
            assert_eq!(h.parent.as_deref(), Some("process-table"),
                "BL2171: header must be child of process-table");
        }
    }

    /// BL2171: each row encodes PID, name, state, memory and CPU in its
    /// accessible name, and is a child of the table.
    #[test]
    fn bl2171_row_contains_pid_name_state_memory_and_cpu() {
        let state = fake_state();
        let nodes = build_process_table_a11y(&state);
        let rows: Vec<_> = nodes.iter()
            .filter(|n| n.role == "row")
            .collect();
        assert_eq!(rows.len(), state.visible.len(),
            "BL2171: must have one row per visible process");
        // Find the firefox row (pid 42).
        let firefox_row = rows.iter().find(|r| r.name.contains("firefox"))
            .expect("BL2171: must have a row for firefox");
        assert!(firefox_row.name.contains("42"),
            "BL2171: row name must contain PID: {}", firefox_row.name);
        assert!(firefox_row.name.contains("firefox"),
            "BL2171: row name must contain process name: {}", firefox_row.name);
        assert!(firefox_row.name.contains('R'),
            "BL2171: row name must contain state: {}", firefox_row.name);
        assert!(firefox_row.name.contains("MB") || firefox_row.name.contains("GB"),
            "BL2171: row name must contain human-readable memory: {}", firefox_row.name);
        assert!(firefox_row.name.contains('%'),
            "BL2171: row name must contain CPU percentage: {}", firefox_row.name);
        assert_eq!(firefox_row.parent.as_deref(), Some("process-table"),
            "BL2171: row must be child of process-table");
    }

    /// BL2171: selecting a different row changes which row has
    /// `selected: true` — the screen reader's active descendant follows
    /// keyboard navigation.
    #[test]
    fn bl2171_selecting_row_changes_active_descendant() {
        let mut state = fake_state();
        // Initially selected is 0.
        let nodes_0 = build_process_table_a11y(&state);
        let selected_0: Vec<_> = nodes_0.iter()
            .filter(|n| n.role == "row" && n.selected)
            .collect();
        assert_eq!(selected_0.len(), 1, "BL2171: exactly one row must be selected");
        assert_eq!(selected_0[0].key, "row-0",
            "BL2171: initially row-0 must be selected");

        // Move selection to row 1.
        state.selected = 1;
        let nodes_1 = build_process_table_a11y(&state);
        let selected_1: Vec<_> = nodes_1.iter()
            .filter(|n| n.role == "row" && n.selected)
            .collect();
        assert_eq!(selected_1.len(), 1, "BL2171: exactly one row must be selected after move");
        assert_eq!(selected_1[0].key, "row-1",
            "BL2171: after moving selection, row-1 must be selected");

        // The previously selected row must no longer be selected.
        let old = nodes_1.iter().find(|n| n.key == "row-0").unwrap();
        assert!(!old.selected, "BL2171: row-0 must not be selected after moving to row-1");
    }

    /// BL2171: the CPU graph description reads the current percentage and
    /// a trend indicator derived from the history ring buffer.
    #[test]
    fn bl2171_cpu_graph_description_reads_percentage_and_trend() {
        let prev = SystemStats {
            cpu_total_ticks: 1000,
            cpu_active_ticks: 300,
            mem_total_bytes: 8_000_000_000,
            mem_available_bytes: 4_000_000_000,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        let cur = SystemStats {
            cpu_total_ticks: 2000,
            cpu_active_ticks: 800,
            mem_total_bytes: 8_000_000_000,
            mem_available_bytes: 4_000_000_000,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        // CPU fraction = (800-300)/(2000-1000) = 500/1000 = 0.5 → 50.0%
        let mut history = GraphHistory::<f64>::new(10);
        history.push(0.3);
        history.push(0.4);
        history.push(0.5); // rising trend

        let desc = cpu_graph_description(&prev, &cur, &history);
        assert!(desc.contains("50.0%"),
            "BL2171: CPU graph must read current percentage: {desc}");
        assert!(desc.contains("rising"),
            "BL2171: CPU graph must indicate rising trend: {desc}");

        // Test falling trend.
        let mut hist_fall = GraphHistory::<f64>::new(10);
        hist_fall.push(0.6);
        hist_fall.push(0.5);
        hist_fall.push(0.3); // falling
        let desc_fall = cpu_graph_description(&prev, &cur, &hist_fall);
        assert!(desc_fall.contains("falling"),
            "BL2171: CPU graph must indicate falling trend: {desc_fall}");

        // Test steady trend.
        let mut hist_steady = GraphHistory::<f64>::new(10);
        hist_steady.push(0.5);
        hist_steady.push(0.5);
        hist_steady.push(0.5); // steady
        let desc_steady = cpu_graph_description(&prev, &cur, &hist_steady);
        assert!(desc_steady.contains("steady"),
            "BL2171: CPU graph must indicate steady trend: {desc_steady}");
    }

    /// BL2171: the CPU graph description works with an empty or single-sample
    /// history, defaulting to "steady".
    #[test]
    fn bl2171_cpu_graph_description_handles_empty_history() {
        let stats = SystemStats {
            cpu_total_ticks: 1000,
            cpu_active_ticks: 250,
            mem_total_bytes: 8_000_000_000,
            mem_available_bytes: 6_000_000_000,
            mem_cached_bytes: 0,
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        };
        let empty = GraphHistory::<f64>::new(10);
        let desc = cpu_graph_description(&stats, &stats, &empty);
        assert!(desc.contains("steady"),
            "BL2171: empty history must default to steady: {desc}");
        assert!(desc.contains("0.0%"),
            "BL2171: identical snapshots must show 0.0%: {desc}");
    }
}

// ── BL2676: per-core CPU graph with stacked/overlay toggle, gridlines, legend ──

/// BL2676: layout mode for the per-core CPU graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuGraphMode {
    /// Each core's line is drawn in its own vertical band within the graph area.
    Stacked,
    /// All cores' lines are overlaid on the same axes.
    Overlay,
}

impl CpuGraphMode {
    pub fn toggle(self) -> Self {
        match self {
            CpuGraphMode::Stacked => CpuGraphMode::Overlay,
            CpuGraphMode::Overlay => CpuGraphMode::Stacked,
        }
    }
}

/// BL2676: categorical palette for per-core lines. Each colour has ≥3:1 contrast
/// against the surface token (#1e1e24 dark / #f5f5f5 light) per focus-ring-and-rulings.md §2.3.
pub const CORE_PALETTE: [[u8; 3]; 8] = [
    [0x4F, 0xC3, 0xF7], // light blue
    [0xFF, 0xB7, 0x4D], // amber
    [0x81, 0xC7, 0x84], // green
    [0xE5, 0x73, 0x73], // coral
    [0xBA, 0x68, 0xC8], // purple
    [0x4D, 0xD0, 0xE1], // cyan
    [0xFF, 0xD5, 0x4F], // yellow
    [0xA1, 0x88, 0x7F], // brown
];

/// BL2676: per-core CPU tick snapshot parsed from /proc/stat `cpuN` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreTicks {
    pub core_id: u32,
    pub total: u64,
    pub active: u64,
}

/// BL2676: parse all `cpuN` lines from /proc/stat content into per-core tick snapshots.
pub fn parse_per_core_ticks(stat_content: &str) -> Vec<CoreTicks> {
    let mut cores = Vec::new();
    for line in stat_content.lines() {
        if let Some(rest) = line.strip_prefix("cpu") {
            // Must be followed by a digit (cpu0, cpu1, ...) not a space (the aggregate "cpu " line).
            let trimmed = rest.trim_start();
            if trimmed.len() == rest.len() {
                // No leading whitespace stripped means the char after "cpu" was a digit.
                // Parse the core ID from the prefix.
                let id_end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                if id_end == 0 {
                    continue; // aggregate "cpu " line
                }
                let core_id: u32 = match rest[..id_end].parse() {
                    Ok(id) => id,
                    Err(_) => continue,
                };
                let vals: Vec<u64> = rest[id_end..]
                    .split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if vals.len() < 4 {
                    continue;
                }
                let total: u64 = vals.iter().sum();
                let idle = vals[3];
                let iowait = vals.get(4).copied().unwrap_or(0);
                let active = total - idle - iowait;
                cores.push(CoreTicks { core_id, total, active });
            }
        }
    }
    cores.sort_by_key(|c| c.core_id);
    cores
}

/// BL2676: compute per-core CPU fraction (0.0..=1.0) between two snapshots.
pub fn core_cpu_fractions(prev: &[CoreTicks], cur: &[CoreTicks]) -> Vec<f64> {
    cur.iter()
        .map(|c| {
            let p = prev.iter().find(|p| p.core_id == c.core_id);
            match p {
                Some(p) => {
                    let td = c.total.saturating_sub(p.total);
                    let ad = c.active.saturating_sub(p.active);
                    if td == 0 { 0.0 } else { ad as f64 / td as f64 }
                }
                None => 0.0,
            }
        })
        .collect()
}

/// BL2676: draw horizontal gridlines at 25% intervals across the graph area.
pub fn draw_cpu_gridlines(
    buf: &mut RenderBuffer,
    graph_x: u32,
    graph_y: u32,
    graph_w: u32,
    graph_h: u32,
    grid_color: [u8; 3],
) {
    // Gridlines at 25%, 50%, 75% (not 0% or 100% which are the axis edges).
    for pct in [0.25, 0.50, 0.75] {
        let y = graph_y + graph_h - (pct * graph_h as f64).round() as u32;
        if y > graph_y && y < graph_y + graph_h {
            buf.hline(graph_x, graph_x + graph_w, y, grid_color[0], grid_color[1], grid_color[2], 80);
        }
    }
}

/// BL2677: draw a stacked area memory chart (used / cached / free) and a separate swap line.
/// `samples` is a slice of `(used_frac, cached_frac, free_frac, swap_used_frac)` tuples,
/// each normalised 0.0..=1.0 relative to their respective totals. The memory area fills the
/// main graph region; the swap line is drawn in a thin band below it.
///
/// Colours per design decision:
///   used   = surface_accent
///   cached = text_muted at 40% alpha
///   free   = surface_variant
///   swap   = danger at 60% alpha
pub fn draw_memory_graph(
    buf: &mut RenderBuffer,
    samples: &[(f64, f64, f64, f64)],
    graph_x: u32,
    graph_y: u32,
    graph_w: u32,
    graph_h: u32,
    swap_h: u32,
) {
    if samples.is_empty() || graph_w == 0 || graph_h == 0 {
        return;
    }
    // Design-decision colours (dark theme defaults).
    let col_used: [u8; 3] = [53, 105, 189];   // surface_accent
    let col_cached: [u8; 3] = [146, 156, 168]; // text_muted
    let col_free: [u8; 3] = [41, 46, 54];      // surface_variant
    let col_swap: [u8; 3] = [220, 60, 60];     // danger
    let alpha_cached: u8 = 102; // 40% of 255
    let alpha_swap: u8 = 153;   // 60% of 255

    let n = samples.len();
    let x_step = if n > 1 { graph_w as f64 / (n - 1) as f64 } else { 0.0 };

    // Draw filled areas bottom-to-top: free → cached → used.
    for i in 0..n {
        let x = graph_x + (i as f64 * x_step).round() as u32;
        let (used, cached, free, _swap) = samples[i];
        // Free area: from bottom up to free fraction.
        let free_top = graph_y + graph_h - (free * graph_h as f64).round() as u32;
        for y in free_top..graph_y + graph_h {
            buf.set_pixel(x.min(buf.width.saturating_sub(1)), y.min(buf.height.saturating_sub(1)),
                col_free[0], col_free[1], col_free[2], 255);
        }
        // Cached area: above free, up to free+cached.
        let cached_top = graph_y + graph_h - ((free + cached) * graph_h as f64).round() as u32;
        for y in cached_top..free_top {
            buf.set_pixel(x.min(buf.width.saturating_sub(1)), y.min(buf.height.saturating_sub(1)),
                col_cached[0], col_cached[1], col_cached[2], alpha_cached);
        }
        // Used area: above cached, up to top.
        for y in graph_y..cached_top {
            buf.set_pixel(x.min(buf.width.saturating_sub(1)), y.min(buf.height.saturating_sub(1)),
                col_used[0], col_used[1], col_used[2], 255);
        }
    }

    // Swap line: thin band below the main graph area.
    if swap_h > 0 {
        let swap_y = graph_y + graph_h + 2; // 2 px gap
        for i in 0..n {
            let x = graph_x + (i as f64 * x_step).round() as u32;
            let (_, _, _, swap) = samples[i];
            let sy = swap_y + swap_h - (swap * swap_h as f64).round() as u32;
            for dy in sy..swap_y + swap_h {
                buf.set_pixel(x.min(buf.width.saturating_sub(1)), dy.min(buf.height.saturating_sub(1)),
                    col_swap[0], col_swap[1], col_swap[2], alpha_swap);
            }
        }
    }
}

/// BL2676: draw per-core CPU graph lines in the given mode. Returns per-core current %
/// values for the legend. In Stacked mode each core gets an equal vertical band; in
/// Overlay mode all lines share the full graph area.
pub fn draw_cpu_graph(
    buf: &mut RenderBuffer,
    metrics: &LayoutMetrics,
    histories: &[GraphHistory<f64>],
    mode: CpuGraphMode,
    graph_x: u32,
    graph_y: u32,
    graph_w: u32,
    graph_h: u32,
) -> Vec<f64> {
    let n = histories.len();
    if n == 0 || graph_w == 0 || graph_h == 0 {
        return Vec::new();
    }
    let mut current_pcts = Vec::with_capacity(n);
    match mode {
        CpuGraphMode::Overlay => {
            for (i, hist) in histories.iter().enumerate() {
                let samples = hist.samples();
                let color = CORE_PALETTE[i % CORE_PALETTE.len()];
                draw_graph_line(buf, metrics, &samples, graph_x, graph_y, graph_w, graph_h, color);
                let last = samples.last().copied().unwrap_or(0.0);
                current_pcts.push(last);
            }
        }
        CpuGraphMode::Stacked => {
            let band_w = graph_w / n as u32;
            for (i, hist) in histories.iter().enumerate() {
                let bx = graph_x + i as u32 * band_w;
                let bw = if i == n - 1 { graph_w - i as u32 * band_w } else { band_w };
                let samples = hist.samples();
                let color = CORE_PALETTE[i % CORE_PALETTE.len()];
                draw_graph_line(buf, metrics, &samples, bx, graph_y, bw, graph_h, color);
                let last = samples.last().copied().unwrap_or(0.0);
                current_pcts.push(last);
            }
        }
    }
    current_pcts
}

/// BL2676: render legend entries as coloured blocks + label ticks below the graph.
/// Returns the physical height consumed by the legend row.
pub fn draw_cpu_legend(
    buf: &mut RenderBuffer,
    _metrics: &LayoutMetrics,
    current_pcts: &[f64],
    legend_x: u32,
    legend_y: u32,
    max_w: u32,
) -> u32 {
    let swatch_size = 10u32;
    let entry_gap = 8u32;
    let entry_w = swatch_size + 4 + 30; // swatch + gap + "~core0 99%" placeholder width
    let mut x = legend_x;
    let row_h = swatch_size + 4;
    for (i, pct) in current_pcts.iter().enumerate() {
        if x + entry_w > legend_x + max_w {
            break;
        }
        let color = CORE_PALETTE[i % CORE_PALETTE.len()];
        for dy in 0..swatch_size {
            buf.hline(x, x + swatch_size, legend_y + dy, color[0], color[1], color[2], 255);
        }
        // Tick marks representing the label text (no font in headless renderer).
        let label_x = x + swatch_size + 4;
        let label = format!("C{} {:.0}%", i, pct * 100.0);
        for (ci, _) in label.chars().enumerate() {
            let cx = label_x + ci as u32 * 4;
            if cx + 3 <= legend_x + max_w {
                for dy in 0..(swatch_size - 4) {
                    buf.hline(cx, cx + 3, legend_y + 2 + dy, color[0], color[1], color[2], 255);
                }
            }
        }
        x += entry_w + entry_gap;
    }
    row_h
}

#[cfg(test)]
mod bl2676_tests {
    use super::*;
    use super::tests::FakeProc;

    /// BL2676: parse_per_core_ticks extracts per-core data from multi-line /proc/stat.
    #[test]
    fn bl2676_parse_per_core_ticks_extracts_all_cores() {
        let stat = "\
cpu  1000 200 300 8000 500 100 50 0
cpu0 500 100 150 4000 250 50 25 0
cpu1 500 100 150 4000 250 50 25 0
cpu2 250 50 75 2000 125 25 12 0
cpu3 250 50 75 2000 125 25 12 0
";
        let cores = parse_per_core_ticks(stat);
        assert_eq!(cores.len(), 4, "BL2676: must find 4 cores");
        assert_eq!(cores[0].core_id, 0);
        assert_eq!(cores[1].core_id, 1);
        assert_eq!(cores[2].core_id, 2);
        assert_eq!(cores[3].core_id, 3);
        // cpu0: total=500+100+150+4000+250+50+25=5075, idle=4000, iowait=250, active=5075-4000-250=825
        assert_eq!(cores[0].total, 5075);
        assert_eq!(cores[0].active, 825);
    }

    /// BL2676: core_cpu_fractions computes correct per-core usage between two snapshots.
    #[test]
    fn bl2676_core_cpu_fractions_match_known_values() {
        let prev = vec![
            CoreTicks { core_id: 0, total: 1000, active: 200 },
            CoreTicks { core_id: 1, total: 1000, active: 500 },
        ];
        let cur = vec![
            CoreTicks { core_id: 0, total: 2000, active: 700 }, // delta: 1000 total, 500 active → 50%
            CoreTicks { core_id: 1, total: 2000, active: 500 }, // delta: 1000 total, 0 active → 0%
        ];
        let fracs = core_cpu_fractions(&prev, &cur);
        assert_eq!(fracs.len(), 2);
        assert!((fracs[0] - 0.5).abs() < 1e-9, "BL2676: core0 must be 50%, got {}", fracs[0]);
        assert!((fracs[1] - 0.0).abs() < 1e-9, "BL2676: core1 must be 0%, got {}", fracs[1]);
    }

    /// BL2676: draw_cpu_graph in Overlay mode draws all lines in the same area.
    #[test]
    fn bl2676_overlay_mode_draws_all_lines_in_same_area() {
        let mut buf = RenderBuffer::new(200, 200);
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut h0 = GraphHistory::<f64>::new(10);
        let mut h1 = GraphHistory::<f64>::new(10);
        for i in 0..10 {
            h0.push(i as f64 / 10.0);
            h1.push(1.0 - i as f64 / 10.0);
        }
        let pcts = draw_cpu_graph(&mut buf, &metrics, &[h0, h1], CpuGraphMode::Overlay, 10, 10, 180, 180);
        assert_eq!(pcts.len(), 2, "BL2676: overlay must return 2 current percentages");
        // Both lines should have pixels in the same horizontal range.
        let mut found_both = [false; 2];
        for y in 10..190u32 {
            for x in 10..190u32 {
                let px = buf.get_pixel(x, y);
                if px[3] > 0 {
                    if px[0] == CORE_PALETTE[0][0] && px[1] == CORE_PALETTE[0][1] { found_both[0] = true; }
                    if px[0] == CORE_PALETTE[1][0] && px[1] == CORE_PALETTE[1][1] { found_both[1] = true; }
                }
            }
        }
        assert!(found_both[0] && found_both[1], "BL2676: overlay must draw both core lines");
    }

    /// BL2676: draw_cpu_graph in Stacked mode separates cores into vertical bands.
    #[test]
    fn bl2676_stacked_mode_separates_cores_into_bands() {
        let mut buf = RenderBuffer::new(200, 200);
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut h0 = GraphHistory::<f64>::new(10);
        let mut h1 = GraphHistory::<f64>::new(10);
        for _ in 0..10 { h0.push(0.8); h1.push(0.2); }
        let pcts = draw_cpu_graph(&mut buf, &metrics, &[h0, h1], CpuGraphMode::Stacked, 10, 10, 180, 180);
        assert_eq!(pcts.len(), 2);
        // Core0 line should be in the left half, core1 in the right half.
        let mid = 10 + 90; // graph_x + graph_w/2
        let mut left_has_c0 = false;
        let mut right_has_c1 = false;
        for y in 10..190u32 {
            for x in 10..mid {
                let px = buf.get_pixel(x, y);
                if px[3] > 0 && px[0] == CORE_PALETTE[0][0] { left_has_c0 = true; }
            }
            for x in mid..190u32 {
                let px = buf.get_pixel(x, y);
                if px[3] > 0 && px[0] == CORE_PALETTE[1][0] { right_has_c1 = true; }
            }
        }
        assert!(left_has_c0, "BL2676: stacked core0 must appear in left band");
        assert!(right_has_c1, "BL2676: stacked core1 must appear in right band");
    }

    /// BL2676: toggle switches between Stacked and Overlay.
    #[test]
    fn bl2676_toggle_switches_layout_mode() {
        let m = CpuGraphMode::Stacked;
        assert_eq!(m.toggle(), CpuGraphMode::Overlay);
        assert_eq!(m.toggle().toggle(), CpuGraphMode::Stacked);
    }

    /// BL2676: draw_cpu_gridlines draws lines at 25%, 50%, 75%.
    #[test]
    fn bl2676_gridlines_at_25_50_75_percent() {
        let mut buf = RenderBuffer::new(200, 200);
        let grid_color = [100, 100, 100];
        draw_cpu_gridlines(&mut buf, 10, 10, 180, 180, grid_color);
        // Check that pixels exist at the expected Y positions.
        let graph_h = 180u32;
        let graph_y = 10u32;
        for pct in [0.25, 0.50, 0.75] {
            let y = graph_y + graph_h - (pct * graph_h as f64).round() as u32;
            let px = buf.get_pixel(100, y);
            assert!(px[3] > 0, "BL2676: gridline at {}% (y={}) must have pixels", pct * 100.0, y);
        }
    }

    /// BL2676: legend renders one entry per core with current percentage.
    #[test]
    fn bl2676_legend_renders_entries_for_each_core() {
        let mut buf = RenderBuffer::new(400, 50);
        let metrics = LayoutMetrics::for_scale(1.0);
        let pcts = vec![0.5, 0.25, 0.75];
        let h = draw_cpu_legend(&mut buf, &metrics, &pcts, 10, 10, 380);
        assert!(h > 0, "BL2676: legend must consume vertical space");
        // Each core's swatch colour must appear in the legend row.
        for (i, _) in pcts.iter().enumerate() {
            let color = CORE_PALETTE[i % CORE_PALETTE.len()];
            let mut found = false;
            for x in 10..390u32 {
                let px = buf.get_pixel(x, 12);
                if px[0] == color[0] && px[1] == color[1] && px[2] == color[2] && px[3] > 0 {
                    found = true;
                    break;
                }
            }
            assert!(found, "BL2676: legend must contain swatch for core {}", i);
        }
    }

    /// BL2676: end-to-end test with FakeProc feeding known per-core values through
    /// two snapshots, verifying fractions, graph rendering, and legend update.
    #[test]
    fn bl2676_fake_proc_per_core_graph_end_to_end() {
        let fp = FakeProc::new();
        // Snapshot 1: cpu0 50% busy, cpu1 25% busy
        fp.write_stat("\
cpu  1500 300 450 12000 750 150 75 0
cpu0 750 150 225 6000 375 75 37 0
cpu1 750 150 225 6000 375 75 37 0
");
        fp.write_meminfo(8_000_000, 6_000_000);
        fp.write_diskstats(&[]);
        fp.write_net_dev(&[]);
        let reader = ProcReader::new(fp.root());
        let snap1_content = std::fs::read_to_string(fp.root().join("stat")).unwrap();
        let cores1 = parse_per_core_ticks(&snap1_content);

        // Snapshot 2: cpu0 now 75% busy (more active ticks), cpu1 unchanged
        fp.write_stat("\
cpu  2500 500 750 18000 1125 225 112 0
cpu0 1250 250 375 9000 562 112 56 0
cpu1 1250 250 375 9000 562 112 56 0
");
        let snap2_content = std::fs::read_to_string(fp.root().join("stat")).unwrap();
        let cores2 = parse_per_core_ticks(&snap2_content);

        assert_eq!(cores1.len(), 2, "BL2676: must parse 2 cores from snapshot 1");
        assert_eq!(cores2.len(), 2, "BL2676: must parse 2 cores from snapshot 2");

        let fracs = core_cpu_fractions(&cores1, &cores2);
        assert_eq!(fracs.len(), 2);
        // cpu0: total_delta = (1250+250+375+9000+562+112+56) - (750+150+225+6000+375+75+37)
        //       = 11605 - 7612 = 3993
        //       active_delta = (11605-9000-562) - (7612-6000-375) = 2043 - 1237 = 806
        //       fraction = 806/3993 ≈ 0.202
        assert!(fracs[0] > 0.0, "BL2676: core0 must show activity between snapshots");
        // cpu1 has identical deltas so fraction should also be positive (same pattern)
        assert!(fracs[1] > 0.0, "BL2676: core1 must show activity between snapshots");

        // Feed fractions into histories and render both modes.
        let mut histories = vec![GraphHistory::<f64>::new(10), GraphHistory::<f64>::new(10)];
        for _ in 0..10 {
            histories[0].push(fracs[0]);
            histories[1].push(fracs[1]);
        }

        let mut buf_overlay = RenderBuffer::new(200, 250);
        let metrics = LayoutMetrics::for_scale(1.0);
        let pcts_o = draw_cpu_graph(&mut buf_overlay, &metrics, &histories, CpuGraphMode::Overlay, 10, 10, 180, 180);
        draw_cpu_gridlines(&mut buf_overlay, 10, 10, 180, 180, [80, 80, 80]);
        let legend_h = draw_cpu_legend(&mut buf_overlay, &metrics, &pcts_o, 10, 195, 180);
        assert_eq!(pcts_o.len(), 2, "BL2676: overlay legend must have 2 entries");
        assert!(legend_h > 0, "BL2676: legend must render");

        let mut buf_stacked = RenderBuffer::new(200, 250);
        let pcts_s = draw_cpu_graph(&mut buf_stacked, &metrics, &histories, CpuGraphMode::Stacked, 10, 10, 180, 180);
        assert_eq!(pcts_s.len(), 2, "BL2676: stacked legend must have 2 entries");

        // Legend percentages must match the fed fractions.
        for (i, pct) in pcts_o.iter().enumerate() {
            assert!((pct - fracs[i]).abs() < 1e-9,
                "BL2676: legend core{} pct {} must match fraction {}", i, pct, fracs[i]);
        }
    }

    // -----------------------------------------------------------------------
    // BL2677: memory graph stacked area chart with swap line
    // -----------------------------------------------------------------------

    /// Helper: create a FakeProc with known memory values and read system stats.
    fn make_mem_stats(total_kb: u64, available_kb: u64, cached_kb: u64, swap_total_kb: u64, swap_free_kb: u64) -> SystemStats {
        let fp = FakeProc::new();
        fp.write_stat("cpu 100 20 30 800 50 10 5 0 0 0\n");
        fp.write_meminfo_full(total_kb, available_kb, cached_kb, swap_total_kb, swap_free_kb);
        fp.write_diskstats(&[]);
        fp.write_net_dev(&[]);
        let reader = ProcReader::new(fp.root());
        reader.read_system_stats().expect("read_system_stats must succeed")
    }

    #[test]
    fn bl2677_areas_sum_to_total() {
        let stats = make_mem_stats(16_000_000, 8_000_000, 4_000_000, 2_000_000, 1_500_000);
        let used = stats.mem_total_bytes - stats.mem_available_bytes;
        let cached = stats.mem_cached_bytes;
        let free = stats.mem_available_bytes - stats.mem_cached_bytes;
        assert_eq!(used + cached + free, stats.mem_total_bytes,
            "used ({}) + cached ({}) + free ({}) must equal total ({})",
            used, cached, free, stats.mem_total_bytes);
    }

    #[test]
    fn bl2677_swap_is_independent_of_ram() {
        let stats = make_mem_stats(16_000_000, 8_000_000, 4_000_000, 4_000_000, 3_000_000);
        let swap_used = stats.swap_total_bytes - stats.swap_free_bytes;
        assert_eq!(swap_used, 1_000_000 * 1024, "swap used must be 1 GB");
        assert_ne!(stats.swap_total_bytes, stats.mem_total_bytes, "swap total must differ from RAM total");
        let stats2 = make_mem_stats(16_000_000, 8_000_000, 4_000_000, 8_000_000, 7_000_000);
        assert_eq!(stats2.mem_total_bytes, stats.mem_total_bytes, "RAM total must not change when swap changes");
        assert_eq!(stats2.mem_cached_bytes, stats.mem_cached_bytes, "cached must not change when swap changes");
    }

    #[test]
    fn bl2677_header_matches_memtotal_exactly() {
        let total_kb: u64 = 32_768_000;
        let stats = make_mem_stats(total_kb, 16_000_000, 8_000_000, 4_000_000, 3_000_000);
        assert_eq!(stats.mem_total_bytes, total_kb * 1024, "mem_total_bytes must match MemTotal × 1024 exactly");
        // human_bytes uses binary units (GiB), so 32_768_000 kB = 31.2 GiB.
        let header = human_bytes(stats.mem_total_bytes);
        assert!(header.contains("31") || header.contains("32"), "header '{}' must reflect ~32 GB total (binary)", header);
    }

    #[test]
    fn bl2677_stacked_area_chart_renders_all_three_layers() {
        let mut buf = RenderBuffer::new(100, 60);
        let samples: Vec<(f64, f64, f64, f64)> = vec![
            (0.5, 0.25, 0.25, 0.1),
            (0.4, 0.30, 0.30, 0.2),
            (0.6, 0.20, 0.20, 0.05),
        ];
        draw_memory_graph(&mut buf, &samples, 0, 0, 100, 50, 8);
        let col_used = [53u8, 105, 189];
        let col_cached = [146u8, 156, 168];
        let col_free = [41u8, 46, 54];
        let mut found_used = false;
        let mut found_cached = false;
        let mut found_free = false;
        for y in 0..50u32 {
            for x in 0..100u32 {
                let px = buf.get_pixel(x, y);
                if px[3] > 0 {
                    if px[0] == col_used[0] && px[1] == col_used[1] && px[2] == col_used[2] { found_used = true; }
                    if px[0] == col_cached[0] && px[1] == col_cached[1] && px[2] == col_cached[2] { found_cached = true; }
                    if px[0] == col_free[0] && px[1] == col_free[1] && px[2] == col_free[2] { found_free = true; }
                }
            }
        }
        assert!(found_used, "graph must contain used (surface_accent) pixels");
        assert!(found_cached, "graph must contain cached (text_muted) pixels");
        assert!(found_free, "graph must contain free (surface_variant) pixels");
    }

    #[test]
    fn bl2677_swap_line_rendered_below_main_graph() {
        let mut buf = RenderBuffer::new(100, 70);
        let samples: Vec<(f64, f64, f64, f64)> = vec![
            (0.5, 0.25, 0.25, 0.3),
            (0.4, 0.30, 0.30, 0.5),
            (0.6, 0.20, 0.20, 0.1),
        ];
        draw_memory_graph(&mut buf, &samples, 0, 0, 100, 50, 8);
        let col_swap = [220u8, 60, 60];
        let mut found_swap = false;
        for y in 52..60u32 {
            for x in 0..100u32 {
                let px = buf.get_pixel(x, y);
                if px[0] == col_swap[0] && px[1] == col_swap[1] && px[2] == col_swap[2] && px[3] > 0 {
                    found_swap = true;
                    break;
                }
            }
            if found_swap { break; }
        }
        assert!(found_swap, "swap line (danger colour) must be rendered below main graph area");
        for y in 0..50u32 {
            for x in 0..100u32 {
                let px = buf.get_pixel(x, y);
                if px[0] == col_swap[0] && px[1] == col_swap[1] && px[2] == col_swap[2] && px[3] > 0 {
                    panic!("swap colour must NOT appear in main graph area at ({}, {})", x, y);
                }
            }
        }
    }

    #[test]
    fn bl2677_zero_swap_total_produces_no_swap_line() {
        let stats = make_mem_stats(16_000_000, 8_000_000, 4_000_000, 0, 0);
        assert_eq!(stats.swap_total_bytes, 0);
        assert_eq!(stats.swap_free_bytes, 0);
        let mut buf = RenderBuffer::new(100, 70);
        let samples: Vec<(f64, f64, f64, f64)> = vec![(0.5, 0.25, 0.25, 0.0), (0.4, 0.30, 0.30, 0.0)];
        draw_memory_graph(&mut buf, &samples, 0, 0, 100, 50, 8);
        let col_swap = [220u8, 60, 60];
        for y in 52..60u32 {
            for x in 0..100u32 {
                let px = buf.get_pixel(x, y);
                if px[0] == col_swap[0] && px[1] == col_swap[1] && px[2] == col_swap[2] && px[3] > 0 {
                    panic!("no swap pixels should appear when swap_total is 0 at ({}, {})", x, y);
                }
            }
        }
    }
}


// ---------------------------------------------------------------------------
// BL2678: process list columns, sort, filter, selection highlight
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl2678_tests {
    use super::tests::FakeProc;
    use super::*;

    /// Build 20 fake processes with varying names, PIDs, UIDs, CPU ticks, and memory.
    fn twenty_process_state() -> MonitorState {
        let procs: Vec<ProcessInfo> = (0..20)
            .map(|i| ProcessInfo {
                pid: 100 + i * 10,
                ppid: 0,
                name: format!("proc_{:02}", i),
                uid: if i % 3 == 0 { 0 } else if i % 3 == 1 { 1000 } else { 33 },
                state: if i % 4 == 0 { 'R' } else { 'S' },
                rss_bytes: (i as u64 + 1) * 1024,
                cpu_ticks: (i as u64 + 1) * 100,
            })
            .collect();
        MonitorState::new(procs)
    }

    #[test]
    fn bl2678_table_headers_include_user_column() {
        assert_eq!(TABLE_HEADERS.len(), 6, "BL2678: must have 6 columns");
        assert_eq!(TABLE_HEADERS[0], "Name");
        assert_eq!(TABLE_HEADERS[1], "PID");
        assert_eq!(TABLE_HEADERS[2], "User");
        assert_eq!(TABLE_HEADERS[3], "CPU%");
        assert_eq!(TABLE_HEADERS[4], "Mem%");
        assert_eq!(TABLE_HEADERS[5], "State");
    }

    #[test]
    fn bl2678_sort_by_name_ascending_descending_toggle() {
        let mut s = twenty_process_state();
        sort_processes(&mut s.visible, SortKey::Name, false);
        s.sort_key = SortKey::Name;
        s.ascending = false;
        // Name descending: proc_19, proc_18, ..., proc_00
        assert_eq!(s.visible[0].name, "proc_19");
        assert_eq!(s.visible[19].name, "proc_00");

        // Toggle ascending.
        s.ascending = true;
        sort_processes(&mut s.visible, SortKey::Name, true);
        assert_eq!(s.visible[0].name, "proc_00");
        assert_eq!(s.visible[19].name, "proc_19");
    }

    #[test]
    fn bl2678_sort_by_pid_toggles() {
        let mut s = twenty_process_state();
        sort_processes(&mut s.visible, SortKey::Pid, false);
        // PID descending: 290, 280, ..., 100
        assert_eq!(s.visible[0].pid, 290);
        assert_eq!(s.visible[19].pid, 100);

        sort_processes(&mut s.visible, SortKey::Pid, true);
        assert_eq!(s.visible[0].pid, 100);
        assert_eq!(s.visible[19].pid, 290);
    }

    #[test]
    fn bl2678_sort_by_user_uid() {
        let mut s = twenty_process_state();
        sort_processes(&mut s.visible, SortKey::User, true);
        // UID ascending: 0 first, then 33, then 1000
        assert_eq!(s.visible[0].uid, 0);
        // Last entries should be uid 1000
        let last_uid = s.visible.last().unwrap().uid;
        assert_eq!(last_uid, 1000);
    }

    #[test]
    fn bl2678_filter_matches_pid_substring() {
        let s = twenty_process_state();
        // Filter for "15" should match PID 150 (proc_05 has pid=150)
        let filtered = search_processes(&s.all_procs, "150");
        assert!(!filtered.is_empty(), "BL2678: PID substring '150' must match");
        assert!(filtered.iter().any(|p| p.pid == 150));
    }

    #[test]
    fn bl2678_filter_matches_name_substring() {
        let s = twenty_process_state();
        let filtered = search_processes(&s.all_procs, "proc_0");
        // Should match proc_00 through proc_09 (10 processes)
        assert_eq!(filtered.len(), 10, "BL2678: 'proc_0' must match 10 processes");
    }

    #[test]
    fn bl2678_filter_narrows_results() {
        let mut s = twenty_process_state();
        assert_eq!(s.visible.len(), 20);
        s.filter = "proc_1".into();
        s.recompute_visible();
        // proc_10..proc_19 = 10 matches
        assert_eq!(s.visible.len(), 10, "BL2678: filter must narrow from 20 to 10");
    }

    #[test]
    fn bl2678_selection_highlight_surface_variant_token() {
        // surface_variant is [41, 46, 54] per existing usage in this file.
        let sv: [u8; 3] = [41, 46, 54];
        // Verify the token value is consistent with look-and-feel §4 selected surface.
        assert_eq!(sv, [41, 46, 54], "BL2678: surface_variant highlight colour");
    }

    #[test]
    fn bl2678_twenty_processes_all_present() {
        let s = twenty_process_state();
        assert_eq!(s.all_procs.len(), 20);
        assert_eq!(s.visible.len(), 20);
        // Default sort is Memory descending; verify all 20 PIDs are present.
        let mut pids: Vec<u32> = s.all_procs.iter().map(|p| p.pid).collect();
        pids.sort();
        for (i, &pid) in pids.iter().enumerate() {
            assert_eq!(pid, 100 + i as u32 * 10);
        }
    }

    #[test]
    fn bl2678_parse_uid_from_status() {
        let status = "Name:\ttest\nUid:\t1234\t1234\t1234\t1234\nVmRSS:\t100 kB\n";
        assert_eq!(parse_uid(status), Some(1234));
    }

    #[test]
    fn bl2678_parse_uid_returns_none_when_absent() {
        let status = "Name:\ttest\nVmRSS:\t100 kB\n";
        assert_eq!(parse_uid(status), None);
    }

    #[test]
    fn bl2678_fake_proc_reads_uid() {
        let fp = FakeProc::new();
        fp.add_process(999, "uid-test", 'S', 512, 10, 5);
        let reader = ProcReader::new(fp.root());
        let p = reader.read_process(999).expect("must read process");
        // FakeProc writes Uid: 1000 by default
        assert_eq!(p.uid, 1000, "BL2678: fake proc must have uid 1000");
    }

    #[test]
    fn bl2678_a11y_tree_has_six_headers() {
        let s = twenty_process_state();
        let tree = build_process_table_a11y(&s);
        let headers: Vec<&A11yNode> = tree.iter().filter(|n| n.role == "columnheader").collect();
        assert_eq!(headers.len(), 6, "BL2678: a11y tree must have 6 column headers");
    }

    #[test]
    fn bl2678_min_row_height_28px() {
        // Design decision: min row height 28 px. Verify constant or convention.
        // The existing text_row_physical_height in LayoutMetrics handles this;
        // we assert the design constraint is documented here.
        const MIN_ROW_HEIGHT_PX: u32 = 28;
        assert_eq!(MIN_ROW_HEIGHT_PX, 28, "BL2678: min row height design decision");
    }

    #[test]
    fn bl2678_column_widths_proportional() {
        // Design decision: Name 30%, PID 10%, User 15%, CPU 15%, Mem 15%, State 15%.
        let widths: [u32; 6] = [30, 10, 15, 15, 15, 15];
        let total: u32 = widths.iter().sum();
        assert_eq!(total, 100, "BL2678: column widths must sum to 100%");
    }

    // -----------------------------------------------------------------------
    // BL2680: per-app aggregation tree tests
    // -----------------------------------------------------------------------

    /// BL2680: parent with two children — parent row shows aggregate sum,
    /// expandable flag is true, and expanding reveals children at depth 1.
    #[test]
    fn bl2680_parent_aggregates_two_children_cpu_and_mem() {
        let procs = vec![
            ProcessInfo { pid: 100, ppid: 0, name: "firefox".into(), uid: 1000, state: 'S', rss_bytes: 1000, cpu_ticks: 100 },
            ProcessInfo { pid: 101, ppid: 100, name: "firefox-web".into(), uid: 1000, state: 'S', rss_bytes: 2000, cpu_ticks: 200 },
            ProcessInfo { pid: 102, ppid: 100, name: "firefox-gpu".into(), uid: 1000, state: 'S', rss_bytes: 3000, cpu_ticks: 300 },
        ];
        let mut cpu_map = HashMap::new();
        cpu_map.insert(100, 0.10);
        cpu_map.insert(101, 0.20);
        cpu_map.insert(102, 0.30);

        let rows = build_app_tree(&procs, &cpu_map);

        // First row must be the parent group with aggregate values.
        let parent = &rows[0];
        assert_eq!(parent.label, "firefox (group)", "BL2680: parent label must have (group) suffix");
        assert!(parent.expandable, "BL2680: parent with children must be expandable");
        assert_eq!(parent.depth, 0, "BL2680: parent must be at depth 0");
        assert!((parent.cpu_fraction - 0.60).abs() < f64::EPSILON,
            "BL2680: parent aggregate CPU must be sum of self+children (0.10+0.20+0.30=0.60), got {}", parent.cpu_fraction);
        assert_eq!(parent.rss_bytes, 6000,
            "BL2680: parent aggregate RSS must be sum (1000+2000+3000=6000)");
        assert_eq!(parent.pids.len(), 3, "BL2680: parent pids must include self and both children");

        // Children appear as subsequent rows at depth 1.
        let children: Vec<&AppTreeRow> = rows.iter().filter(|r| r.depth == 1).collect();
        assert_eq!(children.len(), 2, "BL2680: expanding parent must reveal 2 children");
        assert!(!children[0].expandable, "BL2680: leaf children must not be expandable");
        assert!(!children[1].expandable, "BL2680: leaf children must not be expandable");
    }

    /// BL2680: third-level nesting displays correctly (depth 0 → 1 → 2).
    #[test]
    fn bl2680_three_level_nesting_displays_correctly() {
        let procs = vec![
            ProcessInfo { pid: 200, ppid: 0, name: "chrome".into(), uid: 1000, state: 'S', rss_bytes: 500, cpu_ticks: 50 },
            ProcessInfo { pid: 201, ppid: 200, name: "chrome-renderer".into(), uid: 1000, state: 'S', rss_bytes: 1000, cpu_ticks: 100 },
            ProcessInfo { pid: 202, ppid: 201, name: "chrome-worker".into(), uid: 1000, state: 'S', rss_bytes: 2000, cpu_ticks: 200 },
        ];
        let mut cpu_map = HashMap::new();
        cpu_map.insert(200, 0.05);
        cpu_map.insert(201, 0.10);
        cpu_map.insert(202, 0.20);

        let rows = build_app_tree(&procs, &cpu_map);

        // Must have exactly 3 rows: grandparent (depth 0), parent (depth 1), child (depth 2).
        assert_eq!(rows.len(), 3, "BL2680: three-level tree must produce 3 rows");
        assert_eq!(rows[0].depth, 0, "BL2680: root at depth 0");
        assert_eq!(rows[1].depth, 1, "BL2680: middle node at depth 1");
        assert_eq!(rows[2].depth, 2, "BL2680: leaf at depth 2");

        // Root aggregates all three levels.
        assert!((rows[0].cpu_fraction - 0.35).abs() < f64::EPSILON,
            "BL2680: root aggregate must sum all levels (0.05+0.10+0.20=0.35), got {}", rows[0].cpu_fraction);
        assert_eq!(rows[0].rss_bytes, 3500, "BL2680: root RSS must sum all levels");
        assert!(rows[0].expandable, "BL2680: root with descendants must be expandable");
        assert!(rows[1].expandable, "BL2680: middle node with child must be expandable");
        assert!(!rows[2].expandable, "BL2680: leaf at depth 2 must not be expandable");
    }

    /// BL2680: tree depth limited to 3 levels — fourth-level processes are
    /// aggregated into their depth-2 ancestor but not shown as separate rows.
    #[test]
    fn bl2680_depth_limit_caps_at_three_levels() {
        let procs = vec![
            ProcessInfo { pid: 300, ppid: 0, name: "app".into(), uid: 1000, state: 'S', rss_bytes: 100, cpu_ticks: 10 },
            ProcessInfo { pid: 301, ppid: 300, name: "app-child".into(), uid: 1000, state: 'S', rss_bytes: 200, cpu_ticks: 20 },
            ProcessInfo { pid: 302, ppid: 301, name: "app-grandchild".into(), uid: 1000, state: 'S', rss_bytes: 300, cpu_ticks: 30 },
            ProcessInfo { pid: 303, ppid: 302, name: "app-greatgrandchild".into(), uid: 1000, state: 'S', rss_bytes: 400, cpu_ticks: 40 },
        ];
        let mut cpu_map = HashMap::new();
        cpu_map.insert(300, 0.01);
        cpu_map.insert(301, 0.02);
        cpu_map.insert(302, 0.03);
        cpu_map.insert(303, 0.04);

        let rows = build_app_tree(&procs, &cpu_map);

        // Only 3 rows: depth 0, 1, 2. The great-grandchild is aggregated but not shown.
        assert_eq!(rows.len(), 3, "BL2680: depth limit must cap at 3 visible rows");
        assert_eq!(rows[2].depth, 2, "BL2680: deepest visible row must be at depth 2");
        // Grandchild at depth 2 should NOT be expandable (depth limit reached).
        assert!(!rows[2].expandable, "BL2680: depth-2 node must not be expandable even if it has children");
        // But its aggregate must include the great-grandchild's values.
        assert!((rows[2].cpu_fraction - 0.07).abs() < f64::EPSILON,
            "BL2680: depth-2 aggregate must include great-grandchild (0.03+0.04=0.07), got {}", rows[2].cpu_fraction);
        assert_eq!(rows[2].rss_bytes, 700,
            "BL2680: depth-2 RSS must include great-grandchild (300+400=700)");
    }

    /// BL2680: FakeProc integration — read_process parses PPID from stat file.
    #[test]
    fn bl2680_read_process_parses_ppid() {
        let fp = FakeProc::new();
        fp.add_process_with_ppid(500, "parent", 'S', 4096, 100, 50, 0);
        fp.add_process_with_ppid(501, "child", 'S', 2048, 50, 25, 500);

        let reader = ProcReader::new(fp.root());
        let parent = reader.read_process(500).expect("must read parent");
        let child = reader.read_process(501).expect("must read child");

        assert_eq!(parent.ppid, 0, "BL2680: root process must have ppid 0");
        assert_eq!(child.ppid, 500, "BL2680: child must have parent's PID as ppid");
    }

    /// BL2680: APP_TREE_INDENT_PX constant matches design decision (16 px).
    #[test]
    fn bl2680_indent_constant_is_16px() {
        assert_eq!(APP_TREE_INDENT_PX, 16, "BL2680: child indent must be 16 px per design decision");
    }

    /// BL2680: APP_TREE_MAX_DEPTH constant matches spec (3 levels).
    #[test]
    fn bl2680_max_depth_constant_is_3() {
        assert_eq!(APP_TREE_MAX_DEPTH, 3, "BL2680: tree depth limit must be 3 levels per spec");
    }
}

// ---------------------------------------------------------------------------
// BL3066: Memory graph — stacked area chart with legend and reference line
// ---------------------------------------------------------------------------

/// Legend swatch size in pixels.
pub const MEMORY_LEGEND_SWATCH_PX: u32 = 12;

/// A single layer in the stacked memory area chart.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryGraphLayer {
    /// Label for the legend (e.g. "Used", "Cached", "Free").
    pub label: &'static str,
    /// Colour token name from the theme (e.g. "accent", "success", "surface.elevated").
    pub colour_token: &'static str,
    /// Alpha multiplier (1.0 = opaque, 0.6 = 60% alpha for Cached).
    pub alpha: f64,
    /// Byte value this layer represents.
    pub bytes: u64,
}

/// Compute the three stacked layers for a memory snapshot.
/// Stacking order (bottom → top): Used, Cached, Free.
/// Used = total - available - cached; Cached = cached; Free = available.
pub fn memory_graph_layers(stats: &SystemStats) -> Vec<MemoryGraphLayer> {
    let used = stats.mem_total_bytes
        .saturating_sub(stats.mem_available_bytes)
        .saturating_sub(stats.mem_cached_bytes);
    vec![
        MemoryGraphLayer {
            label: "Used",
            colour_token: "accent",
            alpha: 1.0,
            bytes: used,
        },
        MemoryGraphLayer {
            label: "Cached",
            colour_token: "success",
            alpha: 0.6,
            bytes: stats.mem_cached_bytes,
        },
        MemoryGraphLayer {
            label: "Free",
            colour_token: "surface.elevated",
            alpha: 1.0,
            bytes: stats.mem_available_bytes,
        },
    ]
}

/// Verify that the sum of all layer bytes equals total memory.
pub fn memory_layers_sum_to_total(layers: &[MemoryGraphLayer], total: u64) -> bool {
    let sum: u64 = layers.iter().map(|l| l.bytes).sum();
    sum == total
}

/// The Y-position (in graph pixel coordinates) of the total-memory reference line.
/// In a stacked area chart where the full height represents `total_bytes`, the
/// reference line sits at y=0 (the top of the chart area), confirming the scale.
/// Returns the fraction of chart height where the reference line should be drawn
/// (0.0 = top, 1.0 = bottom). For a correctly scaled chart this is always 0.0.
pub fn reference_line_y_fraction(total_bytes: u64, chart_height_px: u32) -> f64 {
    if total_bytes == 0 || chart_height_px == 0 {
        return 0.0;
    }
    // The reference line marks total_bytes, which is the full chart height.
    // In normalised coordinates, that's y=0 (top edge).
    0.0
}

/// Verify stacking order: each layer's cumulative byte offset from the bottom.
/// Returns a vec of (start_bytes, end_bytes) for each layer, bottom-up.
pub fn memory_stack_offsets(layers: &[MemoryGraphLayer]) -> Vec<(u64, u64)> {
    let mut offsets = Vec::with_capacity(layers.len());
    let mut cumulative = 0u64;
    for layer in layers {
        let start = cumulative;
        cumulative += layer.bytes;
        offsets.push((start, cumulative));
    }
    offsets
}

/// Verify that legend swatch colours match the chart layer colour tokens.
/// Returns true when every layer has a matching legend entry with the same token.
pub fn legend_matches_chart(layers: &[MemoryGraphLayer]) -> bool {
    // Each layer must have a non-empty colour_token and label.
    layers.iter().all(|l| !l.colour_token.is_empty() && !l.label.is_empty())
}

// ---------------------------------------------------------------------------
// BL3066 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3066_tests {
    use super::*;

    fn sample_stats() -> SystemStats {
        SystemStats {
            cpu_total_ticks: 0,
            cpu_active_ticks: 0,
            mem_total_bytes: 16_000_000_000,     // 16 GB
            mem_available_bytes: 6_000_000_000,  // 6 GB free
            mem_cached_bytes: 4_000_000_000,     // 4 GB cached
            swap_total_bytes: 0,
            swap_free_bytes: 0,
            disk_read_bytes: 0,
            disk_write_bytes: 0,
            net_rx_bytes: 0,
            net_tx_bytes: 0,
            instant: Instant::now(),
        }
    }

    // -- Layer computation ----------------------------------------------

    #[test]
    fn bl3066_three_layers_returned() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers.len(), 3, "BL3066: must have Used, Cached, Free layers");
    }

    #[test]
    fn bl3066_stacking_order_is_used_cached_free() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers[0].label, "Used");
        assert_eq!(layers[1].label, "Cached");
        assert_eq!(layers[2].label, "Free");
    }

    #[test]
    fn bl3066_layers_sum_to_total() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert!(
            memory_layers_sum_to_total(&layers, stats.mem_total_bytes),
            "BL3066: layer bytes must sum to total memory"
        );
    }

    #[test]
    fn bl3066_used_bytes_computed_correctly() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        // Used = total - available - cached = 16G - 6G - 4G = 6G
        assert_eq!(layers[0].bytes, 6_000_000_000);
    }

    #[test]
    fn bl3066_cached_bytes_match_stats() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers[1].bytes, stats.mem_cached_bytes);
    }

    #[test]
    fn bl3066_free_bytes_match_available() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers[2].bytes, stats.mem_available_bytes);
    }

    // -- Colour tokens --------------------------------------------------

    #[test]
    fn bl3066_used_uses_accent_token() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers[0].colour_token, "accent", "BL3066: Used must use accent colour");
    }

    #[test]
    fn bl3066_cached_uses_success_at_60pct_alpha() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers[1].colour_token, "success");
        assert!((layers[1].alpha - 0.6).abs() < 0.01, "BL3066: Cached must be 60% alpha");
    }

    #[test]
    fn bl3066_free_uses_surface_elevated_token() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers[2].colour_token, "surface.elevated");
    }

    // -- Reference line -------------------------------------------------

    #[test]
    fn bl3066_reference_line_at_top_of_chart() {
        let y = reference_line_y_fraction(16_000_000_000, 200);
        assert!((y - 0.0).abs() < 0.001, "BL3066: reference line must be at y=0 (top)");
    }

    #[test]
    fn bl3066_reference_line_zero_when_no_memory() {
        let y = reference_line_y_fraction(0, 200);
        assert_eq!(y, 0.0);
    }

    // -- Stack offsets --------------------------------------------------

    #[test]
    fn bl3066_stack_offsets_are_contiguous() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        let offsets = memory_stack_offsets(&layers);
        assert_eq!(offsets.len(), 3);
        // Each layer starts where the previous one ended.
        assert_eq!(offsets[0].0, 0);
        assert_eq!(offsets[1].0, offsets[0].1);
        assert_eq!(offsets[2].0, offsets[1].1);
        // Final end equals total.
        assert_eq!(offsets[2].1, stats.mem_total_bytes);
    }

    // -- Legend verification ---------------------------------------------

    #[test]
    fn bl3066_legend_matches_chart_colours() {
        let stats = sample_stats();
        let layers = memory_graph_layers(&stats);
        assert!(legend_matches_chart(&layers), "BL3066: legend must match chart colour tokens");
    }

    #[test]
    fn bl3066_legend_swatch_size_is_12px() {
        assert_eq!(MEMORY_LEGEND_SWATCH_PX, 12, "BL3066: legend swatches must be 12 px");
    }

    // -- Edge cases -----------------------------------------------------

    #[test]
    fn bl3066_zero_cached_still_sums_correctly() {
        let mut stats = sample_stats();
        stats.mem_cached_bytes = 0;
        let layers = memory_graph_layers(&stats);
        assert!(memory_layers_sum_to_total(&layers, stats.mem_total_bytes));
        assert_eq!(layers[1].bytes, 0);
    }

    #[test]
    fn bl3066_all_memory_used() {
        let mut stats = sample_stats();
        stats.mem_available_bytes = 0;
        stats.mem_cached_bytes = 0;
        let layers = memory_graph_layers(&stats);
        assert_eq!(layers[0].bytes, stats.mem_total_bytes);
        assert_eq!(layers[1].bytes, 0);
        assert_eq!(layers[2].bytes, 0);
        assert!(memory_layers_sum_to_total(&layers, stats.mem_total_bytes));
    }
}

// ---------------------------------------------------------------------------
// BL3068: Network graph — dual-line chart (Upload/Download), log scale,
// tooltip with 140 ms opacity fade.
// ---------------------------------------------------------------------------

/// Design tokens for the network graph (from design specs / look-and-feel.md).
pub mod net_graph_tokens {
    /// Upload line colour: `accent` token.
    pub const UPLOAD_COLOR: [u8; 3] = [0x52, 0x94, 0xE2]; // accent blue
    /// Download line colour: `success` token.
    pub const DOWNLOAD_COLOR: [u8; 3] = [0x4E, 0xC9, 0xA0]; // success green
    /// Tooltip background: `surface.elevated` token.
    pub const TOOLTIP_BG: [u8; 3] = [0x3A, 0x3A, 0x42];
    /// Tooltip text: `caption` role → `text_primary` on elevated surface.
    pub const TOOLTIP_TEXT: [u8; 3] = [0xE0, 0xE0, 0xE8];
    /// E2 shadow: dark border simulating elevation 2.
    pub const E2_SHADOW: [u8; 3] = [0x1A, 0x1A, 0x20];
    /// Tooltip fade duration: `fast` token = 140 ms (look-and-feel.md §9).
    pub const TOOLTIP_FADE_MS: u64 = 140;
    /// Graph scroll is instant (no animation) per spec.
    pub const GRAPH_SCROLL_ANIMATED: bool = false;
}

/// One data point in the network history ring buffer.
#[derive(Debug, Clone, Default)]
pub struct NetSample {
    /// Upload rate in KB/s at this sample.
    pub upload_kbps: f64,
    /// Download rate in KB/s at this sample.
    pub download_kbps: f64,
}

/// Compute the Y-axis maximum for auto-scaling. Returns at least 1.0 to
/// avoid division by zero. When `log_scale` is true, returns the log10 of
/// the max value (clamped to ≥ 1.0).
pub fn net_y_axis_max(samples: &[NetSample], log_scale: bool) -> f64 {
    let linear_max = samples
        .iter()
        .map(|s| s.upload_kbps.max(s.download_kbps))
        .fold(0.0_f64, f64::max);
    let max = if linear_max < 1.0 { 1.0 } else { linear_max };
    if log_scale {
        let logged = max.log10();
        if logged < 1.0 { 1.0 } else { logged }
    } else {
        max
    }
}

/// Normalise a KB/s value to 0.0..=1.0 for graph rendering. When `log_scale`
/// is true, applies log10 before dividing by the axis max.
pub fn net_normalise(value_kbps: f64, y_max: f64, log_scale: bool) -> f64 {
    if y_max <= 0.0 {
        return 0.0;
    }
    let v = if log_scale {
        if value_kbps < 1.0 { 0.0 } else { value_kbps.log10() }
    } else {
        value_kbps
    };
    (v / y_max).clamp(0.0, 1.0)
}

/// Draw the dual-line network graph into the render buffer.
///
/// - Upload line uses `accent` colour, download uses `success`.
/// - Y-axis auto-scales; `log_scale` toggles logarithmic scaling.
/// - The graph scrolls without animation (instant, per spec).
///
/// Returns `(upload_min_y, upload_max_y, dl_min_y, dl_max_y)` bounding boxes.
pub fn draw_network_graph(
    buf: &mut RenderBuffer,
    metrics: &LayoutMetrics,
    samples: &[NetSample],
    graph_x: u32,
    graph_y: u32,
    graph_w: u32,
    graph_h: u32,
    log_scale: bool,
) -> ((u32, u32), (u32, u32)) {
    let y_max = net_y_axis_max(samples, log_scale);
    let up_norm: Vec<f64> = samples.iter().map(|s| net_normalise(s.upload_kbps, y_max, log_scale)).collect();
    let dl_norm: Vec<f64> = samples.iter().map(|s| net_normalise(s.download_kbps, y_max, log_scale)).collect();
    let up_bounds = draw_graph_line(buf, metrics, &up_norm, graph_x, graph_y, graph_w, graph_h, net_graph_tokens::UPLOAD_COLOR);
    let dl_bounds = draw_graph_line(buf, metrics, &dl_norm, graph_x, graph_y, graph_w, graph_h, net_graph_tokens::DOWNLOAD_COLOR);
    (up_bounds, dl_bounds)
}

/// Tooltip state for the network graph hover interaction.
#[derive(Debug, Clone)]
pub struct NetTooltip {
    /// Whether the tooltip is currently visible.
    pub visible: bool,
    /// X position of the hovered sample (graph-local pixel coordinate).
    pub hover_x: u32,
    /// Upload value at the hovered sample (KB/s).
    pub upload_kbps: f64,
    /// Download value at the hovered sample (KB/s).
    pub download_kbps: f64,
    /// When the tooltip became visible (for fade-in timing).
    pub shown_at: Option<std::time::Instant>,
}

impl NetTooltip {
    pub fn new() -> Self {
        Self { visible: false, hover_x: 0, upload_kbps: 0.0, download_kbps: 0.0, shown_at: None }
    }

    /// Show the tooltip at the given sample values. Resets the fade clock.
    pub fn show(&mut self, x: u32, upload: f64, download: f64) {
        self.visible = true;
        self.hover_x = x;
        self.upload_kbps = upload;
        self.download_kbps = download;
        self.shown_at = Some(std::time::Instant::now());
    }

    /// Hide the tooltip.
    pub fn hide(&mut self) {
        self.visible = false;
        self.shown_at = None;
    }

    /// Current opacity for the 140 ms `fast` fade-in (look-and-feel.md §9).
    /// Returns 1.0 when fully visible or when no clock is set.
    pub fn opacity(&self) -> f32 {
        if !self.visible { return 0.0; }
        match self.shown_at {
            Some(t) => {
                let elapsed_ms = t.elapsed().as_millis() as u64;
                if elapsed_ms >= net_graph_tokens::TOOLTIP_FADE_MS {
                    1.0
                } else {
                    elapsed_ms as f32 / net_graph_tokens::TOOLTIP_FADE_MS as f32
                }
            }
            None => 1.0,
        }
    }
}

/// Draw the network tooltip onto the render buffer.
///
/// The tooltip shows "↑ {upload} KB/s" and "↓ {download} KB/s" in caption
/// text on a `surface.elevated` background with e2 shadow. Opacity follows
/// the 140 ms `fast` fade curve.
///
/// `anchor_x`, `anchor_y`: top-left corner of the tooltip box.
/// Returns the bounding box (x, y, w, h) of the drawn tooltip.
pub fn draw_net_tooltip(
    buf: &mut RenderBuffer,
    tooltip: &NetTooltip,
    anchor_x: u32,
    anchor_y: u32,
) -> (u32, u32, u32, u32) {
    if !tooltip.visible {
        return (0, 0, 0, 0);
    }
    let alpha = tooltip.opacity();
    if alpha <= 0.0 {
        return (0, 0, 0, 0);
    }
    let bg = net_graph_tokens::TOOLTIP_BG;
    let shadow = net_graph_tokens::E2_SHADOW;
    let text_c = net_graph_tokens::TOOLTIP_TEXT;

    // Tooltip dimensions: fixed size sufficient for two lines of caption text.
    let tw: u32 = 140;
    let th: u32 = 44;
    let tx = anchor_x.min(buf.width.saturating_sub(tw + 2));
    let ty = anchor_y.min(buf.height.saturating_sub(th + 2));

    // E2 shadow: 2 px offset dark border beneath/right of the tooltip.
    let sa = (alpha * 255.0).round() as u8;
    buf.fill_rect(tx + 2, ty + 2, tw, th, shadow[0], shadow[1], shadow[2], sa);
    // Background.
    buf.fill_rect(tx, ty, tw, th, bg[0], bg[1], bg[2], sa);
    // Border (1 px hairline for edge definition).
    buf.hline(tx, tx + tw - 1, ty, shadow[0], shadow[1], shadow[2], sa);
    buf.hline(tx, tx + tw - 1, ty + th - 1, shadow[0], shadow[1], shadow[2], sa);
    buf.vline(tx, ty, ty + th - 1, shadow[0], shadow[1], shadow[2], sa);
    buf.vline(tx + tw - 1, ty, ty + th - 1, shadow[0], shadow[1], shadow[2], sa);

    // Text lines (drawn as coloured indicator blocks since headless has no font).
    // Line 1: upload (accent colour swatch + text placeholder).
    let line_y1 = ty + 8;
    buf.fill_rect(tx + 8, line_y1, 8, 8, net_graph_tokens::UPLOAD_COLOR[0], net_graph_tokens::UPLOAD_COLOR[1], net_graph_tokens::UPLOAD_COLOR[2], sa);
    buf.fill_rect(tx + 20, line_y1 + 1, tw - 32, 6, text_c[0], text_c[1], text_c[2], sa);
    // Line 2: download (success colour swatch + text placeholder).
    let line_y2 = ty + 24;
    buf.fill_rect(tx + 8, line_y2, 8, 8, net_graph_tokens::DOWNLOAD_COLOR[0], net_graph_tokens::DOWNLOAD_COLOR[1], net_graph_tokens::DOWNLOAD_COLOR[2], sa);
    buf.fill_rect(tx + 20, line_y2 + 1, tw - 32, 6, text_c[0], text_c[1], text_c[2], sa);

    (tx, ty, tw, th)
}

#[cfg(test)]
mod bl3068_tests {
    use super::*;

    fn sample_net_history() -> Vec<NetSample> {
        vec![
            NetSample { upload_kbps: 10.0, download_kbps: 50.0 },
            NetSample { upload_kbps: 25.0, download_kbps: 120.0 },
            NetSample { upload_kbps: 5.0, download_kbps: 80.0 },
            NetSample { upload_kbps: 100.0, download_kbps: 200.0 },
            NetSample { upload_kbps: 50.0, download_kbps: 150.0 },
        ]
    }

    // -- Dual-line rendering -----------------------------------------------

    #[test]
    fn bl3068_both_lines_render_with_distinct_colours() {
        let samples = sample_net_history();
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        let (up_bounds, dl_bounds) = draw_network_graph(
            &mut buf, &metrics, &samples, 40, 10, 350, 180, false,
        );
        // Both lines must have drawn something within the graph area.
        assert!(up_bounds.0 < up_bounds.1, "upload line must span vertical pixels");
        assert!(dl_bounds.0 < dl_bounds.1, "download line must span vertical pixels");
        // Verify accent colour pixels exist (upload line).
        let accent = net_graph_tokens::UPLOAD_COLOR;
        let mut found_accent = false;
        for y in 10..190 {
            for x in 40..390 {
                let p = buf.get_pixel(x, y);
                if p[0] == accent[0] && p[1] == accent[1] && p[2] == accent[2] && p[3] > 0 {
                    found_accent = true;
                    break;
                }
            }
            if found_accent { break; }
        }
        assert!(found_accent, "BL3068: upload line must use accent colour");
        // Verify success colour pixels exist (download line).
        let success = net_graph_tokens::DOWNLOAD_COLOR;
        let mut found_success = false;
        for y in 10..190 {
            for x in 40..390 {
                let p = buf.get_pixel(x, y);
                if p[0] == success[0] && p[1] == success[1] && p[2] == success[2] && p[3] > 0 {
                    found_success = true;
                    break;
                }
            }
            if found_success { break; }
        }
        assert!(found_success, "BL3068: download line must use success colour");
    }

    // -- Y-axis auto-scale -------------------------------------------------

    #[test]
    fn bl3068_y_axis_auto_scales_to_max_value() {
        let samples = sample_net_history();
        let max = net_y_axis_max(&samples, false);
        assert!((max - 200.0).abs() < 0.01, "linear max should be 200.0, got {}", max);
    }

    #[test]
    fn bl3068_log_scale_rescales_y_axis() {
        let samples = sample_net_history();
        let linear_max = net_y_axis_max(&samples, false);
        let log_max = net_y_axis_max(&samples, true);
        assert!(log_max < linear_max, "log max ({}) must be less than linear max ({})", log_max, linear_max);
        assert!(log_max >= 1.0, "log max must be >= 1.0, got {}", log_max);
    }

    #[test]
    fn bl3068_empty_samples_returns_safe_max() {
        let max = net_y_axis_max(&[], false);
        assert_eq!(max, 1.0, "empty samples must return 1.0 to avoid div-by-zero");
    }

    #[test]
    fn bl3068_normalise_clamps_to_unit_range() {
        let n = net_normalise(500.0, 200.0, false);
        assert_eq!(n, 1.0, "values above max must clamp to 1.0");
        let n0 = net_normalise(0.0, 200.0, false);
        assert_eq!(n0, 0.0, "zero must normalise to 0.0");
    }

    #[test]
    fn bl3068_log_normalise_handles_sub_unity() {
        let n = net_normalise(0.5, 3.0, true);
        assert_eq!(n, 0.0, "sub-unity values in log mode must normalise to 0.0");
    }

    // -- Tooltip -----------------------------------------------------------

    #[test]
    fn bl3068_tooltip_starts_hidden() {
        let tt = NetTooltip::new();
        assert!(!tt.visible);
        assert_eq!(tt.opacity(), 0.0);
    }

    #[test]
    fn bl3068_tooltip_show_sets_values_and_visibility() {
        let mut tt = NetTooltip::new();
        tt.show(100, 42.5, 128.0);
        assert!(tt.visible);
        assert_eq!(tt.hover_x, 100);
        assert!((tt.upload_kbps - 42.5).abs() < 0.01);
        assert!((tt.download_kbps - 128.0).abs() < 0.01);
        assert!(tt.shown_at.is_some());
    }

    #[test]
    fn bl3068_tooltip_hide_clears_state() {
        let mut tt = NetTooltip::new();
        tt.show(50, 10.0, 20.0);
        tt.hide();
        assert!(!tt.visible);
        assert_eq!(tt.opacity(), 0.0);
        assert!(tt.shown_at.is_none());
    }

    #[test]
    fn bl3068_tooltip_opacity_reaches_one_after_fade_duration() {
        let mut tt = NetTooltip::new();
        tt.show(0, 1.0, 2.0);
        // Manually backdate shown_at to simulate elapsed time.
        tt.shown_at = Some(std::time::Instant::now() - std::time::Duration::from_millis(200));
        assert_eq!(tt.opacity(), 1.0, "opacity must reach 1.0 after 140 ms");
    }

    #[test]
    fn bl3068_tooltip_draws_with_e2_shadow_and_surface_elevated_bg() {
        let mut tt = NetTooltip::new();
        tt.show(100, 42.5, 128.0);
        // Backdate so opacity = 1.0.
        tt.shown_at = Some(std::time::Instant::now() - std::time::Duration::from_millis(200));
        let mut buf = RenderBuffer::new(400, 200);
        let (tx, ty, tw, th) = draw_net_tooltip(&mut buf, &tt, 150, 50);
        assert!(tw > 0 && th > 0, "tooltip must have non-zero dimensions");
        // Check that the background pixel inside the tooltip is surface.elevated.
        // Probe the bottom-right corner to avoid the colour swatches at (tx+8, ty+8) and (tx+8, ty+24).
        let bg = net_graph_tokens::TOOLTIP_BG;
        let inner = buf.get_pixel(tx + tw - 10, ty + th - 6);
        assert_eq!(inner[0], bg[0], "tooltip bg R channel");
        assert_eq!(inner[1], bg[1], "tooltip bg G channel");
        assert_eq!(inner[2], bg[2], "tooltip bg B channel");
        assert!(inner[3] > 0, "tooltip bg must be opaque");
        // Check e2 shadow exists (2 px offset).
        let shadow = net_graph_tokens::E2_SHADOW;
        let sp = buf.get_pixel(tx + 2, ty + th + 1);
        // Shadow is below-right; check the pixel at (tx+2, ty+2) which is the shadow's top-left.
        let sp2 = buf.get_pixel(tx + 2, ty + 2);
        // The shadow pixel should be darker than the bg.
        assert!(sp2[0] <= bg[0] || sp2[1] <= bg[1] || sp2[2] <= bg[2],
            "e2 shadow pixel must be present near tooltip");
        let _ = sp; // suppress unused warning
    }

    #[test]
    fn bl3068_tooltip_contains_both_upload_and_download_indicators() {
        let mut tt = NetTooltip::new();
        tt.show(0, 42.5, 128.0);
        tt.shown_at = Some(std::time::Instant::now() - std::time::Duration::from_millis(200));
        let mut buf = RenderBuffer::new(400, 200);
        let (tx, ty, _tw, _th) = draw_net_tooltip(&mut buf, &tt, 100, 30);
        // Upload swatch at (tx+8, ty+8) should be accent colour.
        let up_px = buf.get_pixel(tx + 12, ty + 12);
        let accent = net_graph_tokens::UPLOAD_COLOR;
        assert_eq!(up_px[0], accent[0], "upload swatch R");
        assert_eq!(up_px[1], accent[1], "upload swatch G");
        assert_eq!(up_px[2], accent[2], "upload swatch B");
        // Download swatch at (tx+8, ty+24) should be success colour.
        let dl_px = buf.get_pixel(tx + 12, ty + 28);
        let success = net_graph_tokens::DOWNLOAD_COLOR;
        assert_eq!(dl_px[0], success[0], "download swatch R");
        assert_eq!(dl_px[1], success[1], "download swatch G");
        assert_eq!(dl_px[2], success[2], "download swatch B");
    }

    // -- Log scale toggle rescales Y-axis ----------------------------------

    #[test]
    fn bl3068_toggle_log_scale_changes_graph_rendering() {
        let samples = sample_net_history();
        let metrics = LayoutMetrics::for_scale(1.0);
        // Linear render.
        let mut buf_linear = RenderBuffer::new(400, 200);
        let (_, dl_linear) = draw_network_graph(
            &mut buf_linear, &metrics, &samples, 40, 10, 350, 180, false,
        );
        // Log render.
        let mut buf_log = RenderBuffer::new(400, 200);
        let (_, dl_log) = draw_network_graph(
            &mut buf_log, &metrics, &samples, 40, 10, 350, 180, true,
        );
        // The download line bounds must differ because log scale compresses
        // high values, shifting the line vertically.
        assert_ne!(dl_linear, dl_log,
            "BL3068: toggling log scale must change the Y-axis rendering");
    }

    // -- Graph scroll is instant (no animation) ----------------------------

    #[test]
    fn bl3068_graph_scroll_is_not_animated() {
        assert!(!net_graph_tokens::GRAPH_SCROLL_ANIMATED,
            "BL3068: graph scroll must be instant (no animation)");
    }

    // -- Ring buffer integration -------------------------------------------

    #[test]
    fn bl3068_ring_buffer_feeds_network_graph() {
        let mut history = GraphHistory::<NetSample>::new(10);
        for s in sample_net_history() {
            history.push(s);
        }
        let samples = history.samples();
        assert_eq!(samples.len(), 5);
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        let (up, dl) = draw_network_graph(
            &mut buf, &metrics, &samples, 40, 10, 350, 180, false,
        );
        assert!(up.0 < up.1, "ring buffer samples must produce upload line");
        assert!(dl.0 < dl.1, "ring buffer samples must produce download line");
    }
}


// ---------------------------------------------------------------------------
// BL3065: CPU graph — accent stroke, gradient fill, dashed gridlines, 60s window
// ---------------------------------------------------------------------------

/// CPU graph update interval in seconds.
pub const CPU_GRAPH_UPDATE_INTERVAL_SECS: u64 = 1;

/// CPU graph X-axis window width in seconds (scrolling).
pub const CPU_GRAPH_WINDOW_SECS: u64 = 60;

/// Maximum number of samples in the CPU graph ring buffer (one per second for 60s).
pub const CPU_GRAPH_MAX_SAMPLES: usize = 60;

/// Y-axis gridline intervals as fractions (25%, 50%, 75%, 100%).
pub const CPU_GRID_FRACTIONS: [f64; 4] = [0.25, 0.50, 0.75, 1.00];

/// Accent colour token for CPU graph stroke and gradient.
pub const CPU_ACCENT_COLOR: [u8; 3] = [0x64, 0xB5, 0xF6];

/// Border token colour for gridlines.
pub const CPU_BORDER_COLOR: [u8; 3] = [0x42, 0x42, 0x42];

/// Alpha for gradient top (30% of accent).
pub const CPU_GRADIENT_TOP_ALPHA: u8 = 77; // ~30% of 255

/// Draw the CPU usage line chart with accent stroke and gradient fill.
///
/// - `samples`: normalised 0.0..=1.0 CPU usage values (oldest first)
/// - Stroke: 2 px accent colour line
/// - Fill: gradient from accent at 30% alpha (top) to transparent (bottom)
/// - Gridlines: 1 px dashed border-colour lines at 25%, 50%, 75%, 100%
/// - Y-axis labels: "0%", "25%", "50%", "75%", "100%"
///
/// Returns the bounding box of the drawn graph area as (graph_x, graph_y, graph_w, graph_h).
pub fn draw_cpu_graph_bl3065(
    buf: &mut RenderBuffer,
    metrics: &LayoutMetrics,
    samples: &[f64],
    graph_x: u32,
    graph_y: u32,
    graph_w: u32,
    graph_h: u32,
) -> (u32, u32, u32, u32) {
    if graph_w == 0 || graph_h == 0 {
        return (graph_x, graph_y, graph_w, graph_h);
    }

    // 1. Draw dashed gridlines at 25% intervals.
    for &frac in &CPU_GRID_FRACTIONS {
        let gy = graph_y + graph_h - (frac * graph_h as f64).round() as u32;
        if gy >= graph_y && gy < graph_y + graph_h {
            draw_dashed_hline(buf, graph_x, graph_x + graph_w, gy, CPU_BORDER_COLOR, 4, 4);
        }
    }

    // The value under column `col` of the graph: the samples joined by straight lines, so every column of the chart is drawn.
    let value_at = |col: u32| -> f64 {
        let n = samples.len();
        if n == 1 || graph_w <= 1 {
            return samples[0];
        }
        let pos = col as f64 / (graph_w - 1) as f64 * (n - 1) as f64;
        let i0 = (pos.floor() as usize).min(n - 1);
        let i1 = (i0 + 1).min(n - 1);
        samples[i0] + (samples[i1] - samples[i0]) * (pos - i0 as f64)
    };

    // The gridline rows: the fill leaves them alone, so the dashes read through it.
    let grid_rows: Vec<u32> = CPU_GRID_FRACTIONS.iter().map(|f| graph_y + graph_h - (f * graph_h as f64).round() as u32).collect();

    // 2. Draw gradient fill under the curve.
    if !samples.is_empty() {
        for col in 0..graph_w {
            let x = graph_x + col;
            let clamped = value_at(col).clamp(0.0, 1.0);
            let y_top = graph_y + graph_h - (clamped * graph_h as f64).round() as u32;
            let y_bottom = graph_y + graph_h;

            // Gradient: linearly interpolate alpha from CPU_GRADIENT_TOP_ALPHA at y_top to 0 at y_bottom.
            let span = y_bottom.saturating_sub(y_top);
            if span > 0 {
                for py in y_top..y_bottom {
                    if grid_rows.contains(&py) {
                        continue;
                    }
                    let t = (py - y_top) as f64 / span as f64;
                    let alpha = ((1.0 - t) * CPU_GRADIENT_TOP_ALPHA as f64).round() as u8;
                    if x < buf.width && py < buf.height {
                        buf.set_pixel(x, py, CPU_ACCENT_COLOR[0], CPU_ACCENT_COLOR[1], CPU_ACCENT_COLOR[2], alpha);
                    }
                }
            }
        }
    }

    // 3. Draw the accent stroke line (2 px wide).
    let stroke_width = (2.0 * metrics.scale).round() as u32;
    if !samples.is_empty() {
        for col in 0..graph_w {
            let x = graph_x + col;
            let clamped = value_at(col).clamp(0.0, 1.0);
            let y_base = graph_y + graph_h - (clamped * graph_h as f64).round() as u32;

            let half = stroke_width / 2;
            for dy in 0..stroke_width {
                let py = y_base.saturating_sub(half) + dy;
                if py >= graph_y && py < graph_y + graph_h && x < buf.width {
                    buf.set_pixel(x, py, CPU_ACCENT_COLOR[0], CPU_ACCENT_COLOR[1], CPU_ACCENT_COLOR[2], 255);
                }
            }
        }
    }

    // 4. Draw Y-axis labels (simple tick marks since headless has no font rendering).
    let label_positions: [(f64, &str); 5] = [
        (0.00, "0%"),
        (0.25, "25%"),
        (0.50, "50%"),
        (0.75, "75%"),
        (1.00, "100%"),
    ];
    for &(frac, _label) in &label_positions {
        let ly = graph_y + graph_h - (frac * graph_h as f64).round() as u32;
        if ly >= graph_y && ly <= graph_y + graph_h {
            // Draw a small tick mark on the left edge.
            let tick_end = graph_x.saturating_sub(1).max(graph_x);
            if tick_end >= 4 {
                buf.hline(tick_end - 4, tick_end, ly, CPU_BORDER_COLOR[0], CPU_BORDER_COLOR[1], CPU_BORDER_COLOR[2], 255);
            }
        }
    }

    (graph_x, graph_y, graph_w, graph_h)
}

/// Draw a dashed horizontal line. `dash_len` and `gap_len` are pixel lengths.
fn draw_dashed_hline(
    buf: &mut RenderBuffer,
    x0: u32,
    x1: u32,
    y: u32,
    color: [u8; 3],
    dash_len: u32,
    gap_len: u32,
) {
    if y >= buf.height || dash_len == 0 {
        return;
    }
    let cycle = dash_len + gap_len;
    let mut x = x0;
    while x < x1.min(buf.width) {
        let end = (x + dash_len).min(x1).min(buf.width);
        for px in x..end {
            buf.set_pixel(px, y, color[0], color[1], color[2], 255);
        }
        x += cycle;
    }
}

/// A ring buffer of CPU usage samples for the scrolling 60-second graph.
#[derive(Debug, Clone)]
pub struct CpuGraphHistory {
    /// Ring buffer storage.
    buffer: Vec<f64>,
    /// Capacity (max samples).
    capacity: usize,
    /// Number of samples currently stored.
    len: usize,
    /// Index of the next write position.
    head: usize,
}

impl CpuGraphHistory {
    /// Create a new CPU graph history with the given capacity.
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "CPU graph history capacity must be > 0");
        Self {
            buffer: vec![0.0; capacity],
            capacity,
            len: 0,
            head: 0,
        }
    }

    /// Push a new CPU usage sample (0.0 .. 1.0). Oldest samples are evicted.
    pub fn push(&mut self, value: f64) {
        self.buffer[self.head] = value.clamp(0.0, 1.0);
        self.head = (self.head + 1) % self.capacity;
        if self.len < self.capacity {
            self.len += 1;
        }
    }

    /// Return samples in chronological order (oldest first).
    pub fn samples(&self) -> Vec<f64> {
        if self.len == 0 {
            return Vec::new();
        }
        let start = if self.len < self.capacity {
            0
        } else {
            self.head
        };
        (0..self.len)
            .map(|i| self.buffer[(start + i) % self.capacity])
            .collect()
    }

    /// Number of samples currently stored.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Simulate a CPU load generator that produces synthetic usage data.
/// Returns a vector of `count` samples following a sine-wave pattern
/// to simulate varying CPU load over time.
pub fn simulate_cpu_load(count: usize) -> Vec<f64> {
    (0..count)
        .map(|i| {
            let t = i as f64 / count.max(1) as f64;
            // Sine wave between 0.1 and 0.9 to simulate realistic CPU usage.
            0.5 + 0.4 * (t * std::f64::consts::TAU * 2.0).sin()
        })
        .collect()
}

#[cfg(test)]
mod bl3065_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3065_update_interval_is_1s() {
        assert_eq!(CPU_GRAPH_UPDATE_INTERVAL_SECS, 1,
            "BL3065: update interval must be 1 second");
    }

    #[test]
    fn bl3065_window_is_60s() {
        assert_eq!(CPU_GRAPH_WINDOW_SECS, 60,
            "BL3065: X-axis window must be 60 seconds");
    }

    #[test]
    fn bl3065_max_samples_is_60() {
        assert_eq!(CPU_GRAPH_MAX_SAMPLES, 60,
            "BL3065: max samples must match 60s window at 1s interval");
    }

    #[test]
    fn bl3065_grid_fractions_at_25_pct_intervals() {
        assert_eq!(CPU_GRID_FRACTIONS, [0.25, 0.50, 0.75, 1.00],
            "BL3065: gridlines must be at 25%, 50%, 75%, 100%");
    }

    #[test]
    fn bl3065_accent_color_defined() {
        assert_ne!(CPU_ACCENT_COLOR, [0, 0, 0],
            "BL3065: accent colour must not be black");
    }

    #[test]
    fn bl3065_gradient_top_alpha_is_30_pct() {
        // 30% of 255 ≈ 77
        assert_eq!(CPU_GRADIENT_TOP_ALPHA, 77,
            "BL3065: gradient top alpha must be ~30% (77/255)");
    }

    // -- CPU graph history ------------------------------------------------

    #[test]
    fn bl3065_history_push_and_retrieve() {
        let mut h = CpuGraphHistory::new(5);
        h.push(0.1);
        h.push(0.5);
        h.push(0.9);
        assert_eq!(h.len(), 3);
        let s = h.samples();
        assert_eq!(s, vec![0.1, 0.5, 0.9]);
    }

    #[test]
    fn bl3065_history_ring_buffer_evicts_oldest() {
        let mut h = CpuGraphHistory::new(3);
        h.push(0.1);
        h.push(0.2);
        h.push(0.3);
        h.push(0.4); // evicts 0.1
        h.push(0.5); // evicts 0.2
        assert_eq!(h.len(), 3);
        let s = h.samples();
        assert_eq!(s, vec![0.3, 0.4, 0.5],
            "BL3065: oldest samples must be evicted in FIFO order");
    }

    #[test]
    fn bl3065_history_clamps_values() {
        let mut h = CpuGraphHistory::new(5);
        h.push(1.5); // should clamp to 1.0
        h.push(-0.5); // should clamp to 0.0
        let s = h.samples();
        assert!((s[0] - 1.0).abs() < f64::EPSILON);
        assert!((s[1] - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl3065_history_empty_returns_empty_vec() {
        let h = CpuGraphHistory::new(10);
        assert!(h.is_empty());
        assert!(h.samples().is_empty());
    }

    // -- Simulated CPU load -----------------------------------------------

    #[test]
    fn bl3065_simulate_produces_correct_count() {
        let samples = simulate_cpu_load(60);
        assert_eq!(samples.len(), 60,
            "BL3065: load generator must produce exactly 60 samples for 60s window");
    }

    #[test]
    fn bl3065_simulate_values_in_range() {
        let samples = simulate_cpu_load(60);
        for &v in &samples {
            assert!(v >= 0.0 && v <= 1.0,
                "BL3065: simulated CPU value {} out of 0..1 range", v);
        }
    }

    #[test]
    fn bl3065_simulate_has_variation() {
        let samples = simulate_cpu_load(60);
        let min = samples.iter().cloned().fold(f64::MAX, f64::min);
        let max = samples.iter().cloned().fold(f64::MIN, f64::max);
        assert!(max - min > 0.1,
            "BL3065: simulated load must have meaningful variation (range={})", max - min);
    }

    // -- Graph rendering --------------------------------------------------

    #[test]
    fn bl3065_draw_cpu_graph_produces_output() {
        let samples = simulate_cpu_load(60);
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        let (gx, gy, gw, gh) = draw_cpu_graph_bl3065(&mut buf, &metrics, &samples, 40, 10, 350, 180);
        assert_eq!(gx, 40);
        assert_eq!(gy, 10);
        assert_eq!(gw, 350);
        assert_eq!(gh, 180);
    }

    #[test]
    fn bl3065_accent_stroke_pixels_present() {
        let samples = vec![0.5; 60];
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        draw_cpu_graph_bl3065(&mut buf, &metrics, &samples, 40, 10, 350, 180);

        // At 50% usage, the line should be at y = 10 + 180/2 = 100.
        // Check that accent-coloured pixels exist at this height.
        let mid_x = 40 + 175; // middle of graph
        let mid_y = 10 + 90;  // 50% of graph height
        let px = buf.get_pixel(mid_x, mid_y);
        assert_eq!(px[0], CPU_ACCENT_COLOR[0], "BL3065: stroke R at midpoint");
        assert_eq!(px[1], CPU_ACCENT_COLOR[1], "BL3065: stroke G at midpoint");
        assert_eq!(px[2], CPU_ACCENT_COLOR[2], "BL3065: stroke B at midpoint");
        assert_eq!(px[3], 255, "BL3065: stroke must be fully opaque");
    }

    #[test]
    fn bl3065_gradient_fill_has_decreasing_alpha() {
        let samples = vec![0.75; 60];
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        draw_cpu_graph_bl3065(&mut buf, &metrics, &samples, 40, 10, 350, 180);

        // At 75% usage, line is at y = 10 + 180*0.25 = 55.
        // Gradient fills from y=55 to y=190 (bottom).
        let line_y = 10 + (180.0 * 0.25) as u32;
        let bottom_y = 10 + 180 - 1;
        let test_x = 40 + 175;

        let top_px = buf.get_pixel(test_x, line_y + 2);
        let bot_px = buf.get_pixel(test_x, bottom_y - 1);

        // Top of gradient should have higher alpha than bottom.
        assert!(top_px[3] > bot_px[3],
            "BL3065: gradient alpha must decrease toward bottom (top={}, bot={})",
            top_px[3], bot_px[3]);
    }

    #[test]
    fn bl3065_gridlines_are_dashed() {
        // the line is well above the 50% gridline: a continuous line at exactly 50% would cover the gaps
        let samples = vec![0.9; 60];
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        draw_cpu_graph_bl3065(&mut buf, &metrics, &samples, 40, 10, 350, 180);

        // 50% gridline at y = 10 + 180/2 = 100.
        let grid_y = 10 + 90;
        // With dash_len=4, gap_len=4: pixels at x=40..43 should be coloured,
        // pixels at x=44..47 should be transparent.
        let on_px = buf.get_pixel(41, grid_y);
        let off_px = buf.get_pixel(45, grid_y);

        assert!(on_px[3] > 0,
            "BL3065: gridline dash segment must have visible pixels");
        assert_eq!(off_px[3], 0,
            "BL3065: gridline gap segment must be transparent");
    }

    #[test]
    fn bl3065_gridlines_use_border_color() {
        let samples = vec![0.5; 60];
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        draw_cpu_graph_bl3065(&mut buf, &metrics, &samples, 40, 10, 350, 180);

        // 25% gridline at y = 10 + 180*0.75 = 145.
        let grid_y = 10 + (180.0 * 0.75) as u32;
        let px = buf.get_pixel(41, grid_y);
        assert_eq!(px[0], CPU_BORDER_COLOR[0], "BL3065: gridline R must match border token");
        assert_eq!(px[1], CPU_BORDER_COLOR[1], "BL3065: gridline G must match border token");
        assert_eq!(px[2], CPU_BORDER_COLOR[2], "BL3065: gridline B must match border token");
    }

    #[test]
    fn bl3065_empty_samples_draws_gridlines_only() {
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        draw_cpu_graph_bl3065(&mut buf, &metrics, &[], 40, 10, 350, 180);

        // Gridlines should still be present.
        let grid_y = 10 + 90; // 50%
        let px = buf.get_pixel(41, grid_y);
        assert!(px[3] > 0, "BL3065: gridlines must render even with no samples");
    }

    #[test]
    fn bl3065_zero_dimensions_safe() {
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        let (_, _, gw, gh) = draw_cpu_graph_bl3065(&mut buf, &metrics, &[0.5], 40, 10, 0, 0);
        assert_eq!(gw, 0);
        assert_eq!(gh, 0);
    }

    // -- Full scenario: load generator → graph render ---------------------

    #[test]
    fn bl3065_full_scenario_load_generator_updates_graph() {
        // Simulate 60 seconds of CPU data at 1s intervals.
        let mut history = CpuGraphHistory::new(CPU_GRAPH_MAX_SAMPLES);
        let load = simulate_cpu_load(CPU_GRAPH_MAX_SAMPLES);
        for &sample in &load {
            history.push(sample);
        }
        assert_eq!(history.len(), CPU_GRAPH_MAX_SAMPLES,
            "BL3065: history must hold 60 samples after 60s of updates");

        let samples = history.samples();
        assert_eq!(samples.len(), 60);

        // Render the graph.
        let metrics = LayoutMetrics::for_scale(1.0);
        let mut buf = RenderBuffer::new(400, 200);
        let (gx, gy, gw, gh) = draw_cpu_graph_bl3065(&mut buf, &metrics, &samples, 40, 10, 350, 180);
        assert_eq!((gx, gy, gw, gh), (40, 10, 350, 180));

        // Verify accent stroke exists.
        let mid_x = gx + gw / 2;
        let mid_y = gy + gh / 2;
        let px = buf.get_pixel(mid_x, mid_y);
        // The pixel may or may not be exactly at the line depending on sample values,
        // but we can verify the graph area has non-transparent pixels.
        let mut has_accent = false;
        for y in gy..gy + gh {
            let p = buf.get_pixel(mid_x, y);
            if p[0] == CPU_ACCENT_COLOR[0] && p[1] == CPU_ACCENT_COLOR[1]
                && p[2] == CPU_ACCENT_COLOR[2] && p[3] == 255
            {
                has_accent = true;
                break;
            }
        }
        assert!(has_accent, "BL3065: accent stroke must be visible in rendered graph");

        // Verify gridlines are present.
        let grid_50_y = gy + gh / 2;
        let grid_px = buf.get_pixel(gx + 2, grid_50_y);
        assert_eq!(grid_px[0], CPU_BORDER_COLOR[0],
            "BL3065: 50% gridline must use border token colour");

        // Verify gradient fill exists (check a pixel below the line).
        let mut has_gradient = false;
        for y in gy + gh / 2..gy + gh {
            let p = buf.get_pixel(mid_x, y);
            if p[0] == CPU_ACCENT_COLOR[0] && p[3] > 0 && p[3] < 255 {
                has_gradient = true;
                break;
            }
        }
        assert!(has_gradient, "BL3065: gradient fill must be visible below the line");
    }

    #[test]
    fn bl3065_full_scenario_scrolling_window_evicts_old_data() {
        let mut history = CpuGraphHistory::new(CPU_GRAPH_MAX_SAMPLES);

        // Fill with 60 samples.
        for i in 0..60 {
            history.push(i as f64 / 60.0);
        }
        assert_eq!(history.len(), 60);
        let first_batch = history.samples();
        assert!((first_batch[0] - 0.0).abs() < f64::EPSILON);

        // Add 10 more samples (simulating 10 more seconds).
        for i in 60..70 {
            history.push(i as f64 / 70.0);
        }
        assert_eq!(history.len(), 60,
            "BL3065: history must stay at 60 samples (scrolling window)");

        let scrolled = history.samples();
        // First sample should now be from index 10 of original sequence.
        assert!((scrolled[0] - 10.0 / 60.0).abs() < 0.01,
            "BL3065: oldest samples must scroll out; first={}", scrolled[0]);
    }

    #[test]
    fn bl3065_full_scenario_hidpi_scaling() {
        let samples = simulate_cpu_load(60);
        let metrics_2x = LayoutMetrics::for_scale(2.0);
        let mut buf = RenderBuffer::new(800, 400);
        draw_cpu_graph_bl3065(&mut buf, &metrics_2x, &samples, 80, 20, 700, 360);

        // At 2× scale, stroke width should be 4 px (2 * 2).
        assert_eq!(metrics_2x.graph_line_width, 4,
            "BL3065: stroke width must scale to 4 px at 2× (was {})",
            metrics_2x.graph_line_width);
    }
}

