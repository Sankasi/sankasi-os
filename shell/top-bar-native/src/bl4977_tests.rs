//! BL4977 (loop14/bar-stray-mark, P1): the persistent stray white glyph in
//! every top-bar capture was the compositor-drawn cursor arrow at the output
//! centre (Row 919 default) before any real pointer motion. Fixed in the
//! compositor by gating draw_cursor/draw_pointer on pointer_has_moved.
//!
//! The pixel test lives in compositor/tests/bl375_tb1_visual_parity.rs
//! (bl4977_no_stray_marks_between_bar_items_at_startup) where the full
//! capture_screenshot path is exercised. This module is kept as a placeholder
//! so the mod registration in draw.rs remains valid.