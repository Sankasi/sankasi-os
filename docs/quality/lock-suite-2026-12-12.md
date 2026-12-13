# Lock suite triage, 12 Dec 2026 (BL9023)

`cargo test -p sankasi-compositor --lib -- lock` on origin/main before this work: 365 tests ran, **340 passed, 25 failed**. (The filter `lock` also catches every test with "clock" in its name.) The same 25 failed on a clean checkout of origin/main, so none came from a recent push: they are the debt the Liquid Glass redesign (BL5600), the premium capsule (BL5142), the 48 px picker tiles (BL5531), the 12-hour clock (BL5175) and the fitted group (BL9013, BL9017) left behind, because those rows changed the lock screen without re-deriving the older tests.

Classes: **real bug** (code fixed), **stale** (a newer row changed the design; the test is re-derived against that row, not loosened), **flaky** (shared global state between parallel tests; the isolation is added), **documented** (left failing on purpose).

Result: 0 failing, 0 documented.

## Real bugs (2)

| Test | Class | What was wrong and the fix |
|---|---|---|
| shell::lock_extras_paint::tests::bl3535_the_lock_card_keeps_its_size_and_is_whole_on_every_screen_and_everything_else_is_on_the_screen (and the three below that depend on the same rectangle: bl3535_the_stack_shows_the_cards_that_fit..., bl4386_*, bl3535_at_1366_by_768_...) | real bug | `card_rect`, the rectangle the notification stack and the media card are placed under, ended 26 px under the Switch User button. Since BL9013 Log Out and its note stand below that button, so the first notification card was drawn over the Log Out capsule and its note (at 1080 p: cards from cy + 338, Log Out cy + 312 to cy + 348). `card_rect` is now the whole lock group, avatar down to the note (`GROUP_BOTTOM`); the stack starts under it. The a11y tree uses the same rectangle for its lock node. |
| shell::bl1876_tests::bl1874_a_clock_updating_beside_the_popover_runs_no_blur_that_frame | flaky (real isolation bug in the glass cache) | The blur cache and its snapshots were process-wide statics while the pass counters are per thread. Parallel tests cleared or filled each other's cache, so "no blur that frame" counted 4 blurs and 1.4 M pixels at random (it passed alone). In tests the cache is now per thread like the counters (`glass_cache`, `glass_snapshots`). |

## Stale tests, re-derived (22)

| Test | Class | Row it is re-derived against |
|---|---|---|
| session::lock_screen::tests::clock_format_is_hhmm | stale | BL5175: the clock is 12-hour "h:mm AM" (7 chars), not "HH:MM". Asserts the AM/PM form. |
| session::fingerprint::fingerprint_tests::bl4387_every_fingerprint_state_has_words_under_unlock | stale | BL5142 replaced Unlock with the arrow inside the capsule; the status line is 16 px under the capsule, not at the old Unlock row. The ink band is derived from the capsule. |
| session::smartcard::smartcard_tests::bl1216_a_card_replaces_the_password_field_and_the_unlock_button_in_the_frame | stale | BL5142: there is no accent Unlock button; the capsule and its arrow are replaced by the card. Measured on the capsule rectangle (arrow pixel changes, the white PIN dots appear). |
| shell::bl1027_lock_screen_tests::bl1134_avatar_has_circular_clip_at_64px_diameter | stale | BL5142/BL5600: the avatar is 120 px on a wallpaper, not 64 px on a uniform card. Measured on a two-tone picture's exact colours: the bounding box corners are not drawn, the axis and 45 degree points are. |
| shell::bl1027_lock_screen_tests::bl1134_avatar_diameter_is_96px_at_scale1_and_192px_at_scale2 | stale | Same: 120 px (240 at the laid-out scale 2), measured on the picture's colours. |
| shell::bl1027_render_tests::bl1194_caps_lock_badge_appears_when_active_and_absent_when_inactive | stale | BL5142: the badge stands in the capsule, left of the arrow button; positions come from the capsule rectangle, not the 320 px card of BL2716. |
| shell::bl1027_render_tests::bl1859_the_caps_lock_mark_is_a_24px_pill_with_icon_and_words_at_both_scales | stale | Same; the icon-ink threshold scales with the stroke length, not its area. |
| shell::bl1368_capture_tests::bl1368_lock_card_first_reduced_frame_matches_the_finished_card | flaky | Passes alone. The two frames read the wallpaper and the account picture through HOME, which other tests rewrite in parallel; the test now holds `home_guard` for both frames. |
| shell::bl1949_tests::bl2234_the_lock_card_casts_e4_normally_and_no_shadow_under_reduce_transparency | stale | BL5600: no card, so no e4 shadow in either look. Asserts the rows under the old card are the same wallpaper with and without Reduce transparency. |
| shell::bl1949_tests::bl2234_the_reduced_lock_card_is_the_opaque_surface_token | stale | BL5600: no card body, so no opaque surface token. Asserts the former card's pixel is the wallpaper in both looks. |
| shell::lock_extras_paint::tests::bl2621_the_clock_is_the_display_role_with_its_baseline_120_px_above_the_centre_and_the_date_under_it | stale | BL9007/BL9017: the clock is the shared painter's, 120 px digits with the top at 8.5 % of the height, white with its glyph-hugging shadow, the 26 px date under the box. |
| shell::lock_extras_paint::tests::bl3535_nothing_moves_where_there_is_room_and_the_group_moves_up_where_there_is_not | stale | The clock no longer sits 120 px above the centre line; `clock_clearance_met` now says the digits start below the top bar at the laid-out scale. `brand_visible` and `BRAND_ABOVE` are removed: BL5141 took the mark away, nothing drew it. |
| shell::lock_extras_paint::tests::bl4386_no_notifications_no_region_and_no_more_row_anywhere | stale | The old "ink" measure compared the band with a pixel at the screen's left edge, which on a gradient wallpaper differs everywhere. Measured on a flat wallpaper, under the group. |
| shell::lock_extras_paint::tests::bl4386_the_summary_is_labelled_and_sits_in_the_region_under_the_card | stale (fixed by the real bug above) | The rows now start under the Log Out note. |
| shell::lock_extras_paint::tests::bl3535_at_1366_by_768_the_media_card_is_right_of_the_lock_card_and_five_notices_become_the_row_left_of_it | stale (fixed by the real bug above) | Same. |
| shell::lock_extras_paint::tests::bl4387_the_card_is_360_px_the_field_48_px_with_a_2_px_focus_ring_and_a_caret_and_unlock_is_44_px | stale | BL5142/BL5600/BL9013: the field is the glass capsule at the fitted centre line (no accent ring, no 44 px Unlock under it). Still asserts 360 px / 32 px / 48 px, and now a 2 x 20 px white caret and that nothing accent-coloured is under the capsule. |
| shell::lock_picker_paint::tests::bl3076_bl4387_the_container_fits_four_80_px_tiles_24_px_apart_centred_with_32_px_padding | stale | BL5531: tiles are 72 x 94 with 48 px avatars, so the container is 218 px high (234 with the scrollbar). |
| shell::lock_picker_paint::tests::bl4387_three_tiles_fit_a_compact_card_with_no_empty_band_and_a_back_action_at_its_foot | stale | Same. |
| shell::lock_picker_paint::tests::bl3076_with_fewer_than_two_tiles_switch_user_goes_back_to_the_greeter_as_before | stale | BL5308: one account still opens the picker; only no account at all goes back to the greeter. |
| shell::lock_picker_paint::tests::bl4387_guest_is_explained_and_not_drawn_struck_through | stale | BL5531: the disc is 48 px; the no-slash probe points are on it. |
| shell::lock_picker_paint::tests::bl5308_combined_regression_logout_hidden_shadow_erased_selected_emphasis | stale | The test painted the picker alone onto a black buffer and called that the lock frame. Fixes 1 and 2 are now measured on the real frame (picker view) over a flat wallpaper, with a control that the card view does show Log Out in the same rows. |
| shell::wp1_wallpaper_tests::bl869_the_lock_card_has_a_soft_shadow_a_light_rim_and_the_field_a_focus_ring | stale | BL5600: no card. What is left is the capsule's light edge and the danger outline on an error; both asserted. |
| shell::wp1_wallpaper_tests::bl1176_lock_screen_notification_previews_render_when_enabled | stale | The previews are under the group, not below y = 840; counts changed pixels under the capsule. |

## Not done, and why

- Reduce transparency: BL2234 made the lock card opaque under Reduce transparency. BL5600's glass painters (capsule, pills, discs) take no accessibility state, so under Reduce transparency the lock screen looks the same as normally. The pills stay readable (BL9013, at least 4.5:1) so nothing is unreadable, but the setting is not honoured here. This is a product gap, not a test bug, filed as BL9030 (lock/reduce-transparency, P2).
