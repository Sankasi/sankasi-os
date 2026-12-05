# Budgets (LT2)

The numbers `tools/pc3/check-lt2-budgets.sh` compares the measured the test machine values with. Each row is `| key | value | unit | what |`;
the script reads the keys from here when it is run from a checkout and falls back to the same defaults built into it (a crate
test, `compositor/tests/lt2_budgets_doc.rs`, keeps the two the same). Budgets are limits with room for normal variation, not
targets: a new number is added from a measurement on the test machine, never lowered below one.

| key | value | unit | what |
|---|---|---|---|
| compositor_binary_kib | 28672 | KiB | `/usr/bin/sankasi-compositor` (release). Release builds measured 15.6 to 23.6 MiB across smithay, X11 and GL features; 28 MiB leaves room for one more protocol or feature, not for debug symbols. |
| compositor_idle_rss_mib | 120 | MiB | Resident set of the compositor, idle desktop, after it settles (the lower of the start and end of the sample). Same figure as SC3 (`docs/lt-audit.md`). |
| top_bar_idle_rss_mib | 25 | MiB | Resident set of `sankasi-top-bar`, idle. Same figure as SC3. |
| compositor_idle_cpu_pct | 1.0 | % of one core | Compositor CPU over a 30 s idle sample (SC3: under 1 %). |
| first_frame_ms | 500 | ms | Compositor start to its first presented frame (`SC4 first_frame_presented_ms`, SC4). |
| launch_to_first_frame_ms | 1500 | ms | Process exec to the first presented frame on the boot clock (`SC4 launch_to_first_frame_ms`, BL715/BL736): includes the loader, early init and display bring-up. |

## Animation (SC10)

Not rows of the LT2 table above (those are one number each, compared by `check-lt2-budgets.sh`); `tools/pc3/check-sc10-animation-frames.sh` holds these:

- A scripted window open and close (three times) at the output's native mode, recorded with the compositor's field capture (OR19): at most 5 % of the animation's frames dropped (a gap of more than 1.5 refresh intervals between presented frames, counted in missed intervals), and the slow frames (a loop pass over one refresh interval, 16.7 ms at 60 Hz) logged beside it.
- `gpu::tests::sc10_window_animation_frames_do_not_recompose_the_desktop_or_blur_again` (software GL, where the offscreen target works): every frame of an open, a maximise morph and a close is a layered GPU frame, the desktop is composed on the CPU at most once and the glass is blurred at most once per frame.
- Known gap: while the Alt+Tab switcher is open the whole frame is a CPU frame (`gpu::layers::layered_ok` is false), 33 MB composed and uploaded per frame at 4K. `sc10_the_switcher_is_still_a_cpu_frame_known_gap` pins it; it fails when the switcher moves onto the GPU path, and is then replaced by the budget.
