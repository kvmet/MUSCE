//! A pinned producer keeps borrowed candidate streams alive across DFS branches.

use super::*;
use std::cell::Cell;
use std::future::poll_fn;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

pub(super) struct Slot<'w> {
    item: Cell<Option<Successor<'w>>>,
    budget: Cell<Meter>,
}

pub(super) enum Sink<'a, 'w> {
    Direct(&'a mut dyn FnMut(Successor<'w>, &mut Meter) -> ControlFlow<()>),
    Paused(&'a Slot<'w>),
}

impl<'w> Sink<'_, 'w> {
    pub(super) async fn emit(&mut self, item: Successor<'w>, meter: &mut Meter) -> ControlFlow<()> {
        let slot = match self {
            Self::Direct(emit) => return emit(item, meter),
            Self::Paused(slot) => slot,
        };
        let mut next = Some(item);
        poll_fn(|_| {
            if let Some(item) = next.take() {
                slot.item.set(Some(item));
                slot.budget.set(*meter);
                Poll::Pending
            } else {
                *meter = slot.budget.get();
                Poll::Ready(ControlFlow::Continue(()))
            }
        })
        .await
    }
}

type Flow = Charged<ControlFlow<()>>;

pub struct SuccessorCursor<'a, 'w> {
    producer: Pin<Box<dyn Future<Output = Flow> + 'a>>,
    slot: Rc<Slot<'w>>,
    done: bool,
}

impl<'w> SuccessorCursor<'_, 'w> {
    /// Only yielding a successor can suspend the producer. Each call resumes it once.
    pub fn next(&mut self, meter: &mut Meter) -> Charged<Option<Successor<'w>>> {
        if self.done {
            return Ok(None);
        }
        meter.charge()?;
        self.slot.budget.set(*meter);
        let poll = self
            .producer
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        *meter = self.slot.budget.get();
        match poll {
            Poll::Pending => Ok(Some(
                self.slot.item.take().expect("suspended at a successor"),
            )),
            Poll::Ready(result) => {
                self.done = true;
                result.map(|_| None)
            }
        }
    }
}

impl StateRegistry {
    pub fn successor_cursor<'a, 'w: 'a>(
        &'a self,
        node: Node<'w>,
        schema: &'a AffordanceSchema,
        action: Action,
        request: ResultRequest<'a>,
    ) -> SuccessorCursor<'a, 'w> {
        let slot = Rc::new(Slot {
            item: Cell::new(None),
            budget: Cell::new(Meter::new(0)),
        });
        let shared = Rc::clone(&slot);
        let producer = Box::pin(async move {
            let mut meter = shared.budget.get();
            let flow = self
                .enumerate(
                    &node,
                    schema,
                    &action,
                    request,
                    &mut meter,
                    &mut Sink::Paused(&shared),
                )
                .await;
            shared.budget.set(meter);
            flow
        });
        SuccessorCursor {
            producer,
            slot,
            done: false,
        }
    }

    /// Visit predictions for an applicable action. Break stops all nested choices immediately.
    pub fn visit_successors<'w>(
        &self,
        node: &Node<'w>,
        schema: &AffordanceSchema,
        action: &Action,
        request: ResultRequest<'_>,
        meter: &mut Meter,
        mut emit: impl FnMut(Successor<'w>, &mut Meter) -> ControlFlow<()>,
    ) -> Flow {
        let mut sink = Sink::Direct(&mut emit);
        let producer = pin!(self.enumerate(node, schema, action, request, meter, &mut sink));
        match producer.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(result) => result,
            Poll::Pending => unreachable!("direct visitors never suspend"),
        }
    }
}
