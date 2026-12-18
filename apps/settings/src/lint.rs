//! SX20 lint: the word "Linux" never appears in text the user can see. The product says "the system" or "Sankasi OS".
//! This scans the source of every Settings module for string literals containing the word outside comments, tests and
//! assertion messages (where it is the thing being forbidden).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#[cfg(test)]
mod tests {
    /// The byte ranges of string literals on one line (simple scanner: honours `\"` escapes, ignores raw strings).
    fn literals(line: &str) -> Vec<&str> {
        let b = line.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'"' {
                let start = i + 1;
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                if i <= b.len() {
                    out.push(&line[start..i.min(b.len())]);
                }
            }
            i += 1;
        }
        out
    }

    #[test]
    fn sx20_no_linux_word_in_user_visible_text() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut bad = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("rs") || p.file_name().unwrap() == "lint.rs" {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                // everything from the first `#[cfg(test)]` on is test code
                let prod = text.split("#[cfg(test)]").next().unwrap_or("");
                for (n, line) in prod.lines().enumerate() {
                    let t = line.trim_start();
                    if t.starts_with("//") {
                        continue;
                    }
                    for lit in literals(line) {
                        if lit.to_lowercase().contains("linux") {
                            bad.push(format!("{}:{}: {}", p.display(), n + 1, lit));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "the word Linux in UI text (SX20):\n{}", bad.join("\n"));
    }

    #[test]
    fn scanner_finds_literals_and_skips_escapes() {
        assert_eq!(literals(r#"let a = "x \" Linux"; let b = "y";"#), vec![r#"x \" Linux"#, "y"]);
        assert!(literals("// no literal here").is_empty());
    }
}

// ---------------------------------------------------------------------------------------------------------------
// BL1589: the pane must-not list (docs/design/settings-host.md sections 8.1 and 11), enforced over pane source.
// ---------------------------------------------------------------------------------------------------------------

/// One refusal from section 11 (plus the no-apply rule of 8.1), named as the lint reports it.
#[cfg(test)]
pub(crate) mod must_not {
    /// The eight refusals. Each has a detection over the production text of a pane.
    pub const RULES: [&str; 8] = [
        "own-window",
        "own-icon-file",
        "own-header",
        "pane-list",
        "foreign-values",
        "apply-button",
        "runtime-search-terms",
        "host-interpretation",
    ];

    /// The production text of a pane source: comments, string-free test modules and single `#[cfg(test)]` items removed, so
    /// only what ships is judged.
    pub fn production(src: &str) -> String {
        let lines: Vec<&str> = src.lines().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < lines.len() {
            let t = lines[i].trim_start();
            if t == "#[cfg(test)]" {
                // the item that follows: a module body (balanced braces), or one statement or declaration
                let mut j = i + 1;
                let mut depth = 0i32;
                let mut opened = false;
                while j < lines.len() {
                    for c in lines[j].chars() {
                        if c == '{' {
                            depth += 1;
                            opened = true;
                        } else if c == '}' {
                            depth -= 1;
                        }
                    }
                    let ended = if opened { depth <= 0 } else { lines[j].trim_end().ends_with(';') };
                    j += 1;
                    if ended {
                        break;
                    }
                }
                i = j;
                continue;
            }
            if !t.starts_with("//") {
                out.push_str(lines[i]);
                out.push('\n');
            }
            i += 1;
        }
        out
    }

    /// Remove the body of the function whose signature line contains `sig` (brace-balanced).
    pub fn without_fn(src: &str, sig: &str) -> String {
        let Some(start) = src.find(sig) else { return src.to_string() };
        let Some(open) = src[start..].find('{') else { return src.to_string() };
        let mut depth = 0i32;
        let mut end = src.len();
        for (k, c) in src[start + open..].char_indices() {
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    end = start + open + k + 1;
                    break;
                }
            }
        }
        format!("{}{}", &src[..start], &src[end..])
    }

    /// The pane bodies of the Settings: the host's own dispatcher (`Panel::draw`, `draw_with_focus`) is not one; it is where the
    /// host draws what the host owns.
    pub fn pane_text(src: &str) -> String {
        let p = production(src);
        let p = without_fn(&p, "pub fn draw_with_focus(");
        // BL1679: the loading state of a pane is the host's too (its header is the declaration's)
        let p = without_fn(&p, "pub(crate) fn draw_loading_body(");
        without_fn(&p, "pub fn draw(")
    }

    /// Tokens that mean the refusal was broken, per rule.
    fn tokens(rule: &str) -> &'static [&'static str] {
        match rule {
            "own-window" => &["Window::new(", "WindowBuilder", "xdg_toplevel", "create_window(", "open_window(", "show_window("],
            "own-icon-file" => &["icon_file", "load_svg(", "include_bytes!(\"../../icons", ".svg\")", "icon_path("],
            "own-header" => &["draw_pane_header(", "draw_pane_title(", "draw_page_title(", "with_semibold(20.0"],
            "pane-list" => &["PANELS", "all_panels(", "pane_order(", "sidebar_order("],
            "foreign-values" => &["std::fs::write(", "fs::write(", "File::create(", "write_foreign_value(", "set_owner_value("],
            "apply-button" => &["\"Apply\"", "\"Apply changes\"", "\"Save changes\"", "pending_changes", "unsaved_changes", "apply_pending("],
            "runtime-search-terms" => &["set_search_terms(", "register_terms(", "add_search_term(", "search_terms.push("],
            "host-interpretation" => &["host::interpret", "host::semantic", "requires_host(", "ask_host_to_interpret("],
            _ => &[],
        }
    }

    /// Every rule a pane's text breaks, with the line it breaks on.
    pub fn check(pane: &str) -> Vec<(&'static str, usize)> {
        let text = pane_text(pane);
        let mut out = vec![];
        let lines: Vec<&str> = text.lines().collect();
        for rule in RULES {
            for (n, line) in lines.iter().enumerate() {
                if tokens(rule).iter().any(|t| line.contains(t)) && !exempt(rule, &lines, n) {
                    out.push((rule, n + 1));
                }
            }
        }
        out
    }

    /// The one documented exception: BL2627's staged display arrangement. A dragged monitor layout waits for Apply (one change for every
    /// moved display, then Keep or Revert on the 15 s countdown): a mode change that can blank a screen is not applied live. Its button
    /// is the pane's own `Act::ArrangeApply`; any other Apply or Save button still breaks the rule.
    fn exempt(rule: &str, lines: &[&str], n: usize) -> bool {
        rule == "apply-button" && lines[n.saturating_sub(4)..(n + 4).min(lines.len())].iter().any(|l| l.contains("Act::ArrangeApply"))
    }
}

#[cfg(test)]
mod bl1589_tests {
    use super::must_not::*;

    /// One failing fixture per refusal: each is rejected with its rule name, and only that rule.
    const FIXTURES: [(&str, &str); 8] = [
        ("own-window", "fn draw_x() { let w = Window::new(300, 200); }"),
        ("own-icon-file", "fn draw_x() { let i = load_svg(\"mine.svg\"); }"),
        ("own-header", "fn draw_x() { draw_pane_header(buf, \"Mine\"); }"),
        ("pane-list", "fn draw_x() { for p in PANELS.iter() {} }"),
        ("foreign-values", "fn draw_x() { std::fs::write(\"/etc/other.conf\", b\"v\").ok(); }"),
        ("apply-button", "fn draw_x() { draw_button(buf, font, 0, 0, 80, \"Apply\", theme); }"),
        ("runtime-search-terms", "fn draw_x() { set_search_terms(&[\"colour\"]); }"),
        ("host-interpretation", "fn draw_x() { host::interpret(&setting); }"),
    ];

    #[test]
    fn bl1589_each_refusal_fixture_is_rejected_with_its_rule_name() {
        assert_eq!(FIXTURES.len(), 8);
        assert_eq!(FIXTURES.map(|f| f.0), RULES);
        for (rule, src) in FIXTURES {
            let hits = check(src);
            assert!(hits.iter().any(|(r, _)| *r == rule), "{rule}: not rejected: {hits:?}");
            assert!(hits.iter().all(|(r, _)| *r == rule), "{rule}: also tripped another rule: {hits:?}");
        }
    }

    /// BL2627's staged arrangement Apply is allowed; the same button without that action is still refused.
    #[test]
    fn bl1589_the_staged_display_arrangement_apply_is_the_one_exception() {
        let ok = "fn draw_x() {\n    draw_text(buf, font, x, y, \"Apply\", fg);\n    hits::add(ax, cy, 96, 28, Act::ArrangeApply);\n}\n";
        assert!(check(ok).is_empty(), "{:?}", check(ok));
        let bad = "fn draw_x() {\n    draw_text(buf, font, x, y, \"Apply\", fg);\n    hits::add(ax, cy, 96, 28, Act::SomethingElse);\n}\n";
        assert!(check(bad).iter().any(|(r, _)| *r == "apply-button"), "{:?}", check(bad));
    }

    #[test]
    fn bl1589_test_code_comments_and_the_host_dispatcher_are_not_judged() {
        let src = "// draw_pane_header(buf);\nfn draw_x() {}\n#[cfg(test)]\nmod tests {\n    fn t() { let a = \"Apply\"; Window::new(1, 2); }\n}\n#[cfg(test)]\nthread_local! { static L: u8 = 0; }\nimpl Panel {\n    pub fn draw(&self) { with_semibold(20.0, |f| 1); }\n}\n";
        assert!(check(src).is_empty(), "{:?}", check(src));
    }

    /// The real Settings panes break none of the eight.
    #[test]
    fn bl1589_the_real_panes_break_no_refusal() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("panels");
        let mut bad = vec![];
        let mut scanned = 0;
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.extension().and_then(|x| x.to_str()) != Some("rs") || name.contains("test") || name.starts_with("bl") {
                continue;
            }
            scanned += 1;
            for (rule, line) in check(&std::fs::read_to_string(&p).unwrap()) {
                bad.push(format!("{name}:{line}: {rule}"));
            }
        }
        assert!(scanned >= 10, "the pane sources were found ({scanned})");
        assert!(bad.is_empty(), "panes break the must-not list:\n{}", bad.join("\n"));
    }
}

// BL1681: no pane-specific logic in the host (docs/design/settings-host.md section 4.1: "a host that grows beyond that has begun
// to implement panes"). The host (`src/host`) may know the list of panes, their declarations, the loader and failures; it may not reach
// into what a pane controls.
#[cfg(test)]
mod bl1681_tests {
    use super::must_not::production;

    /// Backends and stores that belong to one pane. The host must not call into any of them.
    const PANE_ONLY: [&str; 22] = [
        "crate::network", "crate::sound", "crate::power", "crate::printers", "crate::bluetooth", "crate::accounts",
        "crate::wallpaper", "crate::desktop_config", "crate::system_info", "crate::installed_apps", "crate::display_layout",
        "crate::wlr_outputs", "crate::night_light", "crate::keyboard", "crate::autostart", "crate::accessibility",
        "crate::notifications", "crate::default_apps", "crate::update_preferences", "crate::about_updates",
        "crate::panels::hits", "crate::panels::keyboard",
    ];

    /// Names of pane-drawing functions: the host draws failures and loading states, never a pane.
    fn pane_logic(text: &str) -> Vec<String> {
        let mut found = vec![];
        for (n, line) in production(text).lines().enumerate() {
            for p in PANE_ONLY {
                if line.contains(p) {
                    found.push(format!("line {}: uses {p}", n + 1));
                }
            }
            let t = line.trim_start();
            if t.starts_with("fn draw_") || t.starts_with("pub fn draw_") || t.starts_with("pub(crate) fn draw_") {
                let name = t.split('(').next().unwrap_or(t);
                // what the host draws itself: failures, and the header it owns (mark, title, description)
                if !["draw_failure", "draw_guarded", "draw_around_title", "draw_header_around_title", "draw_for", "draw_title_top"].iter().any(|ok| name.ends_with(ok)) {
                    found.push(format!("line {}: {name} draws a pane", n + 1));
                }
            }
        }
        found
    }

    #[test]
    fn bl1681_the_host_holds_no_pane_specific_logic() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/host");
        let mut bad = vec![];
        let mut files = 0;
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            files += 1;
            for f in pane_logic(&std::fs::read_to_string(&p).unwrap()) {
                bad.push(format!("{}: {f}", p.file_name().unwrap().to_string_lossy()));
            }
        }
        assert!(files >= 8, "the host sources were found ({files})");
        assert!(bad.is_empty(), "pane-specific logic in the host:\n{}", bad.join("\n"));
    }

    #[test]
    fn bl1681_fixtures_with_pane_logic_are_caught() {
        assert!(!pane_logic("fn f() { crate::network::set_wifi_enabled(true); }").is_empty());
        assert!(!pane_logic("pub fn draw_sound(buf: u8) {}").is_empty());
        assert!(!pane_logic("fn f() { let c = crate::desktop_config::load(); }").is_empty());
        assert!(pane_logic("pub fn draw_failure() {}\n#[cfg(test)]\nmod t { fn x() { crate::network::a(); } }").is_empty());
    }
}

/// BL1727: the sidebar ordering file must follow docs/design/settings-host.md section 5: nine sections, exactly one of
/// them alphabetically sorted, holding nine panes (eight until Focus joined it, BL3717), with every pane named once.
pub mod order_lint {
    use crate::host::ordering::Ordering;

    pub fn check(src: &str) -> Vec<String> {
        let o = match Ordering::parse(src) {
            Ok(o) => o,
            Err(e) => return vec![e.to_string()],
        };
        let mut problems = Vec::new();
        if o.sections.len() != 9 {
            problems.push(format!("{} sections, section 5 specifies 9", o.sections.len()));
        }
        let sorted: Vec<_> = o.sections.iter().filter(|s| s.sorted).collect();
        if sorted.len() != 1 {
            problems.push(format!("{} sorted sections, section 5 specifies exactly 1", sorted.len()));
        } else if sorted[0].panes.len() != 18 { // BL3717: Focus joined the sorted section; BL9891: Spotlight joined it; BL10004: Storage joined it (coordinator decisions)
            problems.push(format!("the sorted section \"{}\" holds {} panes, section 5 specifies 18", sorted[0].name, sorted[0].panes.len()));
        }
        problems
    }
}

#[cfg(test)]
mod bl1727_tests {
    use super::order_lint::check;

    #[test]
    fn the_shipped_sidebar_order_passes_the_section_5_lint() {
        assert_eq!(check(crate::host::ordering::BUILTIN_ORDER_TOML), Vec::<String>::new());
    }

    #[test]
    fn a_two_pane_sorted_section_or_a_second_sorted_section_fails_the_lint() {
        let two = "[[section]]\nname = \"A\"\nsorted = true\npanes = [\"about\", \"updates\"]\n";
        let msgs = check(two);
        assert!(msgs.iter().any(|m| m.contains("holds 2 panes")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("section 5 specifies 18")), "{msgs:?}");
        let none = "[[section]]\nname = \"A\"\npanes = []\n";
        assert!(check(none).iter().any(|m| m.contains("0 sorted sections")));
    }
}
