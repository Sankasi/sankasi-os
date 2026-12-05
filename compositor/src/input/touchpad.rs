//! BL543: one libinput conversion path shared by the real seat and uinput tests.
use super::{CollectedEvent, SwipePhase};
use crate::state::PendingPinchEvent;
use input::event::gesture::{
    GestureEndEvent, GestureEventCoordinates, GestureEventTrait, GesturePinchEvent,
    GesturePinchEventTrait, GestureSwipeEvent,
};
use input::event::gesture::GestureHoldEvent;
use input::event::GestureEvent;

pub fn collect_gesture(gesture: GestureEvent) -> Option<CollectedEvent> {
    match gesture {
        GestureEvent::Swipe(swipe) => Some(match swipe {
            GestureSwipeEvent::Begin(e) => CollectedEvent::Swipe {
                phase: SwipePhase::Begin,
                fingers: e.finger_count(),
                dx: 0.0,
                dy: 0.0,
                cancelled: false,
            },
            GestureSwipeEvent::Update(e) => CollectedEvent::Swipe {
                phase: SwipePhase::Update,
                fingers: e.finger_count(),
                dx: e.dx(),
                dy: e.dy(),
                cancelled: false,
            },
            GestureSwipeEvent::End(e) => CollectedEvent::Swipe {
                phase: SwipePhase::End,
                fingers: e.finger_count(),
                dx: 0.0,
                dy: 0.0,
                cancelled: e.cancelled(),
            },
            _ => return None,
        }),
        GestureEvent::Pinch(pinch) => {
            let (phase, time_msec, fingers, delta, scale, rotation, cancelled) = match pinch {
                GesturePinchEvent::Begin(e) => (
                    SwipePhase::Begin,
                    e.time(),
                    e.finger_count(),
                    (0.0, 0.0),
                    1.0,
                    0.0,
                    false,
                ),
                GesturePinchEvent::Update(e) => (
                    SwipePhase::Update,
                    e.time(),
                    e.finger_count(),
                    (e.dx(), e.dy()),
                    e.scale(),
                    e.angle_delta(),
                    false,
                ),
                GesturePinchEvent::End(e) => (
                    SwipePhase::End,
                    e.time(),
                    e.finger_count(),
                    (0.0, 0.0),
                    1.0,
                    0.0,
                    e.cancelled(),
                ),
                _ => return None,
            };
            Some(CollectedEvent::Pinch(PendingPinchEvent {
                phase,
                time_msec,
                fingers: fingers.max(0) as u32,
                delta,
                scale,
                rotation,
                cancelled,
                position: (0.0, 0.0),
                target: None,
            }))
        }
        // BL2649: a hold (fingers resting on the touchpad): the long-press ring
        GestureEvent::Hold(hold) => Some(match hold {
            GestureHoldEvent::Begin(e) => CollectedEvent::Hold { begin: true, fingers: e.finger_count(), cancelled: false },
            GestureHoldEvent::End(e) => CollectedEvent::Hold { begin: false, fingers: e.finger_count(), cancelled: e.cancelled() },
            _ => return None,
        }),
        _ => None,
    }
}
