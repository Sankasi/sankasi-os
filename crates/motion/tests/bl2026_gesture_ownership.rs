//! BL2026: gesture ownership (docs/design/fluid.md section 13 rule 6). While a pointer owns a property, animations on it are
//! suspended and their velocity is handed to the gesture; on release the spring starts from the gesture's velocity.

use sankasi_motion::property::AnimatedProperty;
use sankasi_motion::spring::{Spring, SpringState, SpringToken};

fn standard() -> Spring {
    SpringToken::named("geometry.standard").unwrap().spring()
}

#[test]
fn a_drag_started_40ms_into_a_spring_stops_its_writes_carries_its_velocity_and_the_release_continues_without_a_jump() {
    let dt = 0.01; // 100 Hz frames, so 40 ms is a frame boundary
    let mut x = AnimatedProperty::new("window.x", 0.0, standard());
    x.animate_to(300.0, standard());
    for _ in 0..4 {
        x.advance(dt);
    }
    let (pos_at_grab, vel_at_grab) = (x.presentation, x.velocity);
    assert!(pos_at_grab > 0.0 && vel_at_grab > 500.0, "40 ms in the window is moving: {pos_at_grab} at {vel_at_grab}/s");

    // the drag starts: the gesture sees the velocity the animation had
    let carried = x.grab();
    assert_eq!(carried, vel_at_grab, "the gesture is handed the animation's velocity");
    assert!(x.is_owned());

    // the animation stops writing the property: frames pass and nothing moves
    for _ in 0..20 {
        x.advance(dt);
        assert_eq!((x.presentation, x.velocity), (pos_at_grab, vel_at_grab), "an owned property is not written by its animation");
    }

    // the pointer drags it 200 px/s for 5 frames
    for i in 1..=5 {
        assert!(x.gesture_move(pos_at_grab + 200.0 * dt * i as f64, dt));
    }
    assert!((x.velocity - 200.0).abs() < 1e-9, "the gesture's own velocity now");

    // release: the spring continues from the position and velocity of the release, with no jump in either
    let (rel_pos, rel_vel) = (x.presentation, x.velocity);
    x.release();
    let first = standard().step(SpringState::new(rel_pos, rel_vel), 300.0, dt);
    x.advance(dt);
    assert!((x.presentation - first.position).abs() < 1e-12 && (x.velocity - first.velocity).abs() < 1e-12, "the next frame is the spring's step from the release state");
    // no jump: over that frame the property moved at a rate between the velocity it was released with and the one it has now
    let avg = (x.presentation - rel_pos) / dt;
    let (lo, hi) = (rel_vel.min(x.velocity), rel_vel.max(x.velocity));
    assert!(avg >= lo - 1e-6 && avg <= hi + 1e-6, "mean rate {avg} between {lo} and {hi}: no jump in position or velocity");
    // and it settles on the target
    for _ in 0..400 {
        x.advance(dt);
    }
    assert!((x.presentation - 300.0).abs() < 1.0 && x.is_at_rest());
}

#[test]
fn only_the_owner_writes_and_a_second_grab_hands_over_the_current_gesture_velocity() {
    let dt = 0.01;
    let mut x = AnimatedProperty::new("window.x", 0.0, standard());
    assert!(!x.gesture_move(5.0, dt), "nobody owns it: a gesture write is refused");
    x.grab();
    assert!(x.gesture_move(10.0, dt));
    assert_eq!(x.grab(), x.velocity, "grabbing again carries the gesture's velocity");
}
