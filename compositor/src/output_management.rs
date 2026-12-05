//! BL319: wlr-output-management-v1 server implementation.
//! BL416: wired Apply handler persists scale/mode changes to desktop.json,
//!        triggering the existing live-apply + 15s revert path in main.rs.
//!
//! Exposes the current output configuration as heads/modes and accepts
//! configuration changes (mode, scale, position) from Settings or other
//! privileged clients. The compositor advertises one head per output with
//! all supported scales as modes, and applies validated configurations
//! atomically via OutputConfig updates.
//!
//! Security: only trusted clients may bind this global (same filter as
//! layer shell). Untrusted clients receive no head events.

#![cfg(feature = "wayland")]

use smithay::reexports::wayland_server::{
    backend::GlobalId, protocol::wl_output, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::info;

// BL416: thread-local queue for pending output config applies.
// Dispatch::request is a static method (no &self), so we cannot call
// methods on OutputManagementState directly. A thread-local RefCell
// lets the Apply handler push configs that main.rs drains each frame.
thread_local! {
    static PENDING_APPLIES: RefCell<Vec<PendingApply>> = RefCell::new(Vec::new());
}
use wayland_protocols_wlr::output_management::v1::server::{
    zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};

/// A physical output advertised through the management protocol.
#[derive(Debug, Clone, PartialEq)]
pub struct HeadData {
    pub name: String,
    pub size: (u32, u32),
    pub refresh_hz: u32,
    pub scale: f64,
    pub position: (i32, i32),
    pub transform: u32,
}

/// Pending configuration state for a single head within a configuration object.
/// Each field is wrapped in Arc<Mutex<…>> so that clones of PendingHeadConfig
/// (one stored in ConfigurationState.heads, one passed to data_init.init())
/// share the same mutable state. SetScale writes through one clone; Apply
/// reads through the other, and both see the same values.
#[derive(Debug, Clone)]
pub struct PendingHeadConfig {
    /// Requested mode index (into the head's mode list), if set.
    pub mode_index: std::sync::Arc<std::sync::Mutex<Option<usize>>>,
    /// Requested custom mode (width, height, refresh_mhz), if set.
    pub custom_mode: std::sync::Arc<std::sync::Mutex<Option<(i32, i32, i32)>>>,
    /// Requested position in global compositor space, if set.
    pub position: std::sync::Arc<std::sync::Mutex<Option<(i32, i32)>>>,
    /// Requested scale factor, if set.
    pub scale: std::sync::Arc<std::sync::Mutex<Option<f64>>>,
    mode: std::sync::Arc<std::sync::Mutex<Option<ZwlrOutputModeV1>>>,
    unsupported: std::sync::Arc<AtomicBool>,
}

impl PendingHeadConfig {
    fn new() -> Self {
        Self {
            mode_index: std::sync::Arc::new(std::sync::Mutex::new(None)),
            custom_mode: std::sync::Arc::new(std::sync::Mutex::new(None)),
            position: std::sync::Arc::new(std::sync::Mutex::new(None)),
            scale: std::sync::Arc::new(std::sync::Mutex::new(None)),
            mode: std::sync::Arc::new(std::sync::Mutex::new(None)),
            unsupported: std::sync::Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Per-configuration-object state tracking enabled/disabled heads and their settings.
/// `heads` uses Mutex because smithay's Dispatch gives &data, not &mut data,
/// but EnableHead must insert into the map and Apply must read from it.
/// Values are Arc<PendingHeadConfig> so the same instance is shared between
/// ConfigurationState.heads and the proxy user data created by data_init.init().
#[derive(Debug)]
pub struct ConfigurationState {
    /// Serial this configuration was created against.
    serial: u32,
    /// Heads that have been configured (enabled or disabled).
    /// Key: head ObjectId, Value: None = disabled, Some(config) = enabled with settings.
    /// PendingHeadConfig is Clone + Arc-internally, so the clone stored here and the
    /// clone passed to data_init.init() share the same Mutex fields.
    heads: std::sync::Mutex<std::collections::HashMap<wayland_server::backend::ObjectId, Option<PendingHeadConfig>>>,
    /// Whether apply or test has already been called.
    used: AtomicBool,
}

/// A validated output configuration change ready to be applied by main.rs.
/// Carries per-head mode, scale, and position changes extracted from a
/// successful wlr-output-management Apply request.
#[derive(Debug, Clone, Default)]
pub struct PendingApply {
    pub name: Option<String>,
    pub previous_settings: Option<crate::config::platform_files::DisplaySettingsSnapshot>,
    /// Requested scale factor for the primary output, if changed.
    pub scale: Option<f64>,
    /// Requested custom mode (width, height, refresh_mhz) for the primary output.
    pub custom_mode: Option<(i32, i32, i32)>,
    /// Requested position in global compositor space for the primary output.
    pub position: Option<(i32, i32)>,
    pub heads: Vec<HeadChange>,
    pub serial: u32,
    pub reply: Option<ZwlrOutputConfigurationV1>,
    pub acknowledged: std::sync::Arc<AtomicBool>,
}

/// A protocol head keeps its real connector identity independently of request order.
#[derive(Clone, Debug, PartialEq)]
pub struct ManagedHead {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: i32,
    pub scale: f64,
    pub position: (i32, i32),
    pub enabled: bool,
}
impl ManagedHead {
    pub fn new(cfg: &crate::state::OutputConfig, position: (i32, i32), enabled: bool) -> Self {
        Self { name: if cfg.name.is_empty() { "HEADLESS-1".into() } else { cfg.name.clone() },
            width: cfg.physical_size.0, height: cfg.physical_size.1,
            refresh_mhz: (cfg.refresh_hz.saturating_mul(1000)).min(i32::MAX as u32) as i32,
            scale: cfg.scale, position, enabled }
    }
}
#[derive(Clone, Debug)]
pub struct HeadChange {
    pub name: String,
    pub enabled: bool,
    pub position: Option<(i32, i32)>,
    pub scale: Option<f64>,
    pub custom_mode: Option<(i32, i32, i32)>,
}
struct Binding {
    manager: ZwlrOutputManagerV1,
    head: ZwlrOutputHeadV1,
    mode: ZwlrOutputModeV1,
    snapshot: ManagedHead,
}
pub trait OutputManagementHandler {
    fn output_management_state(&mut self) -> &mut OutputManagementState;
    fn output_management_allowed(&self, _client: &Client) -> bool { true }
}

impl PendingApply {
    /// Legacy targeted applies and the main loop share one completion token.
    pub fn succeeded(&self) {
        if !self.acknowledged.swap(true, Ordering::SeqCst) {
            if let Some(reply) = &self.reply { reply.succeeded(); }
        }
    }
    /// Validate the complete named transaction before moving any monitor or window.
    pub fn validate_positions(&self, state: &crate::state::CompositorState) -> Result<std::collections::BTreeMap<String, (i32, i32)>, String> {
        if self.heads.is_empty() { return Ok(Default::default()); }
        if self.heads.len() != state.outputs.len() { return Err("Display topology changed".into()); }
        let mut positions = std::collections::BTreeMap::new();
        for change in &self.heads {
            let output = state.outputs.iter().find(|o| ManagedHead::new(&o.config, o.position, o.active).name == change.name)
                .ok_or_else(|| format!("Unknown display {}", change.name))?;
            if change.enabled != output.active { return Err("Enabling/disabling this connector is not supported".into()); }
            let position = change.position.unwrap_or(output.position);
            if output.primary && position != output.position { return Err("The scan-out anchor must remain fixed; translate the layout relative to it".into()); }
            if !(-1_000_000..=1_000_000).contains(&position.0) || !(-1_000_000..=1_000_000).contains(&position.1) {
                return Err("Display position is outside the supported desktop".into());
            }
            if positions.insert(output.config.name.clone(), position).is_some() { return Err("Display configured twice".into()); }
        }
        Ok(positions)
    }
    pub fn apply_positions(&self, state: &mut crate::state::CompositorState) -> Result<Vec<String>, String> {
        Ok(state.apply_output_positions(&self.validate_positions(state)?))
    }
    pub fn named_changes(&self) -> Vec<PendingApply> {
        if self.heads.is_empty() { return vec![self.clone()]; }
        self.heads.iter().map(|h| PendingApply { name: Some(h.name.clone()), previous_settings: self.previous_settings.clone(),
            position: h.position, scale: h.scale, custom_mode: h.custom_mode.map(|(w,h,hz)| (w,h, if hz == 0 { self.custom_mode.map_or(60_000, |m| m.2) } else { hz })), ..Default::default() }).collect()
    }
}

/// Apply a validated batch by connector identity. Positions are logical pixels;
/// normalize the requested desktop to keep the primary at its required origin.
pub fn apply_pending(state: &mut crate::state::CompositorState, changes: &[PendingApply]) -> bool {
    let mut changed = false;
    let primary = state.primary_output().name.clone();
    let mut positions: std::collections::BTreeMap<_, _> = state.outputs.iter()
        .map(|o| (o.config.name.clone(), o.position)).collect();
    for change in changes {
        let name = change.name.as_deref().unwrap_or(&primary);
        let Some(output) = state.outputs.iter_mut().find(|o| o.active && o.config.name == name) else { continue };
        if let Some(scale) = change.scale {
            let scale = crate::output::scale::exact_scale(scale);
            if output.config.scale != scale { output.config.scale = scale; changed = true; }
        }
        if let Some((w, h, refresh)) = change.custom_mode {
            let size = (w.max(1) as u32, h.max(1) as u32);
            let hz = ((refresh as i64 + 500) / 1000).max(1) as u32;
            if output.config.physical_size != size || output.config.refresh_hz != hz {
                output.config.physical_size = size;
                output.config.refresh_hz = hz;
                changed = true;
            }
        }
        if let Some(position) = change.position { positions.insert(name.to_string(), position); }
    }
    let origin = positions.get(&primary).copied().unwrap_or((0, 0));
    for p in positions.values_mut() { p.0 = p.0.saturating_sub(origin.0); p.1 = p.1.saturating_sub(origin.1); }
    changed |= !state.apply_output_positions(&positions).is_empty();
    state.sync_legacy_output();
    // BL1629: a new refresh changes the frame duration; running transitions keep their physical speed.
    let now_ms = state.telemetry.ms(crate::windows::motion::now());
    state.rebase_motion_to_refresh(now_ms);
    for change in changes {
        if change.heads.is_empty() && change.reply.is_some() { change.succeeded(); }
    }
    changed
}

/// Start or update a preview using the original pre-apply snapshot and deadline.
pub fn apply_preview(state: &mut crate::state::CompositorState, changes: &[PendingApply],
                     pending: &mut Option<crate::config::platform_files::PendingDisplayChange>) -> bool {
    if changes.is_empty() { return false; }
    let mut previous = crate::config::platform_files::PendingDisplayChange::for_state(
        state, crate::config::platform_files::DISPLAY_CHANGE_TIMEOUT_SECS);
    previous.managed = true;
    previous.previous_settings = changes.iter().find_map(|a| a.previous_settings.clone());
    // The client can press Keep immediately after receiving succeeded, before
    // the main loop drains this request. Compare with the pre-acknowledgement
    // token, never one read after the user already confirmed.
    if let Some(settings) = &previous.previous_settings {
        previous.confirmation_token = settings.previous.get("display_confirmed_at").and_then(|n| n.as_u64());
    }
    let changed = apply_pending(state, changes);
    let rolled_back = pending.as_ref().is_some_and(|p| p.previous_settings.as_ref().is_some_and(|settings| {
        std::fs::read(&settings.path).ok().and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|current| ["output_positions", "primary_output", "mirrored_outputs", "output_modes", "output_scales", "output_refresh", "display_width", "display_height", "display_refresh_hz", "display_scale", "display_looks_like", "output_looks_like"].iter().all(|key| current.get(*key) == settings.previous.get(*key)))
    }) && p.previous_outputs.len() == state.outputs.len() &&
        p.previous_outputs.iter().zip(&state.outputs).all(|(a,b)| a.config.name == b.config.name && a.position == b.position && a.config.scale == b.config.scale && a.config.physical_size == b.config.physical_size && a.config.refresh_hz == b.config.refresh_hz));
    if rolled_back { *pending = None; } else { pending.get_or_insert(previous); }
    changed
}

/// Server-side state for the wlr-output-management-v1 global.
#[derive(Default)]
pub struct OutputManagementState {
    global: Option<GlobalId>,
    /// Monotonically increasing serial for configuration epochs.
    serial: u32,
    /// Whether the global is currently active (not stopped).
    active: ManagerFilter,
    heads: Vec<ManagedHead>,
    managers: Vec<ZwlrOutputManagerV1>,
    bindings: Vec<Binding>,
}

pub type ManagerFilter = std::sync::Arc<AtomicBool>;

impl OutputManagementState {
    pub fn set_filter(&self, enabled: bool) { self.active.store(!enabled, Ordering::SeqCst); }
    /// Create the zwlr_output_manager_v1 global with a trust filter.
    pub fn new<D>(dh: &DisplayHandle, filter_on: bool) -> Self
    where
        D: OutputManagementHandler + GlobalDispatch<ZwlrOutputManagerV1, ManagerFilter>
            + Dispatch<ZwlrOutputManagerV1, ()>
            + Dispatch<ZwlrOutputHeadV1, ()>
            + Dispatch<ZwlrOutputModeV1, ()>
            + Dispatch<ZwlrOutputConfigurationV1, ConfigurationState>
            + Dispatch<ZwlrOutputConfigurationHeadV1, PendingHeadConfig>
            + 'static,
    {
        let on = std::sync::Arc::new(AtomicBool::new(!filter_on));
        let global = dh.create_global::<D, ZwlrOutputManagerV1, ManagerFilter>(4, on.clone());
        info!("BL319: zwlr_output_manager_v1 global created (version 4)");
        Self {
            global: Some(global),
            serial: 0,
            active: on,
            ..Default::default()
        }
    }

    /// Returns the global ID for removal on shutdown.
    pub fn global(&self) -> &GlobalId {
        self.global.as_ref().expect("OutputManagementState::global called without a global")
    }

    /// Current configuration serial.
    pub fn serial(&self) -> u32 {
        self.serial
    }

    /// Advance the serial after a successful configuration change.
    pub fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }

    }

/// Drain all pending output configuration changes queued by wlr-output-management
/// Apply handlers. Called by main.rs each frame. Uses the thread-local queue
/// since Dispatch::request is a static method without access to &self.
pub fn take_pending_applies() -> Vec<PendingApply> {
    PENDING_APPLIES.with(|q| q.borrow_mut().drain(..).collect())
}

impl OutputManagementState {
    /// Store a validated configuration change for the main loop to apply.
    #[cfg(test)]
    fn push_pending_apply(&self, apply: PendingApply) {
        PENDING_APPLIES.with(|q| q.borrow_mut().push(apply));
        info!("BL416: queued pending output config apply");
    }
}

// -- Global dispatch: bind creates a manager instance --

impl OutputManagementState {
    fn create_binding<D>(&self, client: &Client, dh: &DisplayHandle, manager: &ZwlrOutputManagerV1, spec: &ManagedHead) -> Option<Binding>
    where D: Dispatch<ZwlrOutputHeadV1, ()> + Dispatch<ZwlrOutputModeV1, ()> + 'static {
        let head = client.create_resource::<ZwlrOutputHeadV1, (), D>(dh, manager.version().min(4), ()).ok()?;
        manager.head(&head);
        head.name(spec.name.clone());
        head.description(spec.name.clone());
        head.physical_size((spec.width / 4) as i32, (spec.height / 4) as i32);
        let mode = client.create_resource::<ZwlrOutputModeV1, (), D>(dh, manager.version().min(3), ()).ok()?;
        head.mode(&mode);
        mode.size(spec.width as i32, spec.height as i32);
        mode.refresh(spec.refresh_mhz);
        mode.preferred();
        head.enabled(spec.enabled as i32);
        if spec.enabled {
            head.current_mode(&mode);
            head.position(spec.position.0, spec.position.1);
            head.transform(wl_output::Transform::Normal);
            head.scale(spec.scale);
        }
        Some(Binding { manager: manager.clone(), head, mode, snapshot: spec.clone() })
    }

    fn bind_manager<D>(&mut self, client: &Client, dh: &DisplayHandle, manager: ZwlrOutputManagerV1)
    where D: Dispatch<ZwlrOutputHeadV1, ()> + Dispatch<ZwlrOutputModeV1, ()> + 'static {
        self.managers.retain(Resource::is_alive);
        self.bindings.retain(|b| b.manager.is_alive());
        for spec in &self.heads {
            if let Some(binding) = self.create_binding::<D>(client, dh, &manager, spec) { self.bindings.push(binding); }
        }
        manager.done(self.serial);
        self.managers.push(manager);
    }

    /// Compatibility publication API; keep the same named resource epochs.
    pub fn publish<D>(&mut self, dh: &DisplayHandle, heads: Vec<HeadData>)
    where D: Dispatch<ZwlrOutputHeadV1, ()> + Dispatch<ZwlrOutputModeV1, ()> + 'static {
        self.replace_heads::<D>(dh, heads.into_iter().map(|h| ManagedHead {
            name: h.name, width: h.size.0, height: h.size.1, refresh_mhz: h.refresh_hz.saturating_mul(1000).min(i32::MAX as u32) as i32,
            scale: h.scale, position: h.position, enabled: true,
        }).collect());
    }

    pub fn head_snapshot(&self) -> Vec<ManagedHead> { self.heads.clone() }

    /// Publish atomic epochs, preserving head resources while only properties change.
    pub fn replace_heads<D>(&mut self, dh: &DisplayHandle, heads: Vec<ManagedHead>)
    where D: Dispatch<ZwlrOutputHeadV1, ()> + Dispatch<ZwlrOutputModeV1, ()> + 'static {
        if self.heads == heads { return; }
        self.managers.retain(Resource::is_alive);
        self.bindings.retain(|b| b.manager.is_alive());
        for binding in &self.bindings {
            if binding.head.is_alive() && !heads.iter().any(|h| h.name == binding.snapshot.name) {
                binding.mode.finished(); binding.head.finished();
            }
        }
        self.bindings.retain(|b| heads.iter().any(|h| h.name == b.snapshot.name));
        for binding in &mut self.bindings {
            let Some(spec) = heads.iter().find(|h| h.name == binding.snapshot.name) else { continue };
            if !binding.head.is_alive() { continue; }
            let old = &binding.snapshot;
            if (old.width, old.height, old.refresh_mhz) != (spec.width, spec.height, spec.refresh_mhz) {
                let Some(client) = binding.head.client() else { continue };
                if let Ok(mode) = client.create_resource::<ZwlrOutputModeV1, (), D>(dh, binding.manager.version().min(3), ()) {
                    binding.head.mode(&mode);
                    mode.size(spec.width as i32, spec.height as i32); mode.refresh(spec.refresh_mhz); mode.preferred();
                    binding.mode.finished(); binding.mode = mode;
                }
            }
            binding.head.enabled(spec.enabled as i32);
            if spec.enabled {
                binding.head.current_mode(&binding.mode);
                binding.head.position(spec.position.0, spec.position.1);
                binding.head.scale(spec.scale);
                binding.head.transform(wl_output::Transform::Normal);
            }
            binding.snapshot = spec.clone();
        }
        for manager in &self.managers {
            let Some(client) = manager.client() else { continue };
            for spec in &heads {
                if !self.bindings.iter().any(|b| b.manager == *manager && b.snapshot.name == spec.name) {
                    if let Some(binding) = self.create_binding::<D>(&client, dh, manager, spec) { self.bindings.push(binding); }
                }
            }
        }
        self.heads = heads;
        let serial = self.next_serial();
        for manager in &self.managers { manager.done(serial); }
    }

    fn configuration_heads(&self, config: &ConfigurationState, client: &Client) -> Option<Vec<HeadChange>> {
        let configs = config.heads.lock().ok()?;
        // Preserve the established one-head mode/scale API. Layout-only
        // transactions still configure every connector atomically.
        let targeted = configs.len() == 1 && configs.values().flatten().any(|cfg|
            cfg.scale.lock().ok().is_some_and(|scale| scale.is_some())
            || cfg.mode.lock().ok().is_some_and(|mode| mode.is_some())
            || cfg.custom_mode.lock().ok().is_some_and(|mode| mode.is_some()));
        if configs.len() != self.heads.len() && !targeted { return None; }
        let mut result = Vec::new();
        for (id, cfg) in configs.iter() {
            let binding = self.bindings.iter().find(|b| b.head.id() == *id && b.head.client().is_some_and(|c| c.id() == client.id()))?;
            if !self.heads.iter().any(|h| h.name == binding.snapshot.name) || result.iter().any(|h: &HeadChange| h.name == binding.snapshot.name) { return None; }
            if cfg.as_ref().is_some_and(|c| c.unsupported.load(Ordering::SeqCst)) { return None; }
            let (position, scale, mut custom_mode) = match cfg {
                Some(cfg) => (*cfg.position.lock().ok()?, *cfg.scale.lock().ok()?, *cfg.custom_mode.lock().ok()?),
                None => (None, None, None),
            };
            if let Some(mode) = cfg.as_ref().and_then(|cfg| cfg.mode.lock().ok()?.clone()) {
                if mode != binding.mode { return None; }
                custom_mode = Some((binding.snapshot.width as i32, binding.snapshot.height as i32, binding.snapshot.refresh_mhz));
            }
            if position.is_some_and(|(x, y)| !(-1_000_000..=1_000_000).contains(&x) || !(-1_000_000..=1_000_000).contains(&y))
                || scale.is_some_and(|s| !s.is_finite() || s <= 0.0)
                || custom_mode.is_some_and(|(w, h, hz)| w <= 0 || h <= 0 || hz < 0) { return None; }
            // The protocol defines refresh=0 as unspecified, not a 0 Hz mode.
            // Resolve it per connector before either the targeted adapter or
            // full-layout path compares or applies the request.
            if let Some((_, _, refresh)) = custom_mode.as_mut() {
                if *refresh == 0 {
                    *refresh = if binding.snapshot.refresh_mhz > 0 {
                        binding.snapshot.refresh_mhz
                    } else {
                        60_000
                    };
                }
            }
            // Connector enable/disable and relocating the scan-out anchor remain unsupported.
            if cfg.is_some() != binding.snapshot.enabled
                || (self.heads.first().is_some_and(|h| h.name == binding.snapshot.name) && position.is_some_and(|p| p != binding.snapshot.position)) { return None; }
            result.push(HeadChange { name: binding.snapshot.name.clone(), enabled: cfg.is_some(), position, scale, custom_mode });
        }
        if !result.iter().any(|h| h.enabled) { return None; }
        Some(result)
    }
}

impl<D> GlobalDispatch<ZwlrOutputManagerV1, ManagerFilter, D> for OutputManagementState
where
    D: OutputManagementHandler + GlobalDispatch<ZwlrOutputManagerV1, ManagerFilter>
        + Dispatch<ZwlrOutputManagerV1, ()>
        + Dispatch<ZwlrOutputHeadV1, ()>
        + Dispatch<ZwlrOutputModeV1, ()>
        + Dispatch<ZwlrOutputConfigurationV1, ConfigurationState>
        + Dispatch<ZwlrOutputConfigurationHeadV1, PendingHeadConfig>
        + 'static,
{
    fn bind(
        state: &mut D,
        handle: &DisplayHandle,
        client: &Client,
        resource: New<ZwlrOutputManagerV1>,
        _global_data: &ManagerFilter,
        data_init: &mut DataInit<'_, D>,
    ) {
        let manager = data_init.init(resource, ());
        if !state.output_management_allowed(client) { manager.post_error(0u32, "output configuration is not permitted"); return; }
        state.output_management_state().bind_manager::<D>(client, handle, manager);
    }
    fn can_view(client: Client, filter: &ManagerFilter) -> bool {
        crate::wayland_socket::output_management_client_allowed(&client, filter.load(Ordering::SeqCst))
    }
}

// -- Manager requests: create_configuration, stop --

impl<D> Dispatch<ZwlrOutputManagerV1, (), D> for OutputManagementState
where
    D: OutputManagementHandler + GlobalDispatch<ZwlrOutputManagerV1, ManagerFilter>
        + Dispatch<ZwlrOutputManagerV1, ()>
        + Dispatch<ZwlrOutputHeadV1, ()>
        + Dispatch<ZwlrOutputModeV1, ()>
        + Dispatch<ZwlrOutputConfigurationV1, ConfigurationState>
        + Dispatch<ZwlrOutputConfigurationHeadV1, PendingHeadConfig>
        + 'static,
{
    fn request(
        state: &mut D,
        _client: &Client,
        _resource: &ZwlrOutputManagerV1,
        request: <ZwlrOutputManagerV1 as Resource>::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            zwlr_output_manager_v1::Request::CreateConfiguration { id, serial } => {
                // BL416: initialise ConfigurationState with the requested serial
                // so Apply can validate freshness and track per-head settings.
                data_init.init(id, ConfigurationState {
                    serial,
                    heads: std::sync::Mutex::new(std::collections::HashMap::new()),
                    used: AtomicBool::new(false),
                });
            }
            zwlr_output_manager_v1::Request::Stop => {
                _resource.finished();
                let management = state.output_management_state();
                management.managers.retain(|m| m != _resource);
                management.bindings.retain(|b| b.manager != *_resource);
            }
            _ => {}
        }
    }
}

// -- Head: read-only, no requests except release (v3+) --

impl<D> Dispatch<ZwlrOutputHeadV1, (), D> for OutputManagementState
where
    D: Dispatch<ZwlrOutputHeadV1, ()>,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        _resource: &ZwlrOutputHeadV1,
        request: <ZwlrOutputHeadV1 as Resource>::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            zwlr_output_head_v1::Request::Release => {}
            _ => {}
        }
    }
}

// -- Mode: read-only, no requests except release (v3+) --

impl<D> Dispatch<ZwlrOutputModeV1, (), D> for OutputManagementState
where
    D: Dispatch<ZwlrOutputModeV1, ()>,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        _resource: &ZwlrOutputModeV1,
        request: <ZwlrOutputModeV1 as Resource>::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            zwlr_output_mode_v1::Request::Release => {}
            _ => {}
        }
    }
}

// -- Configuration: enable_head, disable_head, apply, test, destroy --

impl<D> Dispatch<ZwlrOutputConfigurationV1, ConfigurationState, D> for OutputManagementState
where
    D: OutputManagementHandler + GlobalDispatch<ZwlrOutputManagerV1, ManagerFilter>
        + Dispatch<ZwlrOutputManagerV1, ()>
        + Dispatch<ZwlrOutputHeadV1, ()>
        + Dispatch<ZwlrOutputModeV1, ()>
        + Dispatch<ZwlrOutputConfigurationV1, ConfigurationState>
        + Dispatch<ZwlrOutputConfigurationHeadV1, PendingHeadConfig>
        + 'static,
{
    fn request(
        state: &mut D,
        client: &Client,
        resource: &ZwlrOutputConfigurationV1,
        request: <ZwlrOutputConfigurationV1 as Resource>::Request,
        data: &ConfigurationState,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            zwlr_output_configuration_v1::Request::EnableHead { id, head } => {
                let cfg = PendingHeadConfig::new();
                if data.heads.lock().unwrap().insert(head.id(), Some(cfg.clone())).is_some() {
                    resource.post_error(zwlr_output_configuration_v1::Error::AlreadyConfiguredHead, "Head configured twice");
                    return;
                }
                data_init.init(id, cfg);
            }
            zwlr_output_configuration_v1::Request::DisableHead { head } => {
                if data.heads.lock().unwrap().insert(head.id(), None).is_some() {
                    resource.post_error(zwlr_output_configuration_v1::Error::AlreadyConfiguredHead, "Head configured twice");
                }
            }
            zwlr_output_configuration_v1::Request::Apply | zwlr_output_configuration_v1::Request::Test => {
                if data.used.swap(true, Ordering::SeqCst) {
                    resource.post_error(zwlr_output_configuration_v1::Error::AlreadyUsed, "Configuration already submitted");
                    return;
                }
                if !state.output_management_allowed(client) { resource.failed(); return; }
                let management = state.output_management_state();
                if data.serial != management.serial { resource.cancelled(); return; }
                let Some(heads) = management.configuration_heads(data, client) else { resource.failed(); return; };
                if matches!(request, zwlr_output_configuration_v1::Request::Test) {
                    resource.succeeded();
                } else {
                    // Targeted legacy callers drain through apply_pending; it
                    // acknowledges after mutation using the same completion token.
                    if heads.len() == 1 && management.heads.len() > 1 {
                        let head = &heads[0];
                        PENDING_APPLIES.with(|q| q.borrow_mut().push(PendingApply {
                            name: Some(head.name.clone()), position: head.position, scale: head.scale,
                            custom_mode: head.custom_mode, reply: Some(resource.clone()),
                            previous_settings: crate::config::platform_files::DisplaySettingsSnapshot::capture(),
                            ..Default::default()
                        }));
                        return;
                    }
                    // The main loop applies the named heads and answers only afterwards.
                    let primary = management.heads.first().and_then(|spec| heads.iter().find(|h| h.name == spec.name));
                    let scale = primary.and_then(|h| h.scale);
                    let custom_mode = primary.and_then(|h| h.custom_mode).map(|(w, h, hz)|
                        (w, h, if hz == 0 { management.heads[0].refresh_mhz } else { hz }));
                    PENDING_APPLIES.with(|q| q.borrow_mut().push(PendingApply {
                        heads, scale, custom_mode, serial: data.serial, reply: Some(resource.clone()), previous_settings: crate::config::platform_files::DisplaySettingsSnapshot::capture(), ..Default::default()
                    }));
                }
            }
            zwlr_output_configuration_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

// -- Configuration head: set_mode, set_custom_mode, set_position, set_scale, set_transform --

impl<D> Dispatch<ZwlrOutputConfigurationHeadV1, PendingHeadConfig, D> for OutputManagementState
where
    D: Dispatch<ZwlrOutputConfigurationHeadV1, PendingHeadConfig>,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        _resource: &ZwlrOutputConfigurationHeadV1,
        request: <ZwlrOutputConfigurationHeadV1 as Resource>::Request,
        data: &PendingHeadConfig,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, D>,
    ) {
        // Note: smithay's Dispatch gives &data, not &mut. We record values
        // by reading them here; the actual mutation happens because smithay
        // stores user data behind interior-mutable containers. For now we
        // log the requested values; the Apply handler reads from the
        // ConfigurationState which aggregates these per-head configs.
        match request {
            zwlr_output_configuration_head_v1::Request::SetMode { mode } => {
                *data.mode.lock().unwrap() = Some(mode);
            }
            zwlr_output_configuration_head_v1::Request::SetCustomMode {
                width,
                height,
                refresh,
            } => {
                *data.custom_mode.lock().unwrap() = Some((width, height, refresh));
                info!(w = width, h = height, refresh_mhz = refresh, "BL319: SetCustomMode recorded");
            }
            zwlr_output_configuration_head_v1::Request::SetPosition { x, y } => {
                *data.position.lock().unwrap() = Some((x, y));
                info!(x, y, "BL319: SetPosition recorded");
            }
            zwlr_output_configuration_head_v1::Request::SetTransform { transform: _ } => {
                data.unsupported.store(true, Ordering::SeqCst);
            }
            zwlr_output_configuration_head_v1::Request::SetScale { scale } => {
                let scale_f64: f64 = scale.into();
                *data.scale.lock().unwrap() = Some(scale_f64);
                info!(scale = scale_f64, "BL319: SetScale recorded for configuration head");
            }
            zwlr_output_configuration_head_v1::Request::SetAdaptiveSync { state: _ } => {
                data.unsupported.store(true, Ordering::SeqCst);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl501_named_mode_preserves_the_resolved_refresh() {
        let apply = PendingApply { custom_mode: Some((1920, 1080, 144_000)),
            heads: vec![HeadChange { name: "A".into(), enabled: true, position: None,
                scale: None, custom_mode: Some((1920, 1080, 0)) }], ..Default::default() };
        assert_eq!(apply.named_changes()[0].custom_mode, Some((1920, 1080, 144_000)),
            "a current-refresh request cannot become a one-hertz mode in the preview adapter");
    }

    #[test]
    fn bl319_serial_advances_monotonically() {
        let mut state = OutputManagementState {
            global: None,
            serial: 0,
            active: std::sync::Arc::new(AtomicBool::new(true)),
            ..Default::default()
        };
        assert_eq!(state.serial(), 0);
        assert_eq!(state.next_serial(), 1);
        assert_eq!(state.next_serial(), 2);
        assert_eq!(state.serial(), 2);
    }

    #[test]
    fn bl319_pending_head_config_defaults_to_none() {
        let cfg = PendingHeadConfig::new();
        assert!(cfg.mode_index.lock().unwrap().is_none());
        assert!(cfg.custom_mode.lock().unwrap().is_none());
        assert!(cfg.position.lock().unwrap().is_none());
        assert!(cfg.scale.lock().unwrap().is_none());
    }

#[test]
    fn bl416_take_pending_applies_drains_queue() {
        // Clear thread-local queue before test to avoid cross-test pollution.
        PENDING_APPLIES.with(|q| q.borrow_mut().clear());
        let state = OutputManagementState {
            global: None,
            serial: 0,
            active: std::sync::Arc::new(AtomicBool::new(true)),
            ..Default::default()
        };
        // Initially empty.
        assert!(take_pending_applies().is_empty());
        // Push two applies.
        state.push_pending_apply(PendingApply {
            scale: Some(1.5),
            custom_mode: None,
            position: None,
            ..Default::default()
        });
        state.push_pending_apply(PendingApply {
            scale: None,
            custom_mode: Some((1920, 1080, 60000)),
            position: Some((0, 0)),
            ..Default::default()
        });
        // Take returns both and drains.
        let applies = take_pending_applies();
        assert_eq!(applies.len(), 2);
        assert_eq!(applies[0].scale, Some(1.5));
        assert_eq!(applies[1].custom_mode, Some((1920, 1080, 60000)));
        // Second take is empty.
        assert!(take_pending_applies().is_empty());
    }

    /// BL319: ConfigurationState tracks heads and serial correctly.
    #[test]
    fn bl319_configuration_state_tracks_heads() {
        let state = ConfigurationState {
            serial: 42,
            heads: std::sync::Mutex::new(std::collections::HashMap::new()),
            used: AtomicBool::new(false),
        };
        assert_eq!(state.serial, 42);
        assert!(state.heads.lock().unwrap().is_empty());
        assert!(!state.used.load(Ordering::SeqCst));
    }

    /// BL319: PendingHeadConfig stores scale when set via Mutex.
    #[test]
    fn bl319_pending_head_config_stores_scale() {
        let cfg = PendingHeadConfig::new();
        *cfg.scale.lock().unwrap() = Some(1.5);
        assert_eq!(*cfg.scale.lock().unwrap(), Some(1.5));
    }
}
#[cfg(test)]
#[path = "../../apps/settings/src/wlr_outputs.rs"]
pub(crate) mod settings_client;

#[cfg(test)]
mod bl416_preview_tests {
    use super::*;
    #[test]
    fn bl416_reaffirmed_refresh_only_preview_keeps_original_revert_deadline() {
        let _home = crate::home_guard();
        let mut state=crate::state::CompositorState::new(crate::state::OutputConfig { name:"DP-1".into(),refresh_hz:60,..Default::default() });
        let size=state.output.physical_size;
        let path=std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join("desktop.json");
        std::fs::write(&path,b"{}").unwrap();
        let apply=PendingApply { name:Some("DP-1".into()),custom_mode:Some((size.0 as i32,size.1 as i32,120000)),previous_settings:Some(crate::config::platform_files::DisplaySettingsSnapshot { path,previous:serde_json::json!({}) }),..Default::default() };
        let mut pending=None;
        apply_preview(&mut state,std::slice::from_ref(&apply),&mut pending);
        let first=pending.as_ref().unwrap().applied_at;
        apply_preview(&mut state,&[apply],&mut pending);
        assert_eq!(pending.as_ref().expect("refresh-only preview must not be mistaken for rollback").applied_at,first);
        assert_eq!(state.output.refresh_hz,120);
    }
}
