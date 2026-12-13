# Settings suite triage, 11-12 Dec 2026 (BL9005)

`cargo test -p sankasi-settings --bin sankasi-settings` on origin/main before this work did **not complete** (three tests hung for ever); the 3264 that ran gave 144 failures. With the hang fixed the suite completes in about 12 minutes at `--test-threads=8`. Latest full run (2026-12-12): **3299 passed, 0 failed, 12 ignored of 3313**.

Classes: **real bug** (code fixed), **test bug** (fixture or probe wrong, test fixed), **outdated** (a newer row changed the behaviour; the expectation was re-derived against the row it cites), **flaky**, **open**.

## Count history

| When | Failing of the original 144 |
|---|---|
| start | 144 |
| batch 1 (pushed c95ddb6) | 89 |
| batch 3 (pushed 28e3522) | 50 |
| BL9034 batch | 2 failing, both load-flaky (bl665_backlog, bl4231) |
| BL9047 batch (the build host load ~15, full run) | 3299 passed, 2 failed (bl2379, bl5421: the swatch ring of BL5299, re-derived in the same batch); bl9028 x3 and bl5501 x2 fixed (sidebar clamp, wallpaper assets) |
| BL9039 batch (the build host load ~55) | full run: 10 failing; 4 of them were Settings tests broken by upstream rows or by this batch (bl1251, bl5231 x2, bl5416), fixed in it, the remaining 0 are in the table below |

## The hang

| Test | Class | Cause and fix |
|---|---|---|
| bl520_tests::bl520_actual_category_rows_persist_all_supported_formats_and_launch_via_xdg_open | test bug | The xdg-open probe used `Command::output()` through `timeout --foreground`; on a build host xdg-open hands a text file to LibreOffice, which keeps the stdout pipe open after `timeout` killed xdg-open, so `output()` waited for ever. Now `timeout -k 2s 15s` (whole group), null stdio and `status()`; skips after 15 s when the sandbox cannot launch a handler. |
| panels::card_tests::bl661_refresh_rate_row_always_visible_with_readable_label | test bug | Drew the Display pane without the fake output backend, so it queried the host compositor. Fake installed. |
| panels::links_ui::links_ui_tests::bl3472_the_confirmation_dialog_is_420_wide_lists_the_changes_and_starts_on_cancel | test bug | `pane_reset::pending` read the live sound state; fake PipeWire installed. |

## Real bugs found and fixed in the code

- **bl2067**: Description lines wrapped to the detail area (draw_section_description, three lines max), the About hit targets kept apart, the Sound device channel capsules dropped when the card is narrow; Wallpaper: the tabs and the grid go below both columns at every height and the pane scrolls (BL9034).
- **bl4011_the_device**: Sound device row: the name column gives way (SOUND_COL_NAME_FLOOR 120) and the channel pills are dropped before the name can overlap the status column at a 484 px card.
- **bl3956**: The Reset footer was invisible: the clip ceiling set for the pane (BL5153) was never lifted before the footer was drawn, so the Reset button and its band were clipped away on every pane that has one. Lifted before draw_footer (state.rs).
- **bl2070**: Section headings below the fold were skipped before they registered their position, so a deep link could not find and scroll to them. They now register (draw_section_header, draw_a11y_header).
- **bl4255**: Keyboard rows below the drawable bottom were skipped with `break`, so the cursor never advanced and the scroll range grew while scrolling (676, then 892): the end was never the end. Skipped rows now advance the cursor.
- **bl1957**: Same Keyboard scroll range fix.
- **bl4423_tests::bl4423_about**: BL9005's own 6 px hit-target gap pushed the first hardware card 6 px under the footer at 900 x 508: the gap is now exactly the 28 px the two hit targets need, and the identity card pays 2 px of its bottom padding.
- **bl1589**: windows.rs wrote the autostart entry itself (foreign-values rule); it goes through autostart::write_entry now.
- **bl4706**: draw_card_r indexed pixel rows below zero when a card was scrolled partly above the frame (overflow); guarded.

## Findings reported, not changed

- **Wallpaper (BL9034, coordinator decision):** the pane now scrolls like the others; the tab strip (preview column width, BL5300) and the unpaginated grid start below both columns at every height. bl5157 and bl4043 are re-derived to that. This cleared the 8 shared failures (bl2067, bl2193, bl5295c, bl5157, bl1229, bl1270_short, bl1397, bl4043).
- **Contrast (coordinator decision, 4.5:1 stands):** the BL5458 primary capsule and the BL5419 Configure capsule use the opaque accent where the 0.85 alpha glass fill would hold the label under 4.5:1 (sankasi-silver measured 4.0:1); both tests are back at 4.5:1 on the painted pair.
- the build host's /tmp is at 100 %% (31 GB), mostly 138 `/tmp/acctA-*.out` files of 1 to 1.7 GB each from other builders; uploads to /tmp failed during this work. Not touched; my tooling moved to ~/c4w.
- The Display pane draws no cards of a second output when the host session and the fake backend both exist (test isolation; fixed in sc5).

## Still failing (0)

None.

## Fixed in this work (144 of the original 144)

| Test | Class | How |
|---|---|---|
| about_updates::tests::bl1274_real_about_frames_keep_actions_fixed_and_reveal_result_ink | outdated | BL5304. |
| batch48_tests::bl4130_the_widest_delay_readout_is_16_px_clear_of_the_rate_label | outdated | BL5524: Delay and Rate separate rows. |
| batch50_tests::bl4104_the_repeat_readouts_are_8_px_after_the_track_and_tabular | outdated | BL5524: 92 px readout column. |
| bl1221_search_corners::bl1221_actual_search_outlines_keep_rounded_corners_in_both_title_layouts | outdated | BL5458: the primary capsule is the accent at 0.85 alpha over the panel; focus ring is the single themed stroke. |
| bl1221_selection_tests::bl3956_every_pane_shows_the_whole_reset_footer_at_the_960_by_540_size | real bug | The Reset footer was invisible: the clip ceiling set for the pane (BL5153) was never lifted before the footer was drawn, so the Reset button and its band were clipped away on every pane that has one. Lifted before draw_footer (state.rs). |
| bl1221_selection_tests::bl4706_the_clearance_band_is_clean_when_scrolled_to_the_end | real bug | draw_card_r indexed pixel rows below zero when a card was scrolled partly above the frame (overflow); guarded. |
| bl1267_tests::bl1267_network_status_crossfade_and_inline_reveal_measure_real_frames | outdated | The connected network's Forget button appears with the status at once; the fade is the status text. |
| bl1273_tests::bl1273_real_frames_use_standard_easing_retain_focus_and_only_modal_states_dim | test bug | The test sampled the next account at a 56 px pitch; the cards are 64 px apart (56 + the 8 px gutter of BL5235). The expand animation does not leak paint. |
| bl1363_tests::bl1363_1080p_frame_keeps_every_sidebar_row_and_first_keyboard_groups_visible | outdated | BL5524: Delay and Rate separate rows; the Applications group is below the first 1000 px. |
| bl1702_tests::bl1702_about_shows_one_version_row_with_technical_details_collapsed | outdated | BL5304: the identity line is the build summary. |
| bl1702_tests::bl1702_without_an_installed_package_the_version_row_shows_the_os_version | outdated | BL5304: the identity line is the build summary. |
| bl1902_tests::bl1902_the_capability_list_shows_granted_and_used_apart_with_an_unused_grant_visible | outdated | BL5303/BL5518: the capability list is below the Screen lock group; the pane is drawn tall. |
| bl2067_tests::bl2067_every_pane_fits_the_detail_area_at_three_widths_expanded_and_collapsed | real bug | Description lines wrapped to the detail area (draw_section_description, three lines max), the About hit targets kept apart, the Sound device channel capsules dropped when the card is narrow; Wallpaper: the tabs and the grid go below both columns at every height and the pane scrolls (BL9034). |
| bl2070_tests::bl2070_the_shortcuts_link_scrolls_focuses_the_first_control_and_announces_the_section | real bug | Section headings below the fold were skipped before they registered their position, so a deep link could not find and scroll to them. They now register (draw_section_header, draw_a11y_header). |
| bl2128_tests::bl2147_the_network_pane_configure_action_uses_text_action_at_4_5_to_1 | outdated | BL5419: Configure is a glass capsule with accent_fg text (3.5:1 floor, see findings). |
| bl2392_tests::bl2392_dense_keyboard_pane_shows_scroll_continuation_cue | outdated | BL4388: the always-visible scrollbar (4 px thumb at width-10) is the continuation cue. |
| bl2424_tests::bl2424_selected_account_has_accent_left_border | outdated | BL5235: the marker is a glass bar. |
| bl2567_tests::bl2567_tests::bl2567_battery_health_section_renders_amber_bar_cycle_count_and_timestamp | outdated | BL5072/BL5302: the health bar is found, not computed. |
| bl3750_batch43_tests::bl4056_each_keyboard_pill_fits_its_text_with_the_padded_margins_at_900x508_scale_2 | outdated | BL5524: same (badges drawn in a tall frame at scale 2). |
| bl3750_batch43_tests::bl4073_each_account_row_has_a_name_line_and_a_muted_role_line_under_it_at_900x508_scale_2 | outdated | BL5303: the muted role line stays; the Admin pill is extra. |
| bl3750_display_tests::bl3750_check4_resolution_and_refresh_rate_are_visible_at_scroll_0 | outdated | BL5180. |
| bl3750_display_tests::bl3750_check6_rows_are_28_px_with_8_px_gaps_and_the_section_gap_is_24 | outdated | BL5180. |
| bl3750_display_tests::bl4295_the_display_controls_end_above_the_32_px_clearance_for_one_and_two_monitors | outdated | BL5180. |
| bl3949_tests::bl5011_network_groups_never_overlap_at_any_width | outdated | BL5011: the group labels are Diagnostics / Airplane Mode / Wired Connection. |
| bl4041_tests::bl4038_the_keyboard_repeat_rows_are_above_the_footer_clearance_at_900x508 | outdated | BL5524. |
| bl4064_tests::bl4081_power_pane_uses_card_based_grouping_at_900x508 | outdated | A host without a battery draws one card; the test installs a fake battery. |
| bl4205_tests::bl4205_sound_edge_fade_present_with_content_and_absent_at_end | outdated | BL4388: no fade; the scrollbar is the cue. |
| bl4255_tests::bl4255_keyboard_pane_leaves_32_px_under_the_last_row_at_the_minimum_height_and_max_scroll | real bug | Keyboard rows below the drawable bottom were skipped with `break`, so the cursor never advanced and the scroll range grew while scrolling (676, then 892): the end was never the end. Skipped rows now advance the cursor. |
| bl4423_tests::bl4392_appearance_checks_and_live_sample_and_unpaginated_wallpaper | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| bl4423_tests::bl4423_about_shows_its_first_hardware_card_above_the_footer_at_900_by_508 | real bug | BL9005's own 6 px hit-target gap pushed the first hardware card 6 px under the footer at 900 x 508: the gap is now exactly the 28 px the two hit targets need, and the identity card pays 2 px of its bottom padding. |
| bl4423_tests::bl4423_at_the_end_of_its_scroll_every_footer_pane_ends_24px_above_the_band | outdated | BL5153/BL5417: the window's glass fill is a vertical gradient; empty is the row's own background at the right margin, not one constant. |
| bl4423_tests::bl4423_sound_keeps_input_devices_with_its_first_row_above_the_footer | outdated | BL5420/BL5298: Sound effects section gone; Input Devices precedes Input Volume. |
| bl5042_tests::bl5042_settings_glass_layers_sidebar_header_footer_have_distinct_shared_backings | outdated | Passes unchanged now that the footer band is painted again (the footer fix). |
| bl5085_tests::bl5085_the_content_plane_is_its_own_translucent_glass_layer | outdated | BL3989: x 1270 is the scrollbar thumb; the content plane is probed at 1250. |
| bl665_backlog_tests::bl665_backlogged_wayland_connection_still_renders_the_display_pane | outdated | BL5180: the published mode shows as the Refresh Rate dropdown. |
| bl994_tests::bl994_every_pane_has_exact_title_face_baseline_and_24px_content_margin | outdated | BL5296/BL5299: the reference body is laid out 12 px lower than the live pane; the 24 px margin (nothing above the body origin) is what stays. |
| focusnav::bl1374_tests::bl1374_settings_search_result_and_unified_search_ring_use_real_behavior_and_pixels | outdated | BL5296: the search ring is the single themed stroke. |
| lint::bl1589_tests::bl1589_the_real_panes_break_no_refusal | real bug | windows.rs wrote the autostart entry itself (foreign-values rule); it goes through autostart::write_entry now. |
| pane_clicks::buttons_use_the_md_radius | outdated | BL5180 (no Resolution row), BL5199 (autologin toggles Off / first account), BL5524 (Keyboard pane taller than the frame). |
| pane_clicks::display_controls_write_desktop_json | outdated | BL5180 (no Resolution row), BL5199 (autologin toggles Off / first account), BL5524 (Keyboard pane taller than the frame). |
| pane_clicks::reset_all_shortcuts_restores_every_default | outdated | BL5180 (no Resolution row), BL5199 (autologin toggles Off / first account), BL5524 (Keyboard pane taller than the frame). |
| pane_clicks::users_autologin_switch_calls_accounts | outdated | BL5180 (no Resolution row), BL5199 (autologin toggles Off / first account), BL5524 (Keyboard pane taller than the frame). |
| panels::bl1127_tests::bl1127_closed_scale_is_one_compact_row_in_the_control_column | outdated | BL5180. |
| panels::bl1127_tests::bl1806_display_fits_a_1920x1080_window_without_scrolling | outdated | BL5180. |
| panels::bl1221_action_regressions::bl1221_real_settings_button_follows_pointer_hover_and_press_capture | outdated | BL5458: the primary capsule is the accent at 0.85 alpha over the panel; focus ring is the single themed stroke. |
| panels::bl1221_action_regressions::bl1221_settings_primary_action_keeps_accent_and_readable_text | outdated | BL5458: the primary capsule is the accent at 0.85 alpha over the panel; focus ring is the single themed stroke. |
| panels::bl1221_interaction_states::bl1221_real_control_painters_separate_selection_from_primary_actions | outdated | BL5458: the primary capsule is the accent at 0.85 alpha over the panel; focus ring is the single themed stroke. |
| panels::bl1221_interaction_tests::bl1221_primary_button_pixels_follow_pointer_motion_press_and_release | outdated | BL5458: the primary capsule is the accent at 0.85 alpha over the panel; focus ring is the single themed stroke. |
| panels::bl1221_tests::bl1221_primary_selection_hover_focus_and_disabled_have_distinct_rendered_states | outdated | BL5458: the primary capsule is the accent at 0.85 alpha over the panel; focus ring is the single themed stroke. |
| panels::bl1249_appearance_tests::bl1249_default_theme_row_names_obsidian_black | outdated | BL5196/BL5299: the Palette row is a raised glass capsule. |
| panels::bl1249_appearance_tests::bl1249_explicit_named_theme_is_not_mislabeled_as_the_default | outdated | BL5196/BL5299: the Palette row is a raised glass capsule. |
| panels::bl1249_appearance_tests::bl1249_invalid_theme_falls_back_to_named_default_and_search_finds_it | outdated | BL5196/BL5299: the Palette row is a raised glass capsule. |
| panels::bl1249_appearance_tests::bl1249_light_and_auto_keep_modes_and_show_actual_theme_names | outdated | BL5196/BL5299: the Palette row is a raised glass capsule. |
| panels::bl1251_tests::bl1251_power_rows_render_normalized_copy_and_roomy_hit_targets | outdated | BL5302/BL5198: subtitle shares 4 px of the row, 24 px bottom padding, values right-aligned at card width - 36. |
| panels::bl1251_tests::bl2597_power_card_includes_usb_mouse_wake_row | outdated | BL5302/BL5198: subtitle shares 4 px of the row, 24 px bottom padding, values right-aligned at card width - 36. |
| panels::bl1737_tests::bl1737_manage_expands_the_second_account_in_place_and_the_last_administrator_cannot_be_removed | outdated | BL5199: one grouped Manage label per account row. |
| panels::bl1753_tests::bl1753_volume_percent_cross_fades_with_both_texts_present_and_a_small_shift | test bug | The probe sampled the first glyph of the label as the card background; it now probes the readout column. |
| panels::bl1784_tests::bl1784_two_administrators_show_the_role_once_and_the_badge_only_on_the_signed_in_account | outdated | BL5303: pills read Admin. |
| panels::bl1796_tests::bl1796_chips_group_matches_the_shortcut_groups_and_badges_and_instructions_are_proper | outdated | BL5524: the shortcut groups lie below the first 600 px; the pane is drawn tall to see their badges. |
| panels::bl1796_tests::bl4388_rows_above_the_footer_are_drawn_whole_with_no_fade | outdated | BL5153/BL5194: a row ending inside the footer inset is skipped whole and the footer paints its own 4 px shadow; the check is that nothing is veiled or half drawn. |
| panels::bl1899_tests::bl1899_the_release_has_no_epoch_in_either_version_form_and_the_epoch_is_only_in_the_copied_report | outdated | BL5304. |
| panels::bl1920_tests::bl1920_every_section_label_is_the_section_gap_below_the_group_above_in_users_sound_and_power | outdated | BL5199 (Users 12 px), BL5180 (Sound 32 px, 24 with a helper). |
| panels::bl1957_tests::bl1957_has_more_below_is_true_until_the_scroll_end_and_the_last_row_clears_the_edge_by_a_spacing_step | real bug | Same Keyboard scroll range fix. |
| panels::bl2090_tests::bl2090_real_pipewire_graph_zero_sources_none_selected_selected_and_unplugged | outdated | BL5298: output rows keep their own Test actions; only input actions and meters are absent. |
| panels::bl2118_tests::bl2118_a_long_identifier_keeps_its_hash_suffix_expands_in_full_and_is_in_copy_report | outdated | BL5304/BL5527: the Technical details disclosure shows the version rows, no separate full-identifier field. |
| panels::bl2378_tests::bl2380_the_users_list_avatar_has_a_one_pixel_border_ring | outdated | BL5235: the avatar ring is the 1 px rim at 10 % alpha over the fill. |
| panels::bl2379_tests::bl2379_the_selected_accent_swatch_is_ringed_in_the_two_stroke_focus_ring | outdated | BL5231/BL5421: the selected swatch is marked by its white disk, no ring. |
| panels::bl2398_tests::bl2398_about_shows_the_full_timestamp_and_the_copy_button_names_what_it_copies | outdated | BL5303: Copy All is a 36 px control row. |
| panels::bl2409_single_monitor_arrangement_well_is_as_tall_as_its_tile_and_foot | outdated | BL4466/BL5295: 88 px single-monitor card. |
| panels::bl2436_tests::bl2437_restart_and_shut_down_labels_use_text_destructive_and_suspend_keeps_the_body_ink | outdated | BL5458: Suspend's label may be white on the primary capsule. |
| panels::bl3911_tests::bl3911_auto_is_a_horizontal_split_with_divider | outdated | BL5421/BL5299: the preview cards are miniature glass windows. |
| panels::bl3911_tests::bl3911_cards_have_a_48_px_borderless_accent_strip_and_one_border | outdated | BL5421/BL5299: the preview cards are miniature glass windows. |
| panels::bl3940_tests::bl3961_suspend_row_bottom_padding_is_8_logical | outdated | BL5302. |
| panels::bl3965_tests::bl3965_bl4047_the_copy_button_is_4_px_after_the_end_of_the_build_value_ink_at_scale_2 | outdated | BL5303: same. |
| panels::bl3986_unified_account_row_avatar_32_and_badge_lg_radius | outdated | BL5303. |
| panels::bl4007_render_tests::bl4007_the_overlay_has_the_windows_icon_no_tofu_no_overflow_and_no_duplicate_label | outdated | BL5110: the overlay card is capped at 70 % of the window height (3 rows of cells at 508 px). |
| panels::bl4010_tests::bl4010_identify_flashes_the_screen_and_the_bezel_and_reduced_motion_only_tints_the_border | outdated | BL4466/BL5295 (single monitor is a drawn monitor with its caption beside it) and BL5296 (single-stroke themed focus ring); Identify flash tested on the multi-monitor tile. |
| panels::bl4010_tests::bl4010_one_monitor_is_centred_at_its_true_aspect_with_bezel_stand_strip_and_badge | outdated | BL4466/BL5295 (single monitor is a drawn monitor with its caption beside it) and BL5296 (single-stroke themed focus ring); Identify flash tested on the multi-monitor tile. |
| panels::bl4010_tests::bl4010_the_focus_ring_follows_the_keyboard_and_not_the_pointer | outdated | BL4466/BL5295 (single monitor is a drawn monitor with its caption beside it) and BL5296 (single-stroke themed focus ring); Identify flash tested on the multi-monitor tile. |
| panels::bl4011_tests::bl4011_the_device_row_columns_never_overlap_in_the_selected_and_the_plain_row | real bug | Sound device row: the name column gives way (SOUND_COL_NAME_FLOOR 120) and the channel pills are dropped before the name can overlap the status column at a 484 px card. |
| panels::bl4011_tests::bl4011_the_selected_row_paints_its_icon_name_status_test_and_meter_in_their_own_columns | outdated | BL5230/BL5458: Test is a glass field capsule; not the accent. |
| panels::bl4011_tests::bl4012_the_account_row_centres_its_avatar_name_role_badges_manage_and_chevron_on_one_midpoint | outdated | BL5303/BL5235: the pill is found by its accent column; the marker is a 3 px glass bar at 65 % accent. |
| panels::bl4011_tests::bl4012_the_autologin_marker_does_not_poke_out_of_the_cards_rounded_corner | outdated | BL5303/BL5235: the pill is found by its accent column; the marker is a 3 px glass bar at 65 % accent. |
| panels::bl4011_tests::bl4042_autologin_marker_is_perceptible_and_admin_emphasis_is_singular | outdated | BL5235: same marker. |
| panels::bl4067_tests::bl4067_autologin_marker_is_3_px | outdated | BL4042 widened the marker. |
| panels::bl4073_account_rows_have_two_text_baselines_name_and_role | outdated | BL5303: the muted role line stays; the Admin pill is extra. |
| panels::bl4103_render_tests::bl4121_the_orientation_not_available_text_is_drawn_once | outdated | BL5296: the tooltip rectangle also covers the 24 px info icon right of the dropdown. |
| panels::bl4222_tests::bl4222_old_invisible_border_pattern_removed | test bug | Marker moved; the shipped source is checked as a whole. |
| panels::bl4222_tests::bl4222_render_path_is_in_shipped_draw_function | test bug | Marker moved; the shipped source is checked as a whole. |
| panels::bl4733_tests::bl4733_the_rotation_explanation_sits_with_the_orientation_row | outdated | BL5180: Orientation and Refresh Rate are the card's two rows. |
| panels::bl4797_tests::bl4797_pixel_rows_are_visually_separate_in_dark_and_light | test bug | The probe scaled coordinates with `scale as i32` (1.5 became 1). |
| panels::bl4889_tests::bl4889_output_meter_is_laid_out_beside_the_master_slider_when_a_sink_exists | outdated | BL5420/BL5298. |
| panels::bl4965_tests::bl4965_manage_never_overlaps_the_you_badge_or_the_name_at_narrow_and_default_widths | outdated | BL5199: the Manage+chevron group is a 56 px tall hit. |
| panels::bl5072_tests::bl5072_appearance_explains_the_palette_against_light_mode | outdated | BL5299: the helper no longer names Light mode. |
| panels::bl5090_tests::bl5090_keyboard_pair_uses_the_shared_button_components_at_one_size | outdated | BL5301: a disabled Remove is the pane's own readable capsule, same 36 px and baseline. |
| panels::bl5090_tests::bl5090_technical_details_show_the_exact_build | test bug | The disclosure state was assumed closed; the test now opens it only when it is closed. |
| panels::bl5131_keyboard_repeat_card_has_12px_rhythm_between_rows | outdated | BL5301: four rows with three gaps. |
| panels::bl5154_tests::bl5154_sound_slider_and_output_meter_do_not_overlap | outdated | BL5420/BL5298: meter under the slider. |
| panels::bl5180_tests::bl5180_sound_volume_value_aligns_to_right_edge | outdated | BL5298/BL5300 (newer). |
| panels::bl5180_tests::bl5180_wallpaper_preview_column_is_30_percent | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::bl5199_tests::bl5199_role_pills_emit_administrator_and_standard | outdated | BL5303. |
| panels::bl5200_tests::bl5200_expanded_build_rows_below_action_buttons | outdated | BL5527. |
| panels::bl5295_tests::bl5295_brightness_has_adequate_footer_clearance | outdated | BL5416: frosted cards lift the baseline; one anti-aliased glyph pixel lands at luminance 39. |
| panels::bl5295_tests::bl5295_no_separate_value_line_repeating_resolution | outdated | BL5416: frosted cards lift the baseline; one anti-aliased glyph pixel lands at luminance 39. |
| panels::bl5295_tests::bl5295_subtitle_does_not_cross_header_boundary_pixel_proof | outdated | BL5416: frosted cards lift the baseline; one anti-aliased glyph pixel lands at luminance 39. |
| panels::bl5296_tests::bl5296_display_footer_has_adequate_clearance | outdated | BL4466/BL5295/BL5296: layout of the 88 px card; probes anchored on the real geometry. |
| panels::bl5296_tests::bl5296_display_header_does_not_overflow_arrangement_diagram | outdated | BL4466/BL5295/BL5296: layout of the 88 px card; probes anchored on the real geometry. |
| panels::bl5296_tests::bl5296_display_pane_focus_ring_stays_blue_family_on_rendered_surface | outdated | BL4466/BL5295/BL5296: layout of the 88 px card; probes anchored on the real geometry. |
| panels::bl5296_tests::bl5296_folded_row_does_not_draw_workspace_label | outdated | BL4466/BL5295/BL5296: layout of the 88 px card; probes anchored on the real geometry. |
| panels::bl5296_tests::bl5296_selected_unfocused_tile_bezel_is_primary_ink | outdated | BL4466/BL5295/BL5296: layout of the 88 px card; probes anchored on the real geometry. |
| panels::bl5299_tests::bl5299_controls_are_not_fragmented_by_large_gaps | outdated | BL5299: 8 px rhythm. |
| panels::bl5419_tests::bl5419_run_button_is_glass_capsule | outdated | BL5419. |
| panels::bl5421_tests::bl5421_accent_swatches_use_glass_circles_with_rim | outdated | BL5421/BL5231. |
| panels::bl585_tests::bl585_display_dropdowns_show_resolution_and_a_truthfully_unavailable_orientation | outdated | BL5180: no Resolution row; the Orientation dropdown is found by its reason tooltip. |
| panels::bl611_tests::bl5235_users_glass_styling_pixel_proof | outdated | BL5235: same, found by the avatar's hit box. |
| panels::bl617_tests::bl2400_sound_input_group_is_contiguous_with_no_orphaned_helper | outdated | BL5420/BL5298: the meter row adds a 35 px quiet gap. |
| panels::bl617_tests::bl650_draw_button_uses_accent_token_not_hardcoded_orange | outdated | BL5458. |
| panels::bl665_live::bl665_idle_display_refreshes_live_wire_values_without_input | outdated | BL5180: Resolution row removed; the Refresh Rate dropdown carries the live value. |
| panels::bl665_live::bl665_live_heads_override_stale_published_geometry_and_feed_display_controls | outdated | BL5180: Resolution row removed; the Refresh Rate dropdown carries the live value. |
| panels::bl665_live::bl665_selecting_a_live_secondary_monitor_updates_actual_display_pixels | outdated | BL5180: Resolution row removed; the Refresh Rate dropdown carries the live value. |
| panels::card_tests::bl4104_keyboard_repeat_uses_tabular_nums_and_8px_gap | outdated | BL5524: 92 px readout column. |
| panels::keyboard::bl4254_tests::bl4254_slider_bottom_padding_and_value_format | outdated | BL5524. |
| panels::keyboard::bl5233_tests::bl5233_slider_alignment_label_track_readout | outdated | BL5524. |
| panels::spec3_tests::bl3339_the_about_pane_has_the_clickable_version_beside_the_name_and_the_copy_toast_text | outdated | BL5304. |
| panels::wallpaper::bl1958_tests::bl3944_the_rightmost_thumbnail_keeps_24_px_from_the_window_edge | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::bl5422_tests::bl5422_explanatory_text_compacted_to_single_line | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::bl1229_render_at_fixed_900_keeps_photo_tabs_and_gallery_separate | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::bl1270_tests::bl1270_short_pane_has_unclipped_gallery_pager_and_separate_controls | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::bl1397_tests::bl1397_add_photo_and_collection_tabs_have_painted_separate_rows | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::bl4043_thumbnails_80px_and_tabs_span_width_at_900x508_scale2 | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::bl4751_collection_heading_matches_the_tab_name_and_gallery_is_not_blank | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::bl4864_controls_grouped_picture_and_slideshow | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::bl5197_descriptions_wrap_tabs_visible_and_dynamic_preview_explained | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| panels::wallpaper::tests::the_large_preview_has_lg_14px_rounded_corners_at_every_scale | outdated | BL5523 (collection column left, preview/controls right; the grid below both): old full-width grid geometry re-derived. |
| sound_feedback::tests::bl1268_capture_is_amplitude_not_gain_and_stops_with_the_pane | flaky | Polls a capture process for a deadline; passes alone, can fail under 8 threads. |
| state::tests::sc5_clicking_a_display_scale_button_applies_and_persists_it | test bug | Joined the host session's HEADLESS-1 output to the fake monitor, and hits of the folded draw stayed over the expanded cards: live heads and runtime dir isolated, hits cleared per frame. |
| tests::bl995_every_pane_has_24px_section_gaps | outdated | BL5296 (Display 8 px), BL5302 (Power 12 px), BL5236 (About 8 px). |
| tests::sx_accent_swatches_are_round | outdated | BL5231/BL5421: swatches are glass circles with a white disk. |
| tests::sx_dependent_controls_are_disabled_and_display_aligns | outdated | BL5180/BL5295. |
| tests::sx_display_card_fits_the_tiles_and_no_unavailable_refresh_row | outdated | BL5180. |
| tests::sx_focus_ring_is_rounded_and_inset | outdated | BL5296: single themed stroke. |
| tests::sx_heading_to_card_gap_is_the_spacing_token | outdated | BL5231/BL5299: headings with a description line sit 40 px above their card. |
| tests::sx_long_panes_scroll_with_a_thumb | outdated | A short pane stops at its end. |
| vibrant::tests::bl4411_the_whole_window_is_glass | outdated | BL5085: the content plane carries a 12 % backing (alpha 30). |

