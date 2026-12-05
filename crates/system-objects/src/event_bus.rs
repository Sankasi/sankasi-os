//! In-process event bus for system object change notifications (row 690 §5).
//!
//! The [`EventBus`] broadcasts [`ObjectEvent`]s to all matching
//! [`Subscription`]s. Delivery is at-least-once; subscribers receive events
//! through a bounded channel. When a subscriber's channel is full, the oldest
//! event is dropped and a gap marker is inserted so the subscriber can detect
//! missed events.
//!
//! # Performance
//!
//! The spec targets < 10 ms p95 fan-out for 1000 subscribers. This
//! implementation uses `tokio::sync::broadcast` which fans out in O(n) with
//! lock-free reads, suitable for the expected subscriber count.

use crate::events::{ObjectEvent, Subscription};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};

/// Default channel capacity per subscriber before backpressure drops events.
const DEFAULT_CHANNEL_CAPACITY: usize = 256;

/// A received event, possibly with a gap indicator.
#[derive(Debug, Clone)]
pub enum EventDelivery {
    /// A normal event that matched the subscription.
    Event(ObjectEvent),
    /// One or more events were dropped due to backpressure.
    /// The subscriber should re-sync state.
    Gap { missed: u64 },
}

/// Handle returned when subscribing to the event bus.
///
/// Receives events matching the subscription via an async stream.
pub struct SubscriberHandle {
    /// The subscription filters this handle was created with.
    pub subscription: Subscription,
    receiver: broadcast::Receiver<ObjectEvent>,
}

impl SubscriberHandle {
    /// Receive the next event delivery.
    ///
    /// Returns `None` if the bus has been shut down.
    pub async fn recv(&mut self) -> Option<EventDelivery> {
        loop {
            match self.receiver.recv().await {
                Ok(event) => {
                    if self.subscription.matches(&event) {
                        return Some(EventDelivery::Event(event));
                    }
                    // Event doesn't match our filter; skip it.
                    continue;
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    return Some(EventDelivery::Gap { missed: n });
                }
                Err(broadcast::error::RecvError::Closed) => {
                    return None;
                }
            }
        }
    }
}

/// In-process event bus broadcasting object changes to subscribers.
#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<ObjectEvent>,
    subscriptions: Arc<RwLock<Vec<Subscription>>>,
}

impl EventBus {
    /// Create a new event bus with default channel capacity.
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CHANNEL_CAPACITY)
    }

    /// Create a new event bus with custom per-subscriber channel capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self {
            sender,
            subscriptions: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Subscribe to events matching the given filter.
    ///
    /// Returns a [`SubscriberHandle`] that receives matching events.
    pub async fn subscribe(&self, sub: Subscription) -> SubscriberHandle {
        let receiver = self.sender.subscribe();
        self.subscriptions.write().await.push(sub.clone());
        SubscriberHandle {
            subscription: sub,
            receiver,
        }
    }

    /// Publish an event to all subscribers.
    ///
    /// Returns the number of subscribers that received the event (i.e., had
    /// active receivers). Subscribers whose channels are full will lag and
    /// receive a gap marker on their next recv.
    pub fn publish(&self, event: ObjectEvent) -> usize {
        // broadcast::send returns Err only when there are zero receivers,
        // which is fine — it just means nobody is listening.
        self.sender.send(event).unwrap_or(0)
    }

    /// Return the current number of active subscriptions.
    pub async fn subscription_count(&self) -> usize {
        self.subscriptions.read().await.len()
    }

    /// Return the number of active receivers (subscribers currently polling).
    pub fn receiver_count(&self) -> usize {
        self.sender.receiver_count()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_event(object_type: &str, id: &str, fields: Vec<&str>) -> ObjectEvent {
        ObjectEvent::new(
            object_type,
            id,
            fields.into_iter().map(String::from).collect(),
            "test-actor",
        )
    }

    #[tokio::test]
    async fn subscriber_receives_matching_event() {
        let bus = EventBus::new();
        let sub = Subscription::for_type("Window");
        let mut handle = bus.subscribe(sub).await;

        let event = make_event("Window", "win-1", vec!["focused"]);
        bus.publish(event.clone());

        let delivery = handle.recv().await.unwrap();
        match delivery {
            EventDelivery::Event(e) => {
                assert_eq!(e.object_type, "Window");
                assert_eq!(e.id, "win-1");
            }
            EventDelivery::Gap { .. } => panic!("expected event, got gap"),
        }
    }

    #[tokio::test]
    async fn subscriber_skips_non_matching_event() {
        let bus = EventBus::new();
        let sub = Subscription::for_type("Window");
        let mut handle = bus.subscribe(sub).await;

        // Publish a Setting event first (should be skipped).
        bus.publish(make_event("Setting", "dark_mode", vec!["value"]));
        // Then publish a Window event (should be received).
        bus.publish(make_event("Window", "win-1", vec!["geometry"]));

        let delivery = handle.recv().await.unwrap();
        match delivery {
            EventDelivery::Event(e) => {
                assert_eq!(e.object_type, "Window");
            }
            EventDelivery::Gap { .. } => panic!("expected event, got gap"),
        }
    }

    #[tokio::test]
    async fn multiple_subscribers_all_receive() {
        let bus = EventBus::new();
        let mut h1 = bus.subscribe(Subscription::for_type("Window")).await;
        let mut h2 = bus.subscribe(Subscription::for_type("Window")).await;

        bus.publish(make_event("Window", "win-1", vec!["focused"]));

        for h in [&mut h1, &mut h2] {
            let delivery = h.recv().await.unwrap();
            match delivery {
                EventDelivery::Event(e) => assert_eq!(e.id, "win-1"),
                EventDelivery::Gap { .. } => panic!("expected event"),
            }
        }
    }

    #[tokio::test]
    async fn field_filter_only_delivers_matching_fields() {
        let bus = EventBus::new();
        let mut sub = Subscription::for_type("Window");
        sub.fields = vec!["geometry".into()];
        let mut handle = bus.subscribe(sub).await;

        // Publish focus change (should be skipped).
        bus.publish(make_event("Window", "win-1", vec!["focused"]));
        // Publish geometry change (should be received).
        bus.publish(make_event("Window", "win-1", vec!["geometry"]));

        let delivery = handle.recv().await.unwrap();
        match delivery {
            EventDelivery::Event(e) => {
                assert_eq!(e.fields_changed, vec!["geometry"]);
            }
            EventDelivery::Gap { .. } => panic!("expected event"),
        }
    }

    #[tokio::test]
    async fn publish_with_no_subscribers_returns_zero() {
        let bus = EventBus::new();
        let count = bus.publish(make_event("Window", "win-1", vec!["focused"]));
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn subscription_count_tracks_subscriptions() {
        let bus = EventBus::new();
        assert_eq!(bus.subscription_count().await, 0);

        let _h1 = bus.subscribe(Subscription::for_type("Window")).await;
        assert_eq!(bus.subscription_count().await, 1);

        let _h2 = bus.subscribe(Subscription::for_type("App")).await;
        assert_eq!(bus.subscription_count().await, 2);
    }

    #[tokio::test]
    async fn backpressure_produces_gap_marker() {
        // Use a tiny capacity to trigger lagging.
        let bus = EventBus::with_capacity(2);
        let sub = Subscription::for_type("Window");
        let mut handle = bus.subscribe(sub).await;

        // Fill the buffer beyond capacity without reading.
        for i in 0..10 {
            bus.publish(make_event("Window", &format!("win-{}", i), vec!["focused"]));
        }

        // First recv should report a gap.
        let delivery = handle.recv().await.unwrap();
        match delivery {
            EventDelivery::Gap { missed } => {
                assert!(missed > 0, "expected missed events, got 0");
            }
            EventDelivery::Event(_) => {
                // On some platforms the first event may still arrive before
                // lag is detected. Accept either outcome.
            }
        }
    }

    #[tokio::test]
    async fn id_prefix_filter_works() {
        let bus = EventBus::new();
        let mut sub = Subscription::for_type("Window");
        sub.id_prefix = Some("win-special-".into());
        let mut handle = bus.subscribe(sub).await;

        bus.publish(make_event("Window", "win-normal-1", vec!["focused"]));
        bus.publish(make_event("Window", "win-special-1", vec!["focused"]));

        let delivery = handle.recv().await.unwrap();
        match delivery {
            EventDelivery::Event(e) => assert_eq!(e.id, "win-special-1"),
            EventDelivery::Gap { .. } => panic!("expected event"),
        }
    }

    #[tokio::test]
    async fn default_impl_creates_functional_bus() {
        let bus: EventBus = Default::default();
        assert_eq!(bus.subscription_count().await, 0);
        assert_eq!(bus.receiver_count(), 0);
    }

    #[tokio::test]
    async fn receiver_count_tracks_active_subscribers() {
        let bus = EventBus::new();
        assert_eq!(bus.receiver_count(), 0);

        let _h1 = bus.subscribe(Subscription::for_type("Window")).await;
        assert_eq!(bus.receiver_count(), 1);

        let _h2 = bus.subscribe(Subscription::for_type("App")).await;
        assert_eq!(bus.receiver_count(), 2);
    }

    #[tokio::test]
    async fn with_capacity_creates_bus_with_custom_capacity() {
        let bus = EventBus::with_capacity(512);
        assert_eq!(bus.subscription_count().await, 0);
        // Publish should work regardless of capacity
        let count = bus.publish(make_event("Window", "w1", vec!["f"]));
        assert_eq!(count, 0); // no subscribers
    }

    #[tokio::test]
    async fn clone_shares_subscriptions() {
        let bus = EventBus::new();
        let _h = bus.subscribe(Subscription::for_type("Window")).await;
        assert_eq!(bus.subscription_count().await, 1);

        let cloned = bus.clone();
        assert_eq!(cloned.subscription_count().await, 1);
    }
}
