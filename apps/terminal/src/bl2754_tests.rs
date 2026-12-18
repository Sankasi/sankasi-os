//! BL2754: Terminal URL detection — accent_underline token, middle-click, context menu,
//! trailing punctuation exclusion, OSC 8 hyperlink support.

#[cfg(test)]
mod bl2754_url_open_tests {
    use crate::term::{SharedText, TerminalState};
    use crate::urls;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn state_with_text(text: &str) -> TerminalState {
        let mut t = TerminalState::new(80, 24, 1000);
        for ch in text.chars() {
            t.put_char(ch);
        }
        t
    }

    /// BL2754: the accent_underline token resolves to a valid colour from the theme.
    /// When not explicitly set, it falls back to the accent colour.
    #[test]
    fn bl2754_accent_underline_token_resolves_from_theme() {
        let theme = Theme::dark();
        let colour = theme.token("accent_underline");
        assert!(
            colour.is_some(),
            "BL2754: accent_underline token must resolve from theme"
        );
        // Falls back to accent when not overridden.
        assert_eq!(
            colour,
            theme.token("accent"),
            "BL2754: accent_underline falls back to accent by default"
        );
    }

    /// BL2754: draw_url_underline renders a 1 px line using the accent_underline token
    /// at 2 px offset from the cell bottom (baseline offset).
    #[test]
    fn bl2754_url_underline_uses_accent_underline_token() {
        let theme = Theme::dark();
        let mut t = state_with_text("Visit https://example.com today");
        t.update_hovered_url(0, 10);
        assert!(t.hovered_url.is_some(), "BL2754: URL must be detected under pointer");

        let (w, h) = (800u32, 600u32);
        let _font = FontCache::new(14.0);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        // BL3496: the underline fades in over 140 ms; read it finished
        t.settle_url_hover();
        t.draw_url_underline(&mut buf, &theme, 0);

        let expected = theme.token("accent_underline").unwrap();
        let pixels = buf.pixels();
        // Default cell_h=18; underline y = (row+1)*cell_h - 2 = 16.
        // Scan rows 14..18 to tolerate minor geometry differences.
        let cell_h = t.cell_h;
        let underline_y = ((0 + 1) * cell_h).saturating_sub(2);
        let found = (0..w)
            .filter(|&x| {
                for dy in 0..4u32 {
                    let y = underline_y.saturating_sub(2) + dy;
                    let idx = (y * w + x) as usize;
                    if idx < pixels.len()
                        && rgb_to_u32([
                            (pixels[idx] >> 16) as u8,
                            (pixels[idx] >> 8) as u8,
                            pixels[idx] as u8,
                        ]) == rgb_to_u32(expected)
                    {
                        return true;
                    }
                }
                false
            })
            .count();
        assert!(
            found > 10,
            "BL2754: underline rendered with accent_underline colour ({found} px, cell_h={cell_h}, underline_y={underline_y})"
        );
    }

    /// BL2754: trailing punctuation (.,;:!?) is excluded from detected URL spans.
    #[test]
    fn bl2754_trailing_punctuation_excluded_from_url() {
        let t = state_with_text("See https://example.com. Next sentence.");
        let url = t.url_at(0, 10).expect("BL2754: URL must be detected");
        assert!(
            !url.ends_with('.'),
            "BL2754: trailing period must be excluded from URL, got: {url}"
        );
        assert_eq!(url, "https://example.com", "BL2754: URL without trailing punctuation");
    }

    /// BL2754: trailing semicolons, colons, exclamation marks and question marks are also excluded.
    #[test]
    fn bl2754_trailing_punctuation_variants_excluded() {
        for punct in ['.', ',', ';', ':', '!', '?'] {
            let text = format!("Link https://example.com{punct} end");
            let t = state_with_text(&text);
            let url = t
                .url_at(0, 10)
                .unwrap_or_else(|| panic!("BL2754: URL must be detected before '{punct}'"));
            assert!(
                !url.ends_with(punct),
                "BL2754: trailing '{punct}' must be excluded, got: {url}"
            );
        }
    }

    /// BL2754: middle-click (button 0x112) opens the link under the pointer, same as Ctrl+Click.
    #[test]
    fn bl2754_middle_click_opens_link() {
        use crate::config::TermConfig;
        use crate::tabs::TabManager;
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        {
            let tab = tabs.active_tab_mut();
            for ch in "Open https://example.com now".chars() {
                tab.state.put_char(ch);
            }
        }
        let size = (800u32, 600u32);
        let cw = tabs.active().unwrap().state.cell_w as f64;
        let ch = tabs.active().unwrap().state.cell_h as f64;
        let inset = TerminalState::LEFT_INSET_CELLS as f64 * cw;
        let grid_y = crate::tabs::grid_top() as f64;
        // Position over the URL (col 5..23 → midpoint ~col 14), row 0
        let x = inset + 14.0 * cw + cw / 2.0;
        let y = grid_y + ch / 2.0;

        let mut opened: Vec<String> = Vec::new();
        // Middle-click: button 0x112, pressed=true, ctrl=false
        let result = urls::press_link(&tabs, size, x, y, 0x112, true, false, |link| {
            opened.push(link.describe());
        });
        assert!(result, "BL2754: middle-click must open the link");
        assert_eq!(opened.len(), 1, "BL2754: exactly one link opened");
        assert!(
            opened[0].contains("example.com"),
            "BL2754: opened link contains expected URL, got: {}",
            opened[0]
        );
    }

    /// BL2754: Ctrl+Click still works (regression check after adding middle-click).
    #[test]
    fn bl2754_ctrl_click_still_opens_link() {
        use crate::config::TermConfig;
        use crate::tabs::TabManager;
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        {
            let tab = tabs.active_tab_mut();
            for ch in "Open https://example.com now".chars() {
                tab.state.put_char(ch);
            }
        }
        let size = (800u32, 600u32);
        let cw = tabs.active().unwrap().state.cell_w as f64;
        let ch_cell = tabs.active().unwrap().state.cell_h as f64;
        let inset = TerminalState::LEFT_INSET_CELLS as f64 * cw;
        let grid_y = crate::tabs::grid_top() as f64;
        let x = inset + 14.0 * cw + cw / 2.0;
        let y = grid_y + ch_cell / 2.0;

        let mut opened: Vec<String> = Vec::new();
        // Ctrl+Click: button 0x110, pressed=true, ctrl=true
        let result = urls::press_link(&tabs, size, x, y, 0x110, true, true, |link| {
            opened.push(link.describe());
        });
        assert!(result, "BL2754: Ctrl+Click must still open the link");
        assert_eq!(opened.len(), 1);
    }

    // BL3783: BL4116 redesign removed link actions from context menu; this test is obsolete.
    // The shipped code no longer has "Copy Link Address" or "Open Link" in CONTEXT_MENU_ITEMS.
    #[test]
    fn bl2754_context_menu_has_copy_and_open_link_entries() {
        // BL10040: 12 items, Open URL among them again (it acts on the link under the click)
        assert_eq!(TerminalState::CONTEXT_MENU_ITEMS.len(), 12);
        assert!(TerminalState::CONTEXT_MENU_ITEMS.contains(&"Open URL"));
    }

    /// BL2754: OSC 8 hyperlinks are detected via the cell's hyperlink_url field and
    /// take precedence over regex-detected URLs.
    #[test]
    fn bl2754_osc8_hyperlink_detected_via_cell_field() {
        let mut t = state_with_text("Click here for details");
        // Simulate OSC 8: set hyperlink_url on cells 6..10 ("here")
        for col in 6..10 {
            if let Some(row) = t.grid.get_mut(0) {
                if let Some(cell) = row.get_mut(col) {
                    cell.hyperlink_url = Some(SharedText::from("https://osc8.example.com/page".to_string()));
                }
            }
        }
        let url = t.url_at(0, 7).expect("BL2754: OSC 8 hyperlink must be detected");
        assert_eq!(
            url, "https://osc8.example.com/page",
            "BL2754: OSC 8 hyperlink URL returned correctly"
        );
    }

    /// BL2754: OSC 8 hyperlinks span multiple cells with the same hyperlink_url,
    /// producing a single contiguous clickable region.
    #[test]
    fn bl2754_osc8_hyperlink_span_is_contiguous() {
        let mut t = state_with_text("AAAA BBBBB CCCCC");
        // Set OSC 8 on cells 5..10 ("BBBBB")
        for col in 5..10 {
            if let Some(row) = t.grid.get_mut(0) {
                if let Some(cell) = row.get_mut(col) {
                    cell.hyperlink_url = Some(SharedText::from("https://osc8.test/link".to_string()));
                }
            }
        }
        t.update_hovered_url(0, 7);
        let (row, start, end) = t.hovered_url.expect("BL2754: OSC 8 span must set hovered_url");
        assert_eq!(row, 0);
        assert_eq!(start, 5, "BL2754: OSC 8 span starts at first tagged cell");
        assert_eq!(end, 10, "BL2754: OSC 8 span ends after last tagged cell");
    }

    /// BL2754: scheme_allowed accepts http, https, ftp, ftps, mailto, file and www. prefixes;
    /// rejects javascript:, data: and unknown schemes.
    #[test]
    fn bl2754_scheme_allowed_accepts_valid_rejects_dangerous() {
        assert!(urls::scheme_allowed("https://safe.com"), "https allowed");
        assert!(urls::scheme_allowed("http://safe.com"), "http allowed");
        assert!(urls::scheme_allowed("ftp://files.com"), "ftp allowed");
        assert!(urls::scheme_allowed("mailto:user@example.com"), "mailto allowed");
        assert!(urls::scheme_allowed("file:///etc/hosts"), "file allowed");
        assert!(urls::scheme_allowed("www.example.com"), "www. prefix allowed");
        assert!(!urls::scheme_allowed("javascript:alert(1)"), "javascript: rejected");
        assert!(
            !urls::scheme_allowed("data:text/html,<h1>hi</h1>"),
            "data: rejected"
        );
        assert!(!urls::scheme_allowed("unknown:scheme"), "unknown scheme rejected");
    }
}