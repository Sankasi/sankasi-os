// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL3468: `sankasi-store --tab updates` (what the update notification's "View" starts): the Store opens on that tab, and the page comes in over
//! the `base` duration (220 ms, look-and-feel.md section 9): the tab starts covered by the window colour and fades clear.

use crate::state::Tab;

/// `base`: 220 ms.
pub const BASE_MS: u64 = crate::state::TAB_ENTER_MS;

/// The tab named by a `--tab <name>` on the command line.
pub fn argument(args: &[String]) -> Option<Tab> {
    let at = args.iter().position(|a| a == "--tab")?;
    match args.get(at + 1)?.as_str() {
        "updates" => Some(Tab::Updates),
        "installed" => Some(Tab::Installed),
        "browse" => Some(Tab::Browse),
        "categories" => Some(Tab::Categories),
        _ => None,
    }
}
