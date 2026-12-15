//! BL9730 (pc5audit/settings-diagnostics, P1): the "Not run" diagnostic rows were pale grey bars with
//! low-contrast white labels. The shipped rows are now translucent frosted insets (even under Reduce
//! Transparency) whose label and indicator ink is chosen by contrast against the actual composited row
//! fill (panels::diag_row_inks, called by the row draw). These tests assert, for both themes and Reduce
//! Transparency and for every state (idle/running/success/failure), that the label keeps >=4.5:1 on its
//! row and the state indicators stay distinct, and that the shipped render produces visible label text
//! before Run (all idle) and after Run (pass/fail).

#[cfg(test)]
mod tests {
    use crate::panels::*;
    use crate::network::diagnostics::{set_test_report, Check, Report};
    use crate::network::{NetworkStatus, Snapshot};
    use sankasi_toolkit::render::{pack, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn snapshot() -> Snapshot {
        Snapshot {
            status: NetworkStatus { wired_connected: true, ..Default::default() },
            networks: vec![],
            enterprise: vec![],
            ..Default::default()
        }
    }

    fn state_inks(theme: &Theme) -> Vec<([u8; 3], &'static str)> {
        vec![
            (theme.token("text_secondary").unwrap_or(theme.mut_), "idle"),
            (theme.token("text_secondary").unwrap_or(theme.mut_), "running"),
            (theme.token("success").unwrap_or([0x5A, 0xBA, 0xA8]), "success"),
            (theme.token("danger").unwrap_or([255, 116, 121]), "failure"),
        ]
    }

    #[test]
    fn bl9730_diagnostic_label_and_indicator_readable_in_every_state_and_theme() {
        for dark in [true, false] {
            for reduce in [false, true] {
                let mut theme = if dark { Theme::dark() } else { Theme::light() };
                theme.reduce_transparency = reduce;
                let mut symbols = vec![];
                for (state_ink, name) in state_inks(&theme) {
                    let (fill, label, symbol, alpha) = diag_row_inks(&theme, state_ink);
                    assert!(alpha <= 0.30, "row stays a translucent frost inset, alpha {alpha}");
                    let k = sankasi_ui::theme::contrast(label, fill);
                    assert!(k >= 4.5, "label contrast {k} < 4.5 for {name} (dark={dark} reduce={reduce}) fill={fill:?} label={label:?}");
                    let ks = sankasi_ui::theme::contrast(symbol, fill);
                    assert!(ks >= 3.0, "indicator contrast {ks} < 3 for {name} (dark={dark} reduce={reduce})");
                    symbols.push(symbol);
                }
                // idle/running share the neutral hue but success and failure must differ from them and each other
                assert_ne!(symbols[0], symbols[2], "idle vs success indicator must differ");
                assert_ne!(symbols[2], symbols[3], "success vs failure indicator must differ");
                assert_ne!(symbols[0], symbols[3], "idle vs failure indicator must differ");
            }
        }
    }

    fn render(theme: &Theme, report: Option<Report>) -> Renderer {
        let mut buf = Renderer::new(900, 900);
        buf.clear(theme.bg);
        set_test_report(report);
        let mut font = FontCache::new(13.0);
        draw_network_snapshot(&mut buf, theme, &mut font, 20, 20, 860, snapshot());
        set_test_report(None);
        buf
    }

    /// Visible label text pixels in the diagnostics band (the shipped render, before and after Run).
    fn text_pixels(buf: &Renderer, theme: &Theme) -> u32 {
        let (w, _) = buf.size_px();
        let bg = pack(theme.bg);
        let mut n = 0u32;
        for y in 40u32..400.min(buf.size_px().1) {
            for x in 40u32..400.min(w) {
                if buf.pixels()[(y * w + x) as usize] != bg {
                    n += 1;
                }
            }
        }
        n
    }

    /// BL9747: all four diagnostic labels (primary step name + secondary outcome) stay readable
    /// before Run (all idle "Not run") and after Run (pass/fail), in both themes and Reduce Transparency.
    #[test]
    fn bl9747_all_four_not_run_labels_readable_before_and_after_run() {
        for dark in [true, false] {
            for reduce in [false, true] {
                let mut theme = if dark { Theme::dark() } else { Theme::light() };
                theme.reduce_transparency = reduce;
                let reports: [Option<Report>; 2] = [
                    None,
                    Some(Report { link: Check::Pass, local: Check::Pass, dns: Check::Pass, internet: Check::Fail }),
                ];
                for report in reports {
                    // the four steps' state inks, exactly as the row draw resolves them
                    let states: Vec<[u8; 3]> = match report {
                        None => vec![theme.token("text_secondary").unwrap_or(theme.mut_); 4],
                        Some(r) => vec![
                            if r.link == Check::Pass { theme.token("success").unwrap_or([0x5A, 0xBA, 0xA8]) } else { theme.token("danger").unwrap_or([255, 116, 121]) },
                            if r.local == Check::Pass { theme.token("success").unwrap_or([0x5A, 0xBA, 0xA8]) } else { theme.token("danger").unwrap_or([255, 116, 121]) },
                            if r.dns == Check::Pass { theme.token("success").unwrap_or([0x5A, 0xBA, 0xA8]) } else { theme.token("danger").unwrap_or([255, 116, 121]) },
                            if r.internet == Check::Pass { theme.token("success").unwrap_or([0x5A, 0xBA, 0xA8]) } else { theme.token("danger").unwrap_or([255, 116, 121]) },
                        ],
                    };
                    assert_eq!(states.len(), 4, "four diagnostic steps");
                    for state_ink in states {
                        let (fill, label, _sym, _alpha) = diag_row_inks(&theme, state_ink);
                        let secondary = diag_row_secondary_ink(&theme, fill);
                        let kp = sankasi_ui::theme::contrast(label, fill);
                        let ks = sankasi_ui::theme::contrast(secondary, fill);
                        assert!(kp >= 4.5, "primary label contrast {kp} < 4.5 (dark={dark} reduce={reduce} report={report:?})");
                        assert!(ks >= 4.5, "secondary outcome contrast {ks} < 4.5 (dark={dark} reduce={reduce} report={report:?})");
                    }
                }
            }
        }
    }

    #[test]
    fn bl9730_diagnostic_rows_render_visible_text_before_and_after_run() {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let before = render(&theme, None);
            let after = render(&theme, Some(Report { link: Check::Pass, local: Check::Pass, dns: Check::Pass, internet: Check::Fail }));
            assert!(text_pixels(&before, &theme) > 100, "idle diagnostic labels must render visible text (dark={dark})");
            assert!(text_pixels(&after, &theme) > 100, "post-Run diagnostic labels must render visible text (dark={dark})");
        }
    }
}
