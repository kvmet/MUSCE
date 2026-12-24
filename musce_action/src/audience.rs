//! Sim-side audience resolution. Verbs address output semantically (to a
//! locus, to an entity, to a connection); turning `Locus`/`Entity` into the
//! connections that should actually see it needs world state (who is in the locus)
//! and the connection<->actor map, so it happens here, before output reaches net.
//! Resolution produces `Delivery`s (already bound to a connection), so net is left
//! a pure pipe that can never receive an unresolved audience. See
//! `docs/architecture/mutations.md`.

use crate::bindings::Actors;
use crate::event::{Audience, Delivery, Event};
use musce_core::{EntityId, World};

/// One piece of verb or handler output before audience resolution. `exclude` names
/// the entities to omit when expanding a broadcast: a verb sends the actor a
/// first-person line directly and a third-person line to the locus *except* the
/// actor, so the actor never sees both. A directed action (A waves at B) excludes both
/// parties from the locus line, since each already got their own line. Exclusion is
/// by entity, not connection, because verbs speak entities; each excluded entity
/// resolves to its driving connection(s) here, where the `Actors` index is on hand.
#[derive(Debug, Clone)]
pub struct StagedEvent {
    pub event: Event,
    pub exclude: Vec<EntityId>,
    pub(crate) observation: Option<crate::output::Observation>,
}

impl StagedEvent {
    pub fn new(event: Event) -> Self {
        StagedEvent {
            event,
            exclude: Vec::new(),
            observation: None,
        }
    }

    pub fn excluding(event: Event, entities: Vec<EntityId>) -> Self {
        StagedEvent {
            event,
            exclude: entities,
            observation: None,
        }
    }
}

/// Expand one `StagedEvent` into connection-bound `Delivery`s, pushing each through
/// `emit`. A `Connection` audience passes through; `Entity` fans out to every
/// connection driving that entity; `Locus` fans out to every connection whose
/// actor's enclosing perception locus is that locus.
pub fn resolve(world: &World, actors: &Actors, out: StagedEvent, emit: &mut impl FnMut(Delivery)) {
    let StagedEvent { event, exclude, .. } = out;

    let excluded_conns: Vec<musce_proto::ConnectionId> =
        exclude.iter().flat_map(|e| actors.conns_for(*e)).collect();

    let mut deliver = |conn| {
        if excluded_conns.contains(&conn) {
            return;
        }
        emit(Delivery {
            to: conn,
            kind: event.kind,
            body: event.body.clone(),
        });
    };

    match event.to {
        Audience::Connection(conn) => deliver(conn),
        Audience::Entity(entity) => {
            if !world.contains(entity) {
                return;
            }
            for conn in actors.conns_for(entity) {
                deliver(conn);
            }
        }
        Audience::Locus(locus) => {
            for (conn, actor) in actors.bindings() {
                if world.enclosing_locus(actor) == Some(locus) {
                    deliver(conn);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_core::EntityBuilder;
    use musce_core::EntityId;
    use musce_core::Locus;
    use musce_proto::{ConnectionId, EventKind};

    fn collect(world: &World, actors: &Actors, out: StagedEvent) -> Vec<Delivery> {
        let mut v = Vec::new();
        resolve(world, actors, out, &mut |o| v.push(o));
        v
    }

    // An actor is just an entity a connection binds to; "player" is an app kind,
    // not needed to exercise audience routing.
    fn player(w: &mut World) -> EntityId {
        w.spawn(EntityBuilder::new()).unwrap()
    }

    #[test]
    fn locus_event_reaches_every_connected_actor() {
        let mut w = World::new();
        let locus = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            w.spawn(b).unwrap()
        };
        let alice = player(&mut w);
        let bob = player(&mut w);
        w.move_entity(alice, locus).unwrap();
        w.move_entity(bob, locus).unwrap();

        let mut actors = Actors::default();
        actors.bind(ConnectionId(1), alice);
        actors.bind(ConnectionId(2), bob);

        let out = StagedEvent::new(Event::to_locus(locus, EventKind::Narration, "a bell rings"));
        let events = collect(&w, &actors, out);

        assert_eq!(events.len(), 2);
        let conns: Vec<ConnectionId> = events.iter().map(|delivery| delivery.to).collect();
        assert!(conns.contains(&ConnectionId(1)));
        assert!(conns.contains(&ConnectionId(2)));
    }

    #[test]
    fn locus_event_reaches_actor_inside_a_non_locus_container() {
        let mut w = World::new();
        let locus = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            w.spawn(b).unwrap()
        };
        let container = w.spawn(EntityBuilder::new()).unwrap();
        let alice = player(&mut w);
        w.move_entity(container, locus).unwrap();
        w.move_entity(alice, container).unwrap();

        let mut actors = Actors::default();
        actors.bind(ConnectionId(1), alice);

        let events = collect(
            &w,
            &actors,
            StagedEvent::new(Event::to_locus(locus, EventKind::Narration, "a bell rings")),
        );

        assert_eq!(events.len(), 1);
        assert!(matches!(
            events[0],
            Delivery {
                to: ConnectionId(1),
                ..
            }
        ));
    }

    #[test]
    fn nested_locus_is_a_perception_boundary() {
        let mut w = World::new();
        let outer = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            w.spawn(b).unwrap()
        };
        let inner = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            w.spawn(b).unwrap()
        };
        let outer_actor = player(&mut w);
        let inner_actor = player(&mut w);
        w.move_entity(inner, outer).unwrap();
        w.move_entity(outer_actor, outer).unwrap();
        w.move_entity(inner_actor, inner).unwrap();

        let mut actors = Actors::default();
        actors.bind(ConnectionId(1), outer_actor);
        actors.bind(ConnectionId(2), inner_actor);

        let outer_events = collect(
            &w,
            &actors,
            StagedEvent::new(Event::to_locus(outer, EventKind::Narration, "outside")),
        );
        let inner_events = collect(
            &w,
            &actors,
            StagedEvent::new(Event::to_locus(inner, EventKind::Narration, "inside")),
        );

        assert!(matches!(
            outer_events.as_slice(),
            [Delivery {
                to: ConnectionId(1),
                ..
            }]
        ));
        assert!(matches!(
            inner_events.as_slice(),
            [Delivery {
                to: ConnectionId(2),
                ..
            }]
        ));
    }

    #[test]
    fn exclude_drops_the_actor() {
        let mut w = World::new();
        let locus = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            w.spawn(b).unwrap()
        };
        let alice = player(&mut w);
        let bob = player(&mut w);
        w.move_entity(alice, locus).unwrap();
        w.move_entity(bob, locus).unwrap();

        let mut actors = Actors::default();
        actors.bind(ConnectionId(1), alice);
        actors.bind(ConnectionId(2), bob);

        let out = StagedEvent::excluding(
            Event::to_locus(locus, EventKind::Narration, "Alice waves"),
            vec![alice],
        );
        let events = collect(&w, &actors, out);

        assert_eq!(events.len(), 1);
        assert!(matches!(
            events[0],
            Delivery { to: c, .. } if c == ConnectionId(2)
        ));
    }

    #[test]
    fn exclude_drops_a_set() {
        let mut w = World::new();
        let locus = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            w.spawn(b).unwrap()
        };
        let alice = player(&mut w);
        let bob = player(&mut w);
        let carol = player(&mut w);
        w.move_entity(alice, locus).unwrap();
        w.move_entity(bob, locus).unwrap();
        w.move_entity(carol, locus).unwrap();

        let mut actors = Actors::default();
        actors.bind(ConnectionId(1), alice);
        actors.bind(ConnectionId(2), bob);
        actors.bind(ConnectionId(3), carol);

        // Alice waves at Bob: both got their own line, so only Carol sees the locus's.
        let out = StagedEvent::excluding(
            Event::to_locus(locus, EventKind::Narration, "Alice waves at Bob"),
            vec![alice, bob],
        );
        let events = collect(&w, &actors, out);

        assert_eq!(events.len(), 1);
        assert!(matches!(
            events[0],
            Delivery { to: c, .. } if c == ConnectionId(3)
        ));
    }
}
