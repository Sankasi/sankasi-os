//! BL1642: the spring-loading dwell is a token in motion.json (docs/design/fluid.md section 13 rule 4).

#[test]
fn the_dwell_is_read_from_the_token_file_with_a_reduced_motion_value() {
    assert_eq!(sankasi_motion::spring_loading_dwell_ms(false), 500.0);
    assert_eq!(sankasi_motion::spring_loading_dwell_ms(true), 200.0);
}

#[test]
fn the_reduced_dwell_is_the_spring_load_timer() {
    use sankasi_motion::fluid::{self, Motion, Property, Settings};
    let reduce = Settings { max_duration_ms: 1000.0, reduce_motion: true };
    let r = fluid::resolve("spring.load", Property::Position, &reduce).expect("resolves");
    assert_eq!(r.motion, Motion::Timer { ms: sankasi_motion::spring_loading_dwell_ms(true) });
}
