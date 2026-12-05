// Additional BL476 regressions, included inside the existing test module.
    #[test]
    fn left_pixel_minimum_is_rounded_up_before_rectangles_are_built() {
        for width in [1000, 1280, 1920, 2560, 3840] {
            let usable = Rect { x: 0, y: 0, width, height: 800 };
            let left_min = width / 5;
            let (left_share, limiting) = Split::share_at_with_mins(usable, 0, left_min, 400);
            let split = Split { left: 1, right: 2, left_share };
            let (left, right) = split.rects(usable);
            assert_eq!(limiting, Some("left"));
            assert!(left.width >= left_min, "{width}: {} < {left_min}", left.width);
            assert!(right.width >= 400);
            assert_eq!(left.width + DIVIDER + right.width, width);
        }
    }
