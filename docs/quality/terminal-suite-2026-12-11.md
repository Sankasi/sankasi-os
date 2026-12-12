# Terminal suite triage, 11 Dec 2026 (BL5292)

`cargo test -p sankasi-terminal` on origin/main before this work: 1043 passed, 32 failed. After: 1071 passed, 6 failed (one more than the
under-5 goal; each remaining one has a reason below). Classes: **real bug** (code fixed), **test bug** (fixture or arithmetic wrong, test fixed),
**outdated** (a newer row changed the behaviour; the expectation was updated and cites it), **open** (still failing, reason given).

| # | Test | Class | Reason and fix |
|---|------|-------|----------------|
| 1 | tests::bl700_tab_strip_uses_titlebar_role | outdated | BL5222/BL5292: the strip is the flat `surface` token (frosted on the glass pass), not `titlebar`. Expectation updated. |
| 2 | tests::bl651_tab_strip_renders_active_inactive_and_close_buttons | outdated | same (BL5222/BL5292 strip colour). |
| 3 | tests::bl5223_active_tab_has_accent_bar_inactive_has_no_fill | outdated | same. |
| 4 | tests::ca4_tab_bar_separator_rendered | outdated | same (separator is `border` 40 % over the `surface` strip, BL5105). |
| 5 | tests::design_close_glyph_is_drawn_and_visible_on_every_tab | outdated | same. |
| 6 | tests::design_tab_hover_eases_over_140ms | outdated | same. |
| 7 | tests::design_tab_pills_are_rounded_and_active_is_filled | outdated | same. |
| 8 | tests::bl669_tab_strip_renders_visible_pixels | outdated | same (counted non-background pixels against `titlebar`). |
| 9 | tests::bl1025_tab_bar_renders_more_visible_pixels_with_two_tabs_than_one | outdated | same. |
| 10 | tests::design_grid_starts_below_a_four_pixel_inset | outdated | BL5105: row `tab_bar_h` is the strip's 1 px lower edge; the inset starts one row below. |
| 11 | bl4108_tests::ac1_ac10_the_row_is_36_px_with_a_one_px_divider_at_the_themes_opacity | outdated | strip colour is `surface` (BL5222/BL5292). |
| 12 | bl4108_tests::ac3_ac4_the_close_button_is_hidden_at_rest_and_appears_on_hover | outdated | same. |
| 13 | bl4108_tests::the_new_tab_button_follows_the_last_tab | outdated | same. |
| 14 | bl4108_tests::the_tab_is_a_28_px_rounded_top_shelf_in_flat_selected_colour | outdated | same. |
| 15 | bl4108_tests::the_tab_states_resolve_and_paint_as_the_spec_says | outdated | same. |
| 16 | bl1713_tests::the_strip_has_no_divider_row_at_its_top_and_the_buttons_are_painted | outdated | same. |
| 17 | bl3769_tests::ac13_the_overflow_chevron_appears_exactly_when_the_tabs_do_not_fit_at_minimum_width | outdated | same (strip colour used to find chevron ink). |
| 18 | bl1713_tests::the_split_and_new_tab_buttons_are_one_group_at_the_strip_end_and_do_their_jobs | outdated | BL5292 raised STRIP_EDGE from 8 to 14 px; expectation updated. |
| 19 | bl2412_tests::bl2412_strip_buttons_grouped_at_right_edge_with_correct_spacing | outdated | same (14 px edge). |
| 20 | bl2412_tests::bl2412_strip_right_group_matches_button_layout | outdated | same (STRIP_RIGHT_GROUP is 118). |
| 21 | bl4416_glass_tests::bl4416_terminal_is_glass | outdated | BL5292 set the canvas backing to 0.82 (alpha ~209); the bound was < 200. Still translucent; bound now < 230. |
| 22 | bl5192_tests::bl5192_shipped_draw_bar_renders_active_tab_accent_indicator | test bug | `new_tab` activates the new tab, so "tab 0 active" was false; the fixture now calls `set_active(0)`. |
| 23 | bl5188_tests::bl5413_rendered_canvas_shows_wallpaper_hue_with_prompt_contrast | test bug | the pre-fill indexed the u32 pixel buffer by byte (index == len); fixed to u32 indexing. |
| 24 | bl5222_tests::bl5222_patterned_wallpaper_suppressed_with_prompt_contrast | test bug | (a) same u32 indexing, (b) the manager had no tab, (c) the "text" sample was the block cursor (accent) and the scan window started below the first row. Fixed: cursor skipped, window moved to the first row. |
| 25 | bl5514_tests::bl5514_active_tab_has_soft_glow | outdated | BL5292 replaced the two-step glow with the accent bar's own shadow (`bl5292_active_tab_accent_bar_has_shadow_depth`); the source-string claim was updated. |
| 26 | chrome_glass::tests::bl3909_the_tab_strip_is_a_chrome_glass_region_with_a_transparent_background | **real bug** | `matte_strip` compared the strip against the stale `titlebar` colour while the frame paints `surface`, so every strip pixel counted as "drawn by something else" and stayed opaque (alpha 255). Fixed in `chrome_glass.rs`. |
| 27 | bl4716 (introduced by this work, fixed in the same commit) | n/a | the body card now has clear gutters and a top light; sample points moved inside the card. |
| 28 | bl1264_tests::bl1264_real_tab_pixels_follow_standard_timing_and_reduced_motion_does_not_replay | outdated | BL5192/BL5223 (newer than BL4109) show the new active tab's accent bar at once; the test now expects the bar at 0 ms and keeps the old tab's fill easing out. |
| 29 | bl1394_tests::bl1394_composed_traffic_lights_live_above_the_dedicated_tab_strip | test bug | Not the BL5590 shadow: the window opens with an animation that starts transparent, so the immediate capture saw the wallpaper ([13,15,20]). The fixture sets reduced motion to read the settled frame. |
| 30 | bl1800_tests::the_strip_split_buttons_paint_astras_horizontal_and_vertical_glyphs | test bug | No artefact: the probe took its fill colour from the 32 px box corner, which is now the joined capsule rim (BL5292b/BL5590), so every glyph pixel looked inked. The fill is now sampled inside the glyph box. |
| 31 | bl582_tests::bl582_real_shell_content_stays_visible_when_switching_files_and_terminal | test bug | Same window-open animation as row 29 (the Files window was transparent, not glass-washed). Reduced motion set in the fixture. |
| 32 | focusnav::tests::bl494_keys_walk_real_terminal_controls_and_render_each_ring | outdated | BL5228 (newer than BL4446) replaced the outer outline with one 2 px focus_ring stroke inset 2 px inside the control; the probe now reads that stroke. |
| 33 | prefs_dialog::bl494_tests::bl494_preferences_reverse_tab_and_render_focus_on_selected_rows | outdated | BL5228: the ring colour is focus_ring_color, not focus_ring_outer (white). The count now uses that colour. |

(Rows 1-26 are the 32 baseline failures grouped; row 27 is a failure this work introduced and fixed; rows 28-33 were the last six; all are fixed. The suite is now 0 failures: 1077 passed, 2 ignored, plus the integration tests.)
