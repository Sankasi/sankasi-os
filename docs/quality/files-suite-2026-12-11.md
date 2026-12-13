# Files test suite triage, 11 Dec 2026 (BL5588)

Full `sankasi-files` suite, default threads (24): the run completes, it does not run out of memory. The "memory allocation of 4294967296 bytes failed" line in the output is the `the_helper_has_a_memory_cap` sandbox test deliberately allocating 4 GiB inside a rlimited child process (`sandbox_tests.rs`); the child dies and the test passes, only its stderr is shared. `-- --test-threads=4` is not needed.

Result after the 12 Dec batches (acctA-C5): 2224 passed, 3 failed (before BL5588: 2074 passed, 96 failed at default threads; 94 in the BL5576 count; 65 at the start of the C5 triage).

Classes: **real bug** (product code was wrong), **outdated** (a newer row changed the behaviour; expectation updated or listed with that row), **flaky**, **needs investigation**.

## Fixed (39)

| Test | Class | Cause | Row |
|---|---|---|---|
| `bl1205_scrolling_reveals_network_controls_without_covering_title_or_footer` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `bl1225_every_pixel_of_each_32px_row_hits_the_painted_entry` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl1232_every_pixel_of_36px_row_hits_the_painted_entry` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl1232_list_row_height_is_36px_for_breathing_room` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl1619_role_table_matches_the_spec_exactly` | outdated | metadata role 12/18/500, filename weight 600 | BL5290 / BL5185 |
| `bl1622_a11y_text_at_200_percent_keeps_every_control_inside_the_window_and_clickable` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `every_context_menu_item_toolbar_button_and_shortcut_resolves_to_a_registry_command` | real bug | Act::ToggleSidebar did nothing in controls::perform (only the mouse path in main.rs toggled the sidebar) | BL5206 |
| `the_inspector_shows_friendly_values_and_with_show_raw_the_exact_ones_and_remembers_the_choice` | real bug (test) | the nanosecond mtime of the fixture was dropped in the warnings sweep | BL4845 |
| `bl2632_thumbnail_sizes_give_the_grid_small_medium_and_large_tiles` | outdated | default grid tile is Large (64 px icon) | BL5285 |
| `bl4884_density_cycle_steps_three_tiers` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl5128_documents_sidebar_draws_folder_artwork` | outdated | place icons are flat -symbolic glyphs, Documents hue blue | BL5206 / BL5291 / BL5128 |
| `bl5128_documents_uses_render_color_svg_data` | outdated | place icons are flat -symbolic glyphs, Documents hue blue | BL5206 / BL5291 / BL5128 |
| `trash_sidebar_menu_has_empty_trash_and_it_opens_the_same_sheet` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `files_focus_ring_uses_4px_radius_consistently` | outdated | keyboard ring is a 2 px stroke inside the control in the focus_ring colour | BL5228 / BL5418 |
| `bl990_focus_ring_appears_on_keyboard_tab_but_not_on_pointer_click` | outdated | keyboard ring is a 2 px stroke inside the control in the focus_ring colour | BL5228 / BL5418 |
| `bl990_focus_ring_radius_matches_platform_constant_across_controls` | outdated | keyboard ring is a 2 px stroke inside the control in the focus_ring colour | BL5228 / BL5418 |
| `bl990_focus_ring_width_is_2px_on_toolbar_sidebar_and_list_controls` | outdated | keyboard ring is a 2 px stroke inside the control in the focus_ring colour | BL5228 / BL5418 |
| `bl494_tab_order_matches_the_rendered_controls_and_survives_redraw` | outdated | keyboard ring is a 2 px stroke inside the control in the focus_ring colour | BL5228 / BL5418 |
| `tab_walks_forward_shift_tab_back_and_the_ring_is_drawn_inside_the_focused_control` | outdated | keyboard ring is a 2 px stroke inside the control in the focus_ring colour | BL5228 / BL5418 |
| `every_test_that_spawns_a_client_sets_its_own_home_and_xdg_config_home` | real bug | top-bar bl5247 live test spawned the bar with the host HOME | BL5247 |
| `bl226_sidebar_has_recent_and_starred_places` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `collections_section_lists_saved_searches_and_smart_collections_with_counts_and_clicks_reach_them` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `bl4030_the_network_header_is_one_section_gap_under_the_row_before_it` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `bl4030_the_place_icons_are_single_tone_at_scale_2` | outdated | place icons are flat -symbolic glyphs, Documents hue blue | BL5206 / BL5291 / BL5128 |
| `bl4085_hue_for_place_maps_folder_types_correctly` | outdated | place icons are flat -symbolic glyphs, Documents hue blue | BL5206 / BL5291 / BL5128 |
| `bl4709_standard_row_geometry_is_shared` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `bl5206_all_places_use_flat_symbolic_icons` | outdated | place icons are flat -symbolic glyphs, Documents hue blue | BL5206 / BL5291 / BL5128 |
| `bl3964_history_and_utilities_labels_head_their_groups_with_a_12px_top_margin` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `bl3964_row_hit_testing_follows_the_labels` | real bug / outdated | sidebar rows: click() stepped collection rows by 36 and hit rects and selection were 36 px over a 28 px pitch (BL5285 migration incomplete); tests hardcoded 36 | BL5285 |
| `bl608_toolbar_click_regions_unchanged` | outdated | Back/Forward/Up moved right of the sidebar toggle | BL5206 |
| `bl2037_typography_roles_match_the_spec_table` | outdated | metadata role 12/18/500, filename weight 600 | BL5290 / BL5185 |
| `bl1356_files_dense_row_pitch_is_measured_from_selection_pixels` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl1768_compact_is_a_smaller_step_at_every_scale` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl1768_row_height_at_100_is_26_through_the_function` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl1768_row_height_scales_at_125_and_150` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl1768_scale_is_clamped_to_the_toolkit_range` | outdated | list row is 28 px (docs/design/files-icons.md 4.1) | BL5285 |
| `bl3446_dialog_width_is_480` | outdated | shared surface scrim and soft dialog shadow; source-grep tests counted their own strings | BL5567 |
| `bl5014_primary_button_inks_use_accent_fg` | outdated | shared surface scrim and soft dialog shadow; source-grep tests counted their own strings | BL5567 |
| `bl5567_no_black_scrim_in_view_rs` | outdated | shared surface scrim and soft dialog shadow; source-grep tests counted their own strings | BL5567 |

## Fixed 12 Dec (acctA-C5, 65 to 3)

Real bugs: nav-button press fill lost since BL5155; the Sort segment had no hover or press fill of its own once it joined the view-cycle capsule (BL5290); STORAGE drive rows overlapped (own 36 px pitch, `STORAGE_ROW_H`) and drew a 24 px colourful tile against BL5285's flat 16 px symbol; the selection capsule rim poked past its rounded corners; the Large grid tile's label overlapped its 64 px icon; the selected sidebar row was a 16 px strip; `glass_control` panicked in `f32::clamp` (min > max by rounding) on a control as narrow as its radius at fractional scales (crates/sankasi-toolkit/src/glass.rs).
Outdated expectations updated, each citing the newer row: BL5285 (28 px rows, Large 200 px grid tile), BL5291 (Favourites/Locations/Tools groups, Caption headings, 44 px headers), BL5408 (no sidebar divider), BL5411 (translucent selection capsule), BL5165/BL5164 (frosted cards are compositor regions, no painted card face or arc), BL5155 (glass capsule fields), BL5228/BL5418 (2 px focus ring in focus_ring_color), BL5152 (no column dividers), BL5566 (gallery checkbox column), BL5567 (shared dialog surface), BL5206/BL5285 (no icon tile), BL5290 (rows and metadata ink sit on the frosted card). Helpers: `px_near` (card tint within a few levels), `sidebar::capsule_over` (the capsule blend over a backdrop).

## Still failing (3): known design limit

At 280-600 px the BL5206 sidebar toggle leaves no room for the 64 px search query and the path and search hit pads overlap:
- `bl1224_compact_active_search_paints_the_entered_query_at_fractional_scales`
- `bl1224_very_narrow_toolbar_keeps_actions_disjoint_and_renders_the_query`
- `bl1224_wn1_window_decoration_has_no_app_title_or_controls` (the window-button zone now carries the glass header, so it is not blank)

Owner BL5206 (design decision: hide the toggle or fold it into the overflow menu). Kept failing on purpose rather than forced.

## Flaky under load (pass alone, did not fail in the last full run)

`bl3180_followup_the_dialog_grows_from_96_percent...` and `bl1927_find_becomes_visible_filter_chips...`.

## Real bugs still open

- Toolbar at 280-600 px (the design limit above).

## BL9045 triage of the 19 failures (acctA-C3, 12 Dec 2026)

Context: the 12 Dec count of "3 failed" was out of date; the unmodified tree at BL9040 had 19 failures (lib 19 plus a few integration targets). Run: `sankasi-files` default threads, `--no-fail-fast`, on the build host (about 3 minutes). Result after this batch: 2251 passed, 5 failed (the 3 BL5206 design-limit ones, `bl1205`, and `bl1224_real_directory`), 1 ignored. Classes as above.

### Fixed in BL9045

| Test | Class | Cause | Fix / row |
|---|---|---|---|
| `bl2633_open_with_lists_apps_with_a_default_badge_and_set_default_changes_it` | real bug | Set Default drew BL5155's grey glass body under its white accent_fg label (white on grey, no primary affordance) | properties_view.rs draws `draw_button_primary` (accent) |
| `bl2635_conflicts_ask_one_by_one...` (Keep Both) | real bug | same, extract_ui.rs `Style::Primary` | `draw_button_primary` |
| `bl2635_the_password_dialog_is_360_by_200...` (Extract) | real bug | same | `draw_button_primary` |
| `bl9020_the_list_card_is_the_compositor_card_and_holds_the_first_row` | real bug | the card the view painted started 16 px inside the compositor card region on the left, 8 px below and 12 px above its top and bottom margins (a second edge inside the frost) | `view::list_card_for_view` (x-16, y+8, h-20); the view and the test use it |
| `bl4892_status_bar_clearance_at_every_scale_and_tiled_width` | outdated | the band above the footer is the card/gutter now (BL5290/BL5508, card ends 12 px above the footer), not the window colour | band must hold a single colour (its most common one) |
| `control_clicks::review_the_list_has_a_clear_bottom_edge_above_the_status_bar` | outdated | BL5309 removed the 1 px hairline at the footer top on purpose | asserts the card tint stops above the footer, with a clear gutter |
| `bl1245_rendered_header_has_two_levels_and_a_clickable_first_file_row` | outdated | BL5290's 16 px section gap puts the heading level at y 44..72 (was 36..68) | range 36..76 |
| `bl3908_section_gap_is_12`, `bl3908_hdr_y_uses_section_gap` | outdated | BL5290 raised `SECTION_GAP` to 16 | expect 16 / 116 |
| `bl4030_icon_name_mapping_exists`, `bl4030_icons_are_flat_single_tone`, `bl4030_network_uses_standard_spacing_when_storage_hidden` (integration, source greps) | outdated | names now carry `-symbolic`, comments reworded, the rule lives in `network_header_y` | greps follow the current source |
| `bl4219_list_columns_returns_trailing_end`, `bl4219_uses_space_2_for_trailing_inset` | outdated | `list_columns` is a wrapper; the inset and the five-element return live in `list_columns_with` | anchor on `list_columns_with` |
| `bl4248_secondary_text_returns_secondary_token` | outdated | a long comment precedes the body, the 300-byte window missed it | searches the whole function |
| `bl5309_secondary_text_uses_6_0_contrast_target` | outdated | BL5313 (loop 17, landed after the baseline) raised the target to 7.0 | expects 7.0 |
| `bl636_selected_row_has_concentric_inner_corners`, `bl989_unified_selection_colour_and_radius_across_views` | outdated | `capsule_over` still used the 0.18 / 0.14 selection alpha; BL5290 raised it to 0.28 / 0.22 | helper follows `draw_selected_row` |
| `gallery::tests::checkbox_shows_on_hover_and_toggles_selection_without_opening`, `columns_fit_the_width_and_hits_find_tile_and_checkbox` | outdated | BL5566 moved the checkbox to a leading column centred on the tile | click at the centred position |
| `gallery::tests::headless_gallery_at_1120x760...` | outdated | BL5290 removed the list card inset, so ink starts at x 0; the rule that matters is the first tile starting PAD in | asserts `ox >= PAD` |

Also fixed by BL9040 (not counted above): the Documents icon (`bl5128_*`, `bl4030_the_place_icons...`, `bl5206_all_places...`) and the icons-only collapsed strip.

### Still failing (5)

- `bl1224_compact_active_search_paints_the_entered_query_at_fractional_scales`, `bl1224_very_narrow_toolbar_keeps_actions_disjoint_and_renders_the_query`, `bl1224_wn1_window_decoration_has_no_app_title_or_controls`: the BL5206 design limit above (owner BL5206); unchanged.
- `bl1205_scrolling_reveals_network_controls_without_covering_title_or_footer`: **real bug, open.** `Sidebar::content_height` assumes the storage card is drawn; without extra drives it is not, so the scroll limit runs past the last Network row and it can scroll out of the viewport (`NetworkOpen` is no longer registered at the end of the scroll). A prototype using `network_header_y` for that case did not make the test pass (the fixture also adds quick-access bookmarks), so it was reverted; needs its own pass with the Window fixture. It failed in the unmodified tree too (it passed once, by accident of geometry, while the 45 px gap prototype was applied).
- `bl1224_real_directory_columns_fill_the_canvas_and_long_names_do_not_overpaint_metadata`: **real bug, open.** At 480 px wide 39 to 49 px of filename-coloured ink land past the Size cell's left edge (the Name cell text is not clipped to its cell at that width). Fails in the unmodified tree.

### BL9049 (acctA-C3): the two open real bugs

- `bl1205_scrolling_reveals_network_controls_without_covering_title_or_footer`: fixed. `Sidebar::network_header_rel_y` is now the one place the NETWORK header's y is computed (storage block only with extra drives, collections, places); `draw` takes it (with a debug assertion against its old local computation) and `content_height` takes the last Network row's bottom from it, so the scroll limit and the painter cannot diverge.
- `bl1224_real_directory_columns_fill_the_canvas_and_long_names_do_not_overpaint_metadata`: **not a product bug** (the BL9045 note above called it one; that diagnosis is withdrawn). The "overpaint" was the Size cell's own digits: filenames are drawn in `primary_text` and the metadata ink is tuned to 7:1 (BL5313), so both are within 24 levels of `theme.fg`, which the test used to find filename ink. The Name cell is already clipped to its column (`fit_cell_text` to `name_end - name_x - 16`). The test now looks for pixels of exactly the filename colour and asserts it differs from the metadata colour.
- Still failing, documented above: the three BL5206 narrow-toolbar tests (`bl1224_compact_active_search...`, `bl1224_very_narrow_toolbar...`, `bl1224_wn1_window_decoration...`).

- Flaky under load, passes alone: `workflows_tests::bl2108_cancel_sets_flag_and_records_cancelled_in_history` (failed once in the full run with an empty transfer history, passed twice alone; a race with the worker thread).
