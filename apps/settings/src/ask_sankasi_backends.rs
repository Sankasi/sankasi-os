//! BL1990: the planner backend choice (Settings > Privacy & Security). Lists the built-in rule planner (the default) and the
//! installed backends (manifests in `/usr/lib/sankasi/assistant/backends.d`) with whether each needs the network; choosing one is
//! saved as `ask_sankasi_backend` and the service applies it on its next request. A backend that needs the network is shown as
//! disabled until Allow network backends (`ask_sankasi_allow_network`, default off) is on. Visuals are design-pending.

use sankasi_assistant::backends::{discover, DEFAULT_BACKEND, DEFAULT_DIR};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub description: String,
    pub network: bool,
}

#[cfg(test)]
thread_local! {
    static DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Test hook: where this thread looks for manifests.
#[cfg(test)]
pub fn set_dir(d: Option<PathBuf>) {
    DIR.with(|c| *c.borrow_mut() = d);
}

pub fn dir() -> PathBuf {
    #[cfg(test)]
    if let Some(d) = DIR.with(|c| c.borrow().clone()) {
        return d;
    }
    PathBuf::from(DEFAULT_DIR)
}

/// The built-in planner first, then every installed backend whose manifest loads.
pub fn rows() -> Vec<Row> {
    let mut v = vec![Row { name: DEFAULT_BACKEND.into(), description: "Built-in rule planner: no model, no network".into(), network: false }];
    v.extend(discover(&dir()).0.into_iter().map(|m| Row { name: m.name, description: m.description, network: m.network }));
    v
}

pub fn chosen() -> String {
    let c = crate::desktop_config::load().ask_sankasi_backend;
    if c.is_empty() { DEFAULT_BACKEND.into() } else { c }
}

pub fn allow_network() -> bool {
    crate::desktop_config::load().ask_sankasi_allow_network
}

/// Whether the row cannot be chosen now.
pub fn disabled(r: &Row) -> bool {
    r.network && !allow_network()
}

/// "Needs network" for a backend that does, "No network" for one that does not.
pub fn network_text(r: &Row) -> &'static str {
    if r.network { "Needs network" } else { "No network" }
}

/// Choose a backend: it must be installed (or the built-in one) and not disabled. Saved; the service reads it on its next request.
pub fn choose(name: &str) -> Result<String, String> {
    let rows = rows();
    let Some(r) = rows.iter().find(|r| r.name == name) else { return Err(format!("No planner called {name} is installed.")) };
    if disabled(r) {
        return Err(format!("{name} needs the network: turn on Allow network backends first."));
    }
    crate::desktop_config::update(|c| c.ask_sankasi_backend = name.to_string())?;
    Ok(format!("Ask Sankasi planner: {name}"))
}

/// The Allow network backends switch. Turning it off while a network backend is chosen goes back to the built-in planner.
pub fn set_allow_network(on: bool) -> Result<String, String> {
    let was_network = rows().iter().any(|r| r.network && r.name == chosen());
    crate::desktop_config::update(|c| {
        c.ask_sankasi_allow_network = on;
        if !on && was_network {
            c.ask_sankasi_backend = DEFAULT_BACKEND.to_string();
        }
    })?;
    Ok(format!("Allow network backends {}", if on { "on" } else { "off" }))
}
