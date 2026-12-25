//! Observations are published once per body, independently of human fan-out.
use std::any::Any;
use std::borrow::Borrow;
use std::sync::Arc;

use musce_core::{EntityId, World};
use musce_proto::EventKind;

use crate::{Actors, Audience, Body, Delivery, Event, Present, StagedEvent, resolve};

#[derive(Clone, Debug)]
pub(crate) struct Observation {
    pub listener: EntityId,
    pub value: Arc<dyn Any + Send + Sync>,
}

/// Dispatch rotates the two batches before running the tick's waiting commands.
pub struct ObservationQueue {
    pub(crate) readable: Vec<Observation>,
    pending: Vec<Observation>,
    capacity: usize,
    error: Option<&'static str>,
}

impl ObservationQueue {
    pub const DEFAULT_CAPACITY: usize = 4096;

    pub fn new(capacity: usize) -> Self {
        Self {
            readable: Vec::new(),
            pending: Vec::new(),
            capacity,
            error: None,
        }
    }

    pub fn advance(&mut self) {
        self.readable.clear();
        std::mem::swap(&mut self.readable, &mut self.pending);
    }

    /// Output failure is terminal. A committed action must never be retried.
    pub fn check(&self) -> Result<(), &'static str> {
        self.error.map_or(Ok(()), Err)
    }
}

impl Default for ObservationQueue {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

/// The two destinations of sim output share a single publication point.
pub struct Output<'a> {
    pub(crate) observations: &'a mut ObservationQueue,
    deliver: &'a mut dyn FnMut(Delivery),
}

impl<'a> Output<'a> {
    pub fn new(
        observations: &'a mut ObservationQueue,
        deliver: &'a mut dyn FnMut(Delivery),
    ) -> Self {
        Self {
            observations,
            deliver,
        }
    }

    pub(crate) fn publish_with<A: Borrow<Actors>>(
        &mut self,
        world: &World,
        audience_index: impl FnOnce(&World) -> A,
        batch: EventBatch,
    ) {
        if !batch.is_empty() || batch.overflowed() {
            self.publish(world, audience_index(world).borrow(), batch);
        }
    }

    pub fn publish(&mut self, world: &World, actors: &Actors, batch: EventBatch) {
        let queue = &mut self.observations;
        if queue.error.is_some() {
            return;
        }
        if batch.overflow {
            queue.error.get_or_insert("event staging reached its limit");
            return;
        }
        for mut staged in batch.events {
            if let Some(observation) = staged.observation.take()
                && world.contains(observation.listener)
            {
                if queue.pending.len() == queue.capacity {
                    queue
                        .error
                        .get_or_insert("observation queue reached its limit");
                    return;
                }
                queue.pending.push(observation);
            }
            resolve(world, actors, staged, &mut self.deliver);
        }
    }
}

/// A bounded unit of staged output for a command, action narrator or system.
pub struct EventBatch {
    events: Vec<StagedEvent>,
    limit: usize,
    overflow: bool,
}

impl EventBatch {
    pub const LIMIT: usize = 4096;

    pub(crate) fn with_limit(limit: usize) -> Self {
        Self {
            events: Vec::new(),
            limit,
            overflow: false,
        }
    }

    pub fn push(&mut self, event: StagedEvent) {
        if self.events.len() == self.limit {
            self.overflow = true;
        } else {
            self.events.push(event);
        }
    }

    /// Send the same view to a body's connections and next tick's systems.
    pub fn observe_entity(&mut self, listener: EntityId, kind: EventKind, view: impl Present) {
        let value = Arc::new(view);
        let mut staged = StagedEvent::new(Event {
            to: Audience::Entity(listener),
            kind,
            body: Body::View(value.clone()),
        });
        staged.observation = Some(Observation { listener, value });
        self.push(staged);
    }

    pub(crate) fn limit_remaining(&self) -> usize {
        self.limit - self.events.len()
    }

    pub fn overflowed(&self) -> bool {
        self.overflow
    }

    pub fn append(&mut self, batch: Self) {
        self.extend(batch.events);
        self.overflow |= batch.overflow;
    }
}

impl Default for EventBatch {
    fn default() -> Self {
        Self::with_limit(Self::LIMIT)
    }
}

impl Extend<StagedEvent> for EventBatch {
    fn extend<I: IntoIterator<Item = StagedEvent>>(&mut self, events: I) {
        for event in events {
            self.push(event);
            if self.overflow {
                break;
            }
        }
    }
}

impl std::ops::Deref for EventBatch {
    type Target = [StagedEvent];

    fn deref(&self) -> &Self::Target {
        &self.events
    }
}

#[cfg(test)]
mod tests;
