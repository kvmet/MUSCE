//! A rung's beliefs (D4.13): each rung's query starts from the live world with
//! its own beliefs applied, a belief about a perceived entity is skipped, a
//! stale one is skipped, and a malformed one is an error.

use musce_action::state::{BeliefError, Reading, Slot};

use super::*;

/// The marked item in room C.
fn item(map: &Map) -> EntityId {
    map.contents(map.rooms[2])
        .into_iter()
        .find(|&entity| map.world.get::<Marked>(entity).is_some())
        .expect("room C holds a marked item")
}

fn believing(map: &Map, beliefs: Vec<(Slot, Reading)>) -> Knowledge {
    let mut knowledge = map.knowledge(&[1, 2]);
    knowledge.rungs[0].beliefs = beliefs
        .into_iter()
        .map(|(slot, reading)| musce_action::state::Belief::Slot(slot, reading))
        .collect();
    knowledge
}

fn placed(entity: EntityId, place: EntityId) -> (Slot, Reading) {
    (
        Slot::Relation(entity, containment()),
        Reading::Target(Some(place)),
    )
}

#[test]
fn a_rung_plans_from_its_beliefs() {
    let map = map([0, 0, 1]);
    let knowledge = believing(&map, vec![placed(item(&map), map.rooms[1])]);
    let route = map.plan(&Unit, &knowledge).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), ground("take", map.actor, &[item(&map)])]
    );
}

#[test]
fn beliefs_hold_for_their_rung_alone() {
    let map = map([0, 0, 1]);
    let mut knowledge = believing(&map, vec![placed(item(&map), map.actor)]);
    let truth = Rung {
        known: Vec::new(),
        beliefs: Vec::new(),
    };
    assert_eq!(
        map.plan(&Unit, &knowledge),
        None,
        "the goal holds by belief"
    );
    knowledge.rungs.push(truth);
    let route = map.plan(&Unit, &knowledge).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), map.go(map.bc, 2), map.take(2)]
    );
}

#[test]
fn a_belief_about_a_perceived_entity_is_skipped() {
    let mut map = map([0, 0, 1]);
    let plain = map.world.spawn(EntityBuilder::new()).unwrap();
    map.world.move_entity(plain, map.rooms[0]).unwrap();
    let marked = (
        Slot::Component(plain, component_id::<Marked>()),
        Reading::Present(true),
    );
    let route = map.plan(&Unit, &believing(&map, vec![marked])).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), map.go(map.bc, 2), map.take(2)]
    );
}

#[test]
fn a_stale_belief_is_skipped_and_a_malformed_one_is_an_error() {
    let mut map = map([0, 0, 1]);
    let gone = map.world.spawn(EntityBuilder::new()).unwrap();
    map.world.despawn(gone);
    let cycle = placed(map.rooms[1], item(&map));
    let stale = vec![placed(item(&map), gone), placed(gone, map.rooms[1]), cycle];
    let route = map.plan(&Unit, &believing(&map, stale)).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), map.go(map.bc, 2), map.take(2)]
    );

    let live = (Slot::Live(item(&map)), Reading::Present(false));
    let guest = Verdict::guest();
    assert_eq!(
        map.request(&Unit, &guest, Vec::new()).plan(
            &believing(&map, vec![live.clone()]),
            &mut Meter::new(u64::MAX)
        ),
        Err(Abort::Error(PlanError::Belief(BeliefError::Unbelievable(
            live.0, live.1
        ))))
    );
}

#[test]
fn typed_beliefs_apply_in_order_and_perception_still_wins() {
    use musce_action::state::Belief;
    let mut map = map([0, 0, 0]);
    let visible = map.world.spawn(EntityBuilder::new()).unwrap();
    let remembered = map.world.spawn(EntityBuilder::new()).unwrap();
    map.world.move_entity(visible, map.rooms[0]).unwrap();
    map.world.move_entity(remembered, map.rooms[1]).unwrap();
    let mut knowledge = map.knowledge(&[1]);
    knowledge.rungs[0].beliefs = vec![
        Belief::component(visible, Marked),
        Belief::Slot(
            Slot::Component(remembered, component_id::<Marked>()),
            Reading::Present(false),
        ),
        Belief::component(remembered, Marked),
    ];
    let route = map.plan(&Unit, &knowledge).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), ground("take", map.actor, &[remembered])]
    );
    assert!(!map.world.has::<Marked>(remembered));
}
