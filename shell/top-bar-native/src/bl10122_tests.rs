//! BL10122: the enlarged top bar uses one logical geometry at every output scale.

#[test]
fn large_bar_is_36_logical_and_snaps_at_common_scales() {
    assert_eq!(crate::bar::BAR_HEIGHT, 36);
    for scale in [1.0, 1.5, 2.0] {
        let (height, button, y) = crate::bar::bar_metrics(scale);
        assert_eq!(height, 36);
        assert!(((button * scale).round() / scale - button).abs() < 0.01);
        assert!(((y * scale).round() / scale - y).abs() < 0.01);
        assert!(button <= height as f32);
    }
}
