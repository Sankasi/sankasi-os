//! The System Monitor window's model (docs/design/system-monitor.md): the processes with their CPU share and energy, the 60 s histories
//! of the four graphs, the search and the sort, the selection and the End/Kill confirmation. No drawing here; `ui.rs` paints it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::energy::{EnergyLedger, EnergySource};
use crate::source::ProcSource;
use sankasi_end_process::{InitialAction, PostTermState};
use crate::{compute_process_cpu_percent, GraphHistory, NetSample, ProcessClass, ProcessInfo, ProcessSignal, SystemStats};

/// BL3263: the graphs keep 60 samples at 1 Hz.
pub const HISTORY_SECS: usize = 60;
/// How many consumers get the leaf (BL3264).
pub const TOP_CONSUMERS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Processes,
    Performance,
    Energy,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Processes, Tab::Performance, Tab::Energy];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Processes => "Processes",
            Tab::Performance => "Performance",
            Tab::Energy => "Energy",
        }
    }

    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Col {
    Name,
    Pid,
    Cpu,
    Memory,
    Energy,
}

impl Col {
    pub const ALL: [Col; 5] = [Col::Name, Col::Pid, Col::Cpu, Col::Memory, Col::Energy];

    pub fn label(self) -> &'static str {
        match self {
            Col::Name => "Name",
            Col::Pid => "PID",
            Col::Cpu => "CPU %",
            Col::Memory => "Memory",
            // BL9866 (pc5audit/monitor-power-units): µW measures power, and the column reports the
            // machine's instantaneous draw shared per process — the heading says Power, not Energy.
            Col::Energy => "Power (\u{b5}W)",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Col::Name => "name",
            Col::Pid => "pid",
            Col::Cpu => "cpu",
            Col::Memory => "mem",
            Col::Energy => "energy",
        }
    }

    pub fn from_id(id: &str) -> Option<Col> {
        Col::ALL.into_iter().find(|c| c.id() == id)
    }
}

/// One line of the process table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub pid: u32,
    pub name: String,
    /// share of the whole machine, in percent
    pub cpu_pct: f64,
    pub rss_bytes: u64,
    /// None: this machine cannot say (shown as an em dash)
    pub energy_uw: Option<u64>,
    /// one of the top three consumers (leaf)
    pub top_energy: bool,
    pub uid: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kill {
    /// SIGTERM
    End,
    /// SIGKILL
    Force,
}

/// The End / Kill confirmation that is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirm {
    pub kind: Kill,
    pub pid: u32,
    pub name: String,
    pub class: ProcessClass,
    /// BL2679: what the End Process protocol says to do first for this process (sankasi-end-process)
    pub action: InitialAction,
}

impl Confirm {
    pub fn title(&self) -> &'static str {
        match self.kind {
            Kill::End => "End process",
            Kill::Force => "Kill process",
        }
    }

    pub fn confirm_label(&self) -> &'static str {
        match self.kind {
            Kill::End => "End Process",
            Kill::Force => "Kill",
        }
    }

    /// The body: names the process and its PID. A process that matters to the session (BL2173) says what ending it costs.
    pub fn body(&self) -> String {
        match self.kind {
            Kill::Force => format!("Force-kill '{}' ({})? This cannot be undone.", self.name, self.pid),
            // BL2679: a critical process names what ending it costs; another user's process says polkit will ask
            Kill::End => match &self.action {
                InitialAction::SendSigterm => sankasi_end_process::ConfirmDialog::new(self.name.clone(), self.pid).body_text(),
                InitialAction::ShowCriticalWarning { process_name, consequence } => {
                    format!("'{}' ({}) is critical: {} End it anyway?", process_name, self.pid, consequence)
                }
                InitialAction::RequestPolkitAuth { .. } => {
                    format!("End process '{}' ({})? It belongs to another user, so you will be asked to authorise it.", self.name, self.pid)
                }
            },
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct MemSample {
    pub used: f64,
    pub cached: f64,
    pub free: f64,
}

pub struct Monitor {
    src: Box<dyn ProcSource>,
    energy: Box<dyn EnergySource>,
    prev_procs: Vec<ProcessInfo>,
    prev_stats: Option<SystemStats>,
    pub rows: Vec<Row>,
    pub tab: Tab,
    /// the search that filters the table (already debounced)
    pub query: String,
    pub sort: Col,
    pub ascending: bool,
    pub selected: Option<u32>,
    pub cpu: GraphHistory<f64>,
    pub mem: GraphHistory<MemSample>,
    /// disk bytes per second (read + write)
    pub disk: GraphHistory<f64>,
    pub net: GraphHistory<NetSample>,
    pub last_stats: Option<SystemStats>,
    pub ledger: EnergyLedger,
    pub energy_known: bool,
    pub confirm: Option<Confirm>,
    /// the last signal's failure, for the status line
    pub error: Option<String>,
    pub total_seconds: f64,
    /// BL2679: the monitor's clock (ms), set by the window each frame; the End Process timer reads it
    pub clock_ms: u64,
    /// BL2679: processes that were sent SIGTERM and when (ms on `clock_ms`); Force Quit is offered for them after the timeout
    pub term_sent: Vec<(u32, u64)>,
}

impl Monitor {
    pub fn new(src: Box<dyn ProcSource>, energy: Box<dyn EnergySource>) -> Self {
        Self {
            src,
            energy,
            prev_procs: Vec::new(),
            prev_stats: None,
            rows: Vec::new(),
            tab: Tab::Processes,
            query: String::new(),
            sort: Col::Cpu,
            ascending: false,
            selected: None,
            cpu: GraphHistory::new(HISTORY_SECS),
            mem: GraphHistory::new(HISTORY_SECS),
            disk: GraphHistory::new(HISTORY_SECS),
            net: GraphHistory::new(HISTORY_SECS),
            last_stats: None,
            ledger: EnergyLedger::default(),
            energy_known: false,
            confirm: None,
            error: None,
            total_seconds: 0.0,
            clock_ms: 0,
            term_sent: Vec::new(),
        }
    }

    /// Read the machine once; `dt` is the seconds since the last read (1.0 at the 1 Hz of the graphs).
    pub fn tick(&mut self, dt: f64) {
        let procs = self.src.processes();
        let stats = self.src.system_stats().ok();
        self.total_seconds += dt;
        let total_delta = match (&self.prev_stats, &stats) {
            (Some(p), Some(c)) => c.cpu_total_ticks.saturating_sub(p.cpu_total_ticks),
            _ => 0,
        };
        let shares = compute_process_cpu_percent(&self.prev_procs, &procs, total_delta);
        let draw = self.energy.power_uw();
        self.energy_known = draw.is_some();
        let cpu_sum: f64 = shares.values().sum();
        let mut rows: Vec<Row> = procs
            .iter()
            .map(|p| {
                let share = shares.get(&p.pid).copied().unwrap_or(0.0);
                let energy_uw = draw.map(|w| if cpu_sum > 0.0 { (w as f64 * share / cpu_sum).round() as u64 } else { 0 });
                Row { pid: p.pid, name: p.name.clone(), cpu_pct: share * 100.0, rss_bytes: p.rss_bytes, energy_uw, top_energy: false, uid: p.uid }
            })
            .collect();
        if draw.is_some() {
            for r in &rows {
                if let Some(uw) = r.energy_uw {
                    self.ledger.add(&r.name, uw, dt);
                }
            }
            let mut order: Vec<usize> = (0..rows.len()).filter(|i| rows[*i].energy_uw.unwrap_or(0) > 0).collect();
            order.sort_by(|a, b| rows[*b].energy_uw.cmp(&rows[*a].energy_uw).then(rows[*a].pid.cmp(&rows[*b].pid)));
            for i in order.into_iter().take(TOP_CONSUMERS) {
                rows[i].top_energy = true;
            }
        }
        self.rows = rows;
        // BL2679: a process that has gone is done with its End Process timer
        let alive: Vec<u32> = self.rows.iter().map(|r| r.pid).collect();
        self.term_sent.retain(|(p, _)| alive.contains(p));
        self.prev_procs = procs;
        if let Some(cur) = stats {
            if let Some(prev) = &self.prev_stats {
                self.cpu.push(SystemStats::cpu_fraction(prev, &cur));
                let secs = dt.max(0.001);
                let disk = (cur.disk_read_bytes.saturating_sub(prev.disk_read_bytes) + cur.disk_write_bytes.saturating_sub(prev.disk_write_bytes)) as f64 / secs;
                self.disk.push(disk);
                self.net.push(NetSample {
                    upload_kbps: cur.net_tx_bytes.saturating_sub(prev.net_tx_bytes) as f64 / 1024.0 / secs,
                    download_kbps: cur.net_rx_bytes.saturating_sub(prev.net_rx_bytes) as f64 / 1024.0 / secs,
                });
            }
            let total = cur.mem_total_bytes.max(1) as f64;
            let free = cur.mem_available_bytes as f64;
            let cached = (cur.mem_cached_bytes as f64).min(total - free).max(0.0);
            self.mem.push(MemSample { used: (total - free - cached).max(0.0) / total, cached: cached / total, free: free / total });
            self.prev_stats = Some(cur.clone());
            self.last_stats = Some(cur);
        }
        if let Some(pid) = self.selected {
            if !self.rows.iter().any(|r| r.pid == pid) {
                self.selected = None;
            }
        }
    }

    /// The table: the search applied and the sort.
    pub fn visible(&self) -> Vec<&Row> {
        let q = self.query.to_lowercase();
        let mut v: Vec<&Row> = self.rows.iter().filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q) || r.pid.to_string().contains(&q)).collect();
        v.sort_by(|a, b| {
            let ord = match self.sort {
                Col::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                Col::Pid => a.pid.cmp(&b.pid),
                Col::Cpu => a.cpu_pct.partial_cmp(&b.cpu_pct).unwrap_or(std::cmp::Ordering::Equal),
                Col::Memory => a.rss_bytes.cmp(&b.rss_bytes),
                Col::Energy => a.energy_uw.cmp(&b.energy_uw),
            };
            let ord = if self.ascending { ord } else { ord.reverse() };
            ord.then(a.pid.cmp(&b.pid))
        });
        v
    }

    /// Header click: the same column flips the direction, another starts with its natural one (Name and PID up, the figures down).
    pub fn sort_by(&mut self, col: Col) {
        if self.sort == col {
            self.ascending = !self.ascending;
        } else {
            self.sort = col;
            self.ascending = matches!(col, Col::Name | Col::Pid);
        }
    }

    pub fn select(&mut self, pid: Option<u32>) {
        self.selected = pid;
    }

    pub fn selected_row(&self) -> Option<&Row> {
        let pid = self.selected?;
        self.rows.iter().find(|r| r.pid == pid)
    }

    /// Move the selection by `delta` rows of the visible table (the first or last when nothing is selected).
    pub fn move_selection(&mut self, delta: i32) {
        let v = self.visible();
        if v.is_empty() {
            return;
        }
        let at = self.selected.and_then(|p| v.iter().position(|r| r.pid == p));
        let next = match at {
            Some(i) => (i as i32 + delta).clamp(0, v.len() as i32 - 1) as usize,
            None => if delta >= 0 { 0 } else { v.len() - 1 },
        };
        self.selected = Some(v[next].pid);
    }

    /// Open the confirmation for the selected process.
    pub fn ask(&mut self, kind: Kill) -> bool {
        let Some(row) = self.selected_row() else { return false };
        let class = ProcessClass::classify(row.pid, &row.name, self.src.own_uid(), Some(row.uid));
        // BL2679: the protocol's own classification decides what happens first (warn, ask polkit, or just signal)
        let own = self.src.own_uid().unwrap_or(row.uid);
        let action = sankasi_end_process::initial_action(&sankasi_end_process::classify_process(row.pid, &row.name, row.uid, own));
        self.confirm = Some(Confirm { kind, pid: row.pid, name: row.name.clone(), class, action });
        true
    }

    /// The confirmed signal goes out; the dialog closes.
    pub fn confirm_yes(&mut self) -> Result<(), String> {
        let Some(c) = self.confirm.take() else { return Ok(()) };
        let sig = match c.kind {
            Kill::End => ProcessSignal::Kill,
            Kill::Force => ProcessSignal::ForceKill,
        };
        // BL2679: another user's process goes through polkit
        let r = match &c.action {
            InitialAction::RequestPolkitAuth { .. } => self.src.signal_authorised(c.pid, sig),
            _ => self.src.signal(c.pid, sig),
        };
        self.error = r.clone().err();
        // BL2679: SIGTERM is out: from now Force Quit is offered if the process is still there after the timeout
        if r.is_ok() && c.kind == Kill::End {
            self.term_sent.retain(|(p, _)| *p != c.pid);
            self.term_sent.push((c.pid, self.clock_ms));
        }
        r
    }

    /// BL2679: where the End Process protocol is for `pid` (None: no SIGTERM was sent to it).
    pub fn end_state(&self, pid: u32) -> Option<PostTermState> {
        let (_, at) = *self.term_sent.iter().find(|(p, _)| *p == pid)?;
        let alive = self.rows.iter().any(|r| r.pid == pid);
        Some(sankasi_end_process::post_term_state(self.clock_ms.saturating_sub(at) / 1000, alive))
    }

    /// BL2679: whether the End Process button is a Force Quit now: SIGTERM went to the selected process, it is still there, and the timeout passed.
    pub fn force_quit_offered(&self) -> bool {
        self.selected.and_then(|pid| self.end_state(pid)).is_some_and(|s| sankasi_end_process::force_quit_available(&s))
    }

    /// BL2679: milliseconds until a process that was sent SIGTERM may be force-quit (None: none is waiting).
    pub fn force_quit_wake_ms(&self) -> Option<u64> {
        self.term_sent.iter().filter(|(p, _)| self.rows.iter().any(|r| r.pid == *p)).filter_map(|(_, at)| {
            let due = at + sankasi_end_process::FORCE_QUIT_TIMEOUT_SECS * 1000;
            (self.clock_ms < due).then(|| due - self.clock_ms)
        }).min()
    }

    pub fn confirm_no(&mut self) {
        self.confirm = None;
    }

    /// BL2679: whether Force Quit (SIGKILL) should be offered for a process that
    /// received SIGTERM at `term_sent_ms` and is still alive at `now_ms`. Returns
    /// true only after [`sankasi_end_process::FORCE_QUIT_TIMEOUT_SECS`] have elapsed.
    pub fn force_quit_available(term_sent_ms: u64, now_ms: u64, still_alive: bool) -> bool {
        let elapsed_secs = now_ms.saturating_sub(term_sent_ms) / 1000;
        sankasi_end_process::force_quit_available(&sankasi_end_process::post_term_state(elapsed_secs, still_alive))
    }
}

#[cfg(test)]
mod bl2679_tests {
    use super::*;

    #[test]
    fn bl2679_normal_process_gets_sigterm_first() {
        let class = sankasi_end_process::classify_process(12345, "firefox", 1000, 1000);
        assert_eq!(class, sankasi_end_process::ProcessClass::Normal);
        assert_eq!(
            sankasi_end_process::initial_action(&class),
            sankasi_end_process::InitialAction::SendSigterm,
            "BL2679: normal process must get SIGTERM first"
        );
    }

    #[test]
    fn bl2679_force_quit_unavailable_before_timeout() {
        // SIGTERM sent at t=0, checked at t=2s — not yet available
        assert!(
            !Monitor::force_quit_available(0, 2000, true),
            "BL2679: Force Quit must not be available before 3s timeout"
        );
        assert!(
            !Monitor::force_quit_available(0, 2999, true),
            "BL2679: Force Quit must not be available at 2999ms"
        );
    }

    #[test]
    fn bl2679_force_quit_available_after_timeout_for_persistent_process() {
        // SIGTERM sent at t=0, checked at t=3s, process still alive
        assert!(
            Monitor::force_quit_available(0, 3000, true),
            "BL2679: Force Quit must be available after 3s for persistent process"
        );
        assert!(
            Monitor::force_quit_available(0, 5000, true),
            "BL2679: Force Quit must remain available after 5s"
        );
    }

    #[test]
    fn bl2679_force_quit_not_offered_if_process_exited() {
        // Process exited before timeout — no Force Quit needed
        assert!(
            !Monitor::force_quit_available(0, 5000, false),
            "BL2679: Force Quit must not be offered if process already exited"
        );
    }

    #[test]
    fn bl2679_critical_processes_show_elevated_warning() {
        let compositor = sankasi_end_process::classify_process(500, "sankasi-compositor", 1000, 1000);
        match &compositor {
            sankasi_end_process::ProcessClass::Critical { name, consequence } => {
                assert_eq!(name, "sankasi-compositor");
                assert!(
                    consequence.contains("rendering") || consequence.contains("window"),
                    "BL2679: compositor consequence must name impact, got: {}",
                    consequence
                );
            }
            other => panic!("BL2679: compositor must be critical, got {:?}", other),
        }

        let pid1 = sankasi_end_process::classify_process(1, "bash", 0, 1000);
        assert!(
            matches!(pid1, sankasi_end_process::ProcessClass::Critical { .. }),
            "BL2679: PID 1 must be critical"
        );

        let session = sankasi_end_process::classify_process(600, "sankasi-session", 1000, 1000);
        assert!(
            matches!(session, sankasi_end_process::ProcessClass::Critical { .. }),
            "BL2679: session manager must be critical"
        );
    }

    #[test]
    fn bl2679_other_user_process_requires_polkit() {
        let class = sankasi_end_process::classify_process(9999, "some-app", 0, 1000);
        match &class {
            sankasi_end_process::ProcessClass::OtherUser { owner_uid } => {
                assert_eq!(*owner_uid, 0, "BL2679: root-owned process");
            }
            other => panic!("BL2679: other-user process must be classified as such, got {:?}", other),
        }
        assert_eq!(
            sankasi_end_process::initial_action(&class),
            sankasi_end_process::InitialAction::RequestPolkitAuth { owner_uid: 0 },
            "BL2679: other-user process must request polkit authorisation"
        );
    }

    #[test]
    fn bl2679_confirm_dialog_width_is_320px() {
        assert_eq!(
            sankasi_end_process::CONFIRM_DIALOG_WIDTH_PX, 320,
            "BL2679: confirmation dialog must be 320 px wide per design decision"
        );
    }

    #[test]
    fn bl2679_force_quit_timeout_is_3_seconds() {
        assert_eq!(
            sankasi_end_process::FORCE_QUIT_TIMEOUT_SECS, 3,
            "BL2679: Force Quit must become available after exactly 3 seconds"
        );
    }
}
