//! BL2570: `sankasi-store --search <name>`: the Store opens on Browse with `<name>` in the search box.

use crate::state::{StoreState, Tab};

/// The query of a `--search <name>` on the command line (the words after it up to the next option), `None` when absent or empty.
pub fn argument(args: &[String]) -> Option<String> {
    let at = args.iter().position(|a| a == "--search")?;
    let words: Vec<&str> = args[at + 1..].iter().take_while(|a| !a.starts_with("--")).map(String::as_str).collect();
    let q = words.join(" ");
    let q = q.trim();
    (!q.is_empty()).then(|| q.to_string())
}

impl StoreState {
    /// Show the search results for `query` on the Browse tab, as if it had been typed there.
    pub fn open_search(&mut self, query: &str) {
        if self.active_tab != Tab::Browse {
            self.switch_tab(Tab::Browse);
        }
        self.search_query = query.trim().to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_search_argument_is_the_words_after_the_flag() {
        assert_eq!(argument(&args(&["sankasi-store", "--search", "Sound Recorder"])).as_deref(), Some("Sound Recorder"));
        assert_eq!(argument(&args(&["sankasi-store", "--search", "Sound", "Recorder", "--other"])).as_deref(), Some("Sound Recorder"));
        assert_eq!(argument(&args(&["sankasi-store", "--search"])), None);
        assert_eq!(argument(&args(&["sankasi-store", "--search", "  "])), None);
        assert_eq!(argument(&args(&["sankasi-store", "--search", "--repositories"])), None);
        assert_eq!(argument(&args(&["sankasi-store"])), None);
    }

    #[test]
    fn bl2570_the_store_opens_on_browse_with_the_app_name_in_the_search_box() {
        let mut s = StoreState::new();
        s.switch_tab(Tab::Installed);
        s.open_search("  Sound Recorder ");
        assert_eq!(s.active_tab, Tab::Browse);
        assert_eq!(s.search_query, "Sound Recorder");
    }
}
