//! Beliefs against the world as oracle: each belief is also applied to a copy
//! of the world through its own mutators, which refuse a containment cycle, and
//! the node must accept exactly what the copy accepts and then read as it does.

use super::guards::{Draw, ENTITIES, Likes, Registered, registered, world};
use super::*;
use musce_core::RelTarget;

use crate::meter::Abort;
use crate::state::BeliefError;

/// Every read a belief can change, for each of `entities`.
fn reads<S: StateReads>(reads: &S, state: &Registered, entities: &[EntityId]) -> Vec<String> {
    let mut out = Vec::new();
    for &entity in entities {
        out.push(format!(
            "{entity:?} live={} in={:?} likes={:?} locus={:?}",
            reads.contains(entity),
            reads.relation_target(&state.state, &state.containment, entity),
            reads.relation_target(&state.state, &state.likes, entity),
            reads.locus(&state.state, entity),
        ));
        for id in state.state.component_ids() {
            out.push(format!(
                "{entity:?} {id}={:?}",
                reads.component_present(&state.state, id, entity)
            ));
        }
    }
    out
}

#[derive(Default)]
struct Seen {
    accepted: usize,
    cycles: usize,
    not_live: usize,
    unbelievable: usize,
}

#[test]
fn a_node_accepts_exactly_the_beliefs_the_world_accepts() {
    let mut state = registered();
    state.state.register_component::<Id>().unwrap();
    state
        .state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    let id = ComponentId::new(<Id as Component>::STORED_AS).unwrap();
    let link = ComponentId::new(Containment::TARGET_TAG).unwrap();
    let mut seen = Seen::default();
    for seed in 1..=2_000u64 {
        let seed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let (base, entities) = world(&mut Draw(seed));
        let (mut oracle, again) = world(&mut Draw(seed));
        assert_eq!(entities, again);
        let mut draw = Draw(seed ^ 0xA5A5);
        let gone = draw.pick(&entities);
        let mut base = base;
        if draw.one_in(2) {
            base.despawn(gone);
            oracle.despawn(gone);
        }
        let mut node = Node::new(&base);
        for _ in 0..ENTITIES {
            let subject = draw.pick(&entities);
            let other = draw.pick(&entities);
            let target = (!draw.one_in(4)).then_some(other);
            let (slot, reading) = match draw.below(8) {
                0..=2 => (
                    Slot::Relation(subject, state.containment.clone()),
                    Reading::Target(target),
                ),
                3 | 4 => (
                    Slot::Relation(subject, state.likes.clone()),
                    Reading::Target(target),
                ),
                5 => (
                    Slot::Component(subject, state.locus.clone()),
                    Reading::Present(draw.one_in(2)),
                ),
                _ => draw.pick(&[
                    (Slot::Live(subject), Reading::Present(false)),
                    (
                        Slot::Component(subject, id.clone()),
                        Reading::Present(false),
                    ),
                    (
                        Slot::Component(subject, link.clone()),
                        Reading::Present(true),
                    ),
                    (
                        Slot::Relation(subject, state.likes.clone()),
                        Reading::Present(true),
                    ),
                ]),
            };
            let expected = if matches!(slot, Slot::Live(_)) {
                Err(BeliefError::Unbelievable(slot.clone(), reading))
            } else if let Slot::Component(_, component) = &slot
                && *component != state.locus
            {
                Err(BeliefError::Unbelievable(slot.clone(), reading))
            } else if matches!((&slot, reading), (Slot::Relation(..), Reading::Present(_))) {
                Err(BeliefError::Unbelievable(slot.clone(), reading))
            } else if !oracle.contains(subject) {
                Err(BeliefError::NotLive(subject))
            } else if let (Slot::Relation(..), Reading::Target(Some(t))) = (&slot, reading)
                && !oracle.contains(t)
            {
                Err(BeliefError::NotLive(t))
            } else {
                let applied = match (&slot, reading) {
                    (Slot::Relation(_, relation), Reading::Target(target))
                        if *relation == state.containment =>
                    {
                        match target {
                            Some(t) => oracle.move_entity(subject, t).map_err(|_| ()),
                            None => {
                                oracle.unrelate::<Containment>(subject);
                                Ok(())
                            }
                        }
                    }
                    (Slot::Relation(..), Reading::Target(target)) => {
                        match target {
                            Some(t) => oracle.relate::<Likes>(subject, t).unwrap(),
                            None => oracle.unrelate::<Likes>(subject),
                        }
                        Ok(())
                    }
                    (Slot::Component(..), Reading::Present(true)) => {
                        oracle.insert(subject, Locus).unwrap();
                        Ok(())
                    }
                    (Slot::Component(..), Reading::Present(false)) => {
                        if oracle.has::<Locus>(subject) {
                            oracle.remove::<Locus>(subject).unwrap();
                        }
                        Ok(())
                    }
                    _ => unreachable!("every malformed belief is expected above"),
                };
                applied.map_err(|()| BeliefError::Cycle)
            };
            let got = node
                .believe(
                    &state.state,
                    slot.clone(),
                    reading,
                    &mut Meter::new(u64::MAX),
                )
                .map_err(|abort| match abort {
                    Abort::Error(error) => error,
                    Abort::Exhausted => unreachable!("an unbounded meter"),
                });
            assert_eq!(got, expected, "seed {seed}: {slot:?} {reading:?}");
            match &got {
                Ok(()) => seen.accepted += 1,
                Err(BeliefError::Cycle) => seen.cycles += 1,
                Err(BeliefError::NotLive(_)) => seen.not_live += 1,
                Err(_) => seen.unbelievable += 1,
            }
            assert_eq!(
                reads(&node, &state, &entities),
                reads(&oracle, &state, &entities),
                "seed {seed}: reads after {slot:?} {reading:?}"
            );
        }
    }
    assert!(
        seen.accepted > 4_000 && seen.cycles > 300 && seen.not_live > 300,
        "accepted {} cycles {} not live {} unbelievable {}",
        seen.accepted,
        seen.cycles,
        seen.not_live,
        seen.unbelievable
    );
}

#[test]
fn a_belief_on_embodiment_or_unknown_vocabulary_is_malformed() {
    let state = registered();
    let mut world = World::new();
    world.register_relation::<Likes>();
    let entity = world.spawn(EntityBuilder::new()).unwrap();
    let mut node = Node::new(&world);
    let mut believe = |slot: Slot, reading| match node.believe(
        &state.state,
        slot,
        reading,
        &mut Meter::new(u64::MAX),
    ) {
        Err(Abort::Error(error)) => error,
        other => panic!("{other:?}"),
    };
    let missing = RelationId::new("missing").unwrap();
    assert_eq!(
        believe(
            Slot::Relation(entity, missing.clone()),
            Reading::Target(None)
        ),
        BeliefError::Evaluation(EvaluationError::UnknownRelation(missing))
    );
    let mut embodied = StateRegistry::new();
    let controls = embodied
        .register_relation::<musce_core::Controls>()
        .unwrap();
    let slot = Slot::Relation(entity, controls);
    assert_eq!(
        node.believe(
            &embodied,
            slot.clone(),
            Reading::Target(None),
            &mut Meter::new(u64::MAX)
        ),
        Err(Abort::Error(BeliefError::Unbelievable(
            slot,
            Reading::Target(None)
        )))
    );
}
