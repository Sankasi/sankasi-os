# Compositor suite triage, 12 Dec 2026 (BL9031)

`cargo test -p sankasi-compositor --lib` on origin/main at the start of BL9031: 5084 tests, **305 failed** (4766 passed, 13 ignored; 481 s). After this work: **237 failed** in the same run configuration (4840 passed). 76 fixed, 6 more failed in the second run; all 6 fail the same way on a clean origin/main checkout taken at the same time except bl5613 (see below), so they are main's, not this work's. The 25 lock tests are BL9023, done before.

Every family below is a module prefix (the first two path segments). Counts are failing tests before and after. Cause is the likely one from the panic messages; where it was not isolated it says so.

## The root cause behind about 60 of them: the map fade (fixed)

BL5316 (defect/41-motion-window-interrupted) made `window_opacity::for_state_window` multiply a window's opacity by its map progress (`map_anim_start`, 360 ms), so a window is partly transparent for 360 ms after it is added: in the CPU frame, in screenshots, and in `occlusion::is_window_opaque` (a window that is fading in cannot occlude). Tests that add a window and read its pixels or ask whether it occludes within 360 ms saw red [255,0,0] come out as [29,10,13], time dependent (probed: 29, then 193 after 400 ms). The tests that adopt `motion.active.remove` did not know about it. Fix: in tests the fade starts only when a test asks (`windows::keep_map_fade()`), as the dedicated BL5316/BL1139 tests do. The product is unchanged. 76 tests turned green with that and the geometry fixes below.

## Families

| Family | Before | After | Likely cause | Owner area |
|---|---|---|---|---|
| gpu::tests | 97 | 76 | GL tests on a build host: shell glass/shadow/rim values the CPU and GPU paths no longer agree on (seams, muted controls, focus depth); BL9002/BL9003 token changes | C1 (BL9002/BL9019/BL9024) |
| windows::motion | 23 | 15 | two causes: (1) BL5316 map fade (fixed here); (2) e3/e4 shadow profile and focused-vs-unfocused depth values moved by the glass/shadow tokens | (1) done BL9031; (2) C1 glass/shadow |
| shell::hidpi_tests | 12 | 8 | BL5316 map fade (windows partly transparent for 360 ms after add_window); wallpaper crossfade tests; mirror/secondary monitor composition | BL9031 for the fade; compositor core for mirror |
| windows::chrome_tests | 10 | 6 | BL5316 map fade; tiled divider/seam values (BL5152/BL2235 rims); Settings e4 token | BL9031 fade; C1 for rims/shadow |
| shell::bl2243_spec_tests | 6 | 6 | glass material table values (launcher/bar/popover saturation, blur radii) moved by BL9003 token changes | C1 (glass tokens) |
| shell::damage_tests | 6 | 5 | BL5316 map fade (frame content), damage rectangles | BL9031 fade; compositor core |
| shell::layer_client_tests | 6 | 5 | blurred frosted/acrylic window edges and muted-text contrast on glass | C1 (glass) |
| shell::material_verify | 6 | 6 | glass material table vs tokens | C1 (glass tokens) |
| shell::switcher | 6 | 6 | BL5615 location captions (two windows at one place read alike), BL5613 tile aspect, contrast on glass | owned by BL9033 (C5) |
| occlusion::tests | 5 | 0 | BL5316 map fade made is_window_opaque false for 360 ms | BL9031 (fixed) |
| shell::winmenu_tests | 5 | 5 | window menu glass/ring values and 240 x 36 rows moved by glass tokens | C1 / shell |
| windows::tests | 5 | 0 | TOP_BAR_HEIGHT 28 to 36 (BL5401) and the 4 px shared snap gutter (BL5152) | BL9031 (fixed) |
| config::platform_files | 4 | 0 | BL5402 coral-mint default wallpaper | BL9031 (fixed) |
| or10::bl1553_integration_tests | 4 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::glass | 4 | 4 | not isolated; see the panic text per test in the log | compositor core |
| ssd::tests | 4 | 4 | not isolated; see the panic text per test in the log | compositor core |
| window_acrylic::tests | 4 | 4 | not isolated; see the panic text per test in the log | compositor core |
| game_mode::tests | 3 | 0 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl1339_tests | 3 | 3 | not isolated; see the panic text per test in the log | compositor core |
| backend::tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| bl2122_tests | 2 | 0 | not isolated; see the panic text per test in the log | compositor core |
| bl3437_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| desk_state::tests | 2 | 0 | not isolated; see the panic text per test in the log | compositor core |
| input::bl501_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| input::bl5564_dispatch_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| offscreen_frame::bl1643_tests | 2 | 0 | not isolated; see the panic text per test in the log | compositor core |
| session::battery_saver | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl1311_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl1876_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl2229_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl5248_tests | 2 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl984_composed_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::material_tier | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::overview | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::ssd_paint | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::thumbnail | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| shell::wp2_live_reload_tests | 2 | 0 | not isolated; see the panic text per test in the log | compositor core |
| ssd::bl2386_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| vibrancy_mgmt::tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| wayland_socket::bl1363_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| wayland_socket::bl5564_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| wayland_socket::bl664_cx8 | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| window_acrylic::bl4919_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| window_opacity::bl2028_tests | 2 | 0 | not isolated; see the panic text per test in the log | compositor core |
| windows::bl2761_tests | 2 | 2 | not isolated; see the panic text per test in the log | compositor core |
| bl1275_motion_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| bl1977_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| capture::capture_flow_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| input::bl2992_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| input::bl3372_bl3376_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| inspect::tests | 1 | 0 | not isolated; see the panic text per test in the log | compositor core |
| installed_app::no_legacy_registry_regression | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl1027_render_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl1227_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl1344_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl1852_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl2188_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl2199_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl2264_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl2361_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl3150_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl3562_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl5041_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl5062_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl5068_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl5107_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl5239_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::bl639_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::elevation | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::elevation_live_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::notification_corner | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::trusted_surface | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::window_chrome | 1 | 0 | not isolated; see the panic text per test in the log | compositor core |
| shell::window_shadow | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| shell::wp1_wallpaper_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| sounds::tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| ssd::bl1357_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| surface_pool::bl1552_integration_tests | 1 | 0 | not isolated; see the panic text per test in the log | compositor core |
| telemetry::bl1634_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| titlebar_mgmt::bl1641_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| wayland_socket::bl5204_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| wayland_socket::tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| window_acrylic::bl4724_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| window_acrylic::bl4801_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| windows::bl1686_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |
| windows::collection_tests | 1 | 0 | not isolated; see the panic text per test in the log | compositor core |
| windows::maximize_tests | 1 | 1 | not isolated; see the panic text per test in the log | compositor core |

## Fixed here (stale tests re-derived or root cause)

- BL5316 map fade (test harness), see above.
- windows::tests (5): TOP_BAR_HEIGHT is 36 since BL5401 (the tests said 28); the two snap halves share a gutter of SNAP_SHARED_GUTTER_HALF (4 px) each (BL5152). design/tokens.json chrome top_bar.height still says 28: token drift for the design owner, noted in the test.
- config::platform_files (4): BL5402 made coral-mint the default wallpaper; the tests still named the ribbon.

## Not fixed, by owner

- GPU and glass (gpu::tests 97, material_*, bl2243_spec_tests, layer_client_tests, glass, window_acrylic, vibrancy, winmenu, shadow/elevation): C1 (BL9002, BL9019, BL9024). Not touched.
- Switcher family: owned by BL9033 (C5). One finding for them: two windows with the same title, app and place get identical captions (" · Left" and " · Left") since BL5615; the stable " · Window N" fallback is lost when the location label collides. BL4404/BL4464/BL2363 tests fail for that reason, and it is a product bug, not stale tests.
- Environment: session::crash_report (tar: file changed as we read it), session::suspend, session::bl3074 clock fade, glass light-blur 52 vs 60 fail on a clean main too.
- Flaky: config::platform_files::bl3016_tests::bl3016_set_wallpaper_persists_to_desktop_json passes alone and fails when 8 threads run (shared wallpaper state).

## Batch 2 (BL9031, later the same day)

- Second shared cause of exact-colour failures: **inactive dimming**. A window that is not focused is drawn dimmed to about 75 %, and the test helpers (hidpi_tests add_client, windows motion helpers) add windows unfocused. Fixed in hidpi_tests (6 tests) and in the two windows::motion tests that read exact content colours; the shared motion_tests helper is left unfocused on purpose (its focus-transition tests need it).
- shell::hidpi_tests: 8 to 0. The two wallpaper cross-fade tests were stale against BL5311 (Reduce motion runs an 80 ms cross-fade, not an instant cut).
- windows::motion: 15 to 11. a_snap_uses_the_snap_event: BL5322 sets the snap settle to 400 ms in code while the registry (crates/motion/data/motion.json) still says 220: a code/data divergence, test re-derived to the code. Remaining: e3/e4 shadow profile and focused-vs-unfocused depth (C1, glass/shadow), snap preview tint, reduced-motion dimming and cross-fade (BL5311, needs a look), apps_without_their_own_header (title bar).
- windows::chrome_tests (6): all rim, divider and e4 shadow values (BL1254, BL2146, BL2230, BL2235, BL5152, BL991): C1 (glass and shadow tokens). Not touched.

## Totals after batch 2 and BL9042

Third full run of `cargo test -p sankasi-compositor --lib` (12 Dec, after BL9031 batch 2 and BL9042, on a main that had moved): 5086 tests, **235 failed**, 4858 passed, 13 ignored (455 s). The first run was 305 failed, the second 237. The net gain since the second run is small (237 to 235) although batch 2 and BL9042 fixed about 17 tests (hidpi_tests 8 to 0, windows::motion 15 to 12, two ssd tests, the snap test): other builders' pushes in between added new failures (shell::wp2_live_reload_tests 5, shell::glass 5, shell::damage_tests, shell::bl2243_spec_tests), mostly glass values, which are C1's.

Largest remaining families (all glass, shadow or GPU, or the switcher): gpu::tests 77, windows::motion 12 (shadow profiles and focus depth), shell::bl2243_spec_tests 6, shell::layer_client_tests 6, shell::material_verify 6, shell::switcher 6 (C5, BL9033), windows::chrome_tests 6, shell::damage_tests 5, shell::glass 5, shell::winmenu_tests 5, shell::wp2_live_reload_tests 5. Nothing is left in the non-GPU, non-switcher, non-glass groups that is a pure stale test in a family above 3.

## Code and data drift found on the way (BL9042)

Done: the snap settle (400 ms, BL5322, now in the registry) and the window corner radius (lg 14 again; BL5212 gave the launcher a new step lg3 = 18). Same kind, not done: motion.rs plan_for overrides window.focus to 200 ms (BL5237; the registry and crates/motion/tests/tokens.rs say 140) and window.snap_preview to 140 ms (registry 125).
