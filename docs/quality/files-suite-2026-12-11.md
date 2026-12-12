# Files test suite triage, 11 Dec 2026 (BL5588)

Full `sankasi-files` suite, default threads (24): the run completes, it does not run out of memory. The "memory allocation of 4294967296 bytes failed" line in the output is the `the_helper_has_a_memory_cap` sandbox test deliberately allocating 4 GiB inside a rlimited child process (`sandbox_tests.rs`); the child dies and the test passes, only its stderr is shared. `-- --test-threads=4` is not needed.

Result after this change: 2114 passed, 56 failed (before BL5588: 2074 passed, 96 failed at default threads; 94 in the BL5576 count).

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

## Still failing (55), with owner row

| Test | Class | Cause | Owner row |
|---|---|---|---|
| `bl1146_grid_drop_uses_the_painted_viewport_and_copies_into_the_highlighted_folder` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |
| `bl1146_real_drag_highlights_scrolled_list_and_grid_folders_beyond_normal_hover` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |
| `bl1165_cold_jpeg_and_png_reach_actual_grid_pixels_within_200ms` | needs investigation | thumbnail worker: production repaint / pending flag fails also when the test runs alone (timing or a real repaint bug) | BL1165 |
| `bl1165_modified_source_replaces_pixels_and_corrupt_image_stops_polling` | needs investigation | thumbnail worker: production repaint / pending flag fails also when the test runs alone (timing or a real repaint bug) | BL1165 |
| `bl1224_review0516_full_windows_keep_filenames_next_to_icons` | outdated | list rows are frosted cards: the ink scan sees the card, not the text (rewrite to measure text ink inside the card) | BL5290 / BL5285 |
| `bl1224_compact_active_search_paints_the_entered_query_at_fractional_scales` | real bug (design limit) | at 280-600 px the BL5206 toggle leaves no room for the 64 px search query and the hit pads of path and search overlap | BL5206 |
| `bl1224_real_directory_columns_fill_the_canvas_and_long_names_do_not_overpaint_metadata` | outdated | list rows are frosted cards: the ink scan sees the card, not the text (rewrite to measure text ink inside the card) | BL5290 / BL5285 |
| `bl1224_toolbar_controls_have_breathing_room_and_disjoint_hit_areas` | real bug (design limit) | at 280-600 px the BL5206 toggle leaves no room for the 64 px search query and the hit pads of path and search overlap | BL5206 |
| `bl1224_very_narrow_toolbar_keeps_actions_disjoint_and_renders_the_query` | real bug (design limit) | at 280-600 px the BL5206 toggle leaves no room for the 64 px search query and the hit pads of path and search overlap | BL5206 |
| `bl1224_wn1_window_decoration_has_no_app_title_or_controls` | outdated | window-button zone is not blank any more (sidebar toggle / glass header) | BL5206 |
| `bl1225_maximized_grid_paints_more_cards_without_stretching_and_hits_every_card_edge` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |
| `bl1225_painter_uses_fixed_sort_cells_and_right_aligns_different_size_values` | outdated | list rows are frosted cards: the ink scan sees the card, not the text (rewrite to measure text ink inside the card) | BL5290 / BL5285 |
| `bl1225_wider_column_view_exposes_more_fixed_width_columns` | outdated | column divider colour token changed | BL5290 |
| `bl1263_actual_row_animation_uses_brief_easing_and_live_reduced_motion` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl1263_sort_refresh_and_view_actions_keep_file_identity_and_top_anchor` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl1619_list_rows_paint_filename_and_metadata_with_their_roles_at_every_scale` | outdated | list rows are frosted cards: the ink scan sees the card, not the text (rewrite to measure text ink inside the card) | BL5290 / BL5285 |
| `a_marquee_over_a_ten_by_ten_grid_selects_exactly_the_covered_tiles` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |
| `the_focus_ring_is_3_px_solid_accent_in_high_contrast_and_the_normal_two_colour_ring_otherwise` | outdated | high-contrast ring is now an inset ring (BL5228) | BL5228 |
| `bl4948_glass_pass_keeps_the_canvas_on_the_acrylic_and_the_footer_backed` | outdated | the sidebar divider stroke was removed in favour of an 8 px clear gutter (BL5408) | BL5408 |
| `bl5044_glass_sidebar_divider_is_the_stronger_mix` | outdated | the sidebar divider stroke was removed in favour of an 8 px clear gutter (BL5408) | BL5408 |
| `bl5061_toolbar_and_sidebar_depth_at_wide_and_snapped_widths` | outdated | the sidebar divider stroke was removed in favour of an 8 px clear gutter (BL5408) | BL5408 |
| `bl646_real_clicks_move_a_rounded_shared_selection_at_native_scales` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `fx7_sidebar_width_is_one_token_driven_value_that_layout_follows` | outdated | the sidebar divider stroke was removed in favour of an 8 px clear gutter (BL5408) | BL5408 |
| `greyed_files_are_drawn_in_the_faint_token_when_a_dim_filter_is_set` | outdated | dim filter against the frosted card | BL5290 |
| `headless_gallery_at_1120x760_draws_52_to_72_px_tiles_with_12_to_16_px_gaps` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |
| `bl1927_find_becomes_visible_filter_chips_and_editing_a_chip_reruns_without_the_service` | flaky | timing assertion under parallel load; passes when run alone | BL1927 / BL1618 |
| `bl1221_review_0344_files_selection_corners_follow_the_row_container_inset` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl1224_real_sidebar_renders_normal_low_and_critical_capacity_states` | real bug | STORAGE rows are two-line 36 px content on a 28 px pitch (rows overlap); storage card needs its own row height | BL5285 |
| `bl1224_storage_capacity_tracks_are_six_pixels_and_proportional` | real bug | STORAGE rows are two-line 36 px content on a 28 px pitch (rows overlap); storage card needs its own row height | BL5285 |
| `bl1354_real_files_section_uses_tracked_uppercase_overline` | outdated | section headers and place tiles are flat symbolic on frosted glass (BL5206, BL5291, BL5313) | BL5206 / BL5313 |
| `selected_place_has_a_marker_and_no_ring_until_the_keyboard_is_used` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl2415_collapsed_strip_shows_a_storage_ring_with_track_and_accent_arc` | real bug | STORAGE rows are two-line 36 px content on a 28 px pitch (rows overlap); storage card needs its own row height | BL5285 |
| `bl387_private_udisks_plug_mount_eject_and_idle_sidebar_pixels` | real bug | STORAGE rows are two-line 36 px content on a 28 px pitch (rows overlap); storage card needs its own row height | BL5285 |
| `bl4250_rendered_sidebar_tiles_are_flat_fill_colourful_and_without_gloss` | outdated | section headers and place tiles are flat symbolic on frosted glass (BL5206, BL5291, BL5313) | BL5206 / BL5313 |
| `bl589_real_directory_has_32px_hits_plain_rows_and_rounded_shared_selection` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl607_full_frame_places_storage_corners_keep_global_phase_through_alpha_matte` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl636_actual_card_corners_follow_continuous_coverage_on_the_native_grid` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl636_selection_and_hover_never_leave_fragments_at_either_container_boundary` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl636_places_and_storage_have_antialiased_clipped_corners_at_fractional_scales` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `selected_drive_row_is_drawn_where_it_is_clicked` | outdated | section gap / drive-row geometry changed with the 28 px rows and BL5291 grouping; the storage rows overlap (see real bugs) | BL5285 / BL5291 |
| `bl681_sidebar_items_use_8px_corner_radius` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `drawn_over_a_busy_backdrop_the_pill_is_accent_and_has_no_outline` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl636_selected_row_has_concentric_inner_corners` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl696_each_drive_has_its_own_label_free_text_and_bar` | real bug | STORAGE rows are two-line 36 px content on a 28 px pitch (rows overlap); storage card needs its own row height | BL5285 |
| `bl697_selected_row_corners_are_anti_aliased` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `text_icons_and_the_selection_pill_keep_their_alpha_on_the_transparent_sidebar` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl1126_rendered_icon_centres_at_tiled_normal_and_maximized_widths` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |
| `bl1126_rendered_long_labels_stay_centred_below_each_icon` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |
| `rows_use_the_shared_hover_wash_and_selected_row` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl4016_the_size_text_starts_within_8_px_of_the_name_cell_in_the_rendered_list` | outdated | list rows are frosted cards: the ink scan sees the card, not the text (rewrite to measure text ink inside the card) | BL5290 / BL5285 |
| `bl5219_dark_theme_filename_and_metadata_contrast_on_bright_wallpaper` | real bug | dark filename ink contrast 1.63:1 against a bright wallpaper backdrop (needs 4.5:1) | BL5219 |
| `bl646_pointer_selected_row_keeps_opaque_role_and_round_corners` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl681_hover_pill_is_subtle_rounded_and_selection_wins` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `bl989_unified_selection_colour_and_radius_across_views` | outdated | selection / hover is a translucent glass capsule with a rim (BL5411), not the opaque selected_row_solid_bg these tests sample | BL5411 |
| `grid_click_returns_entry_at_cell` | outdated | grid cards are 200x138 Large by default and the card list moved (BL5285 / BL5290); fixtures assume 160 px cards | BL5285 |

## Failing now but not in the original 94

- `bl1618_tests::bl1618_100k_first_viewport_is_ready_at_once_and_ui_never_blocks_16ms`

## Real bugs found and fixed by this triage

- `ToggleSidebar` was a no-op in `controls::perform` (now performs the toggle; main.rs no longer duplicates it).
- The sidebar `click()` stepped Collections rows by 36 px while they are drawn 28 px apart, and every place, network and collection row registered a 36 px hit rect and painted a 36 px selection over its neighbours (BL5285 migration was incomplete).
- The sidebar toggle hamburger glyph sat in the upper half of its button and touched the focus ring (now centred).
- The top-bar bl5247 live test spawned the bar with the host HOME (now a temp HOME).
- Path bar overlapped the Up button and the breadcrumb could be clipped at 800 px (BL5576).

## Real bugs still open

- STORAGE rows: two-line 36 px content on a 28 px pitch, so the drive rows overlap (sidebar.rs `storage_row_at`, the storage draw loop and `card_height`); needs its own row height. Owner BL5285.
- Toolbar at 280-600 px: the BL5206 toggle leaves no room for the search query and hit pads overlap. Owner BL5206 (design decision: hide the toggle or fold into the overflow menu).
- bl5219: dark filename text has 1.63:1 contrast over a bright wallpaper. Owner BL5219.
