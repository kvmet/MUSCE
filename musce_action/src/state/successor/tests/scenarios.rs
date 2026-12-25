//! Named cases of death closure, repair, and Focus cleanup, each checked
//! against the literal construction before its own assertions.

use super::*;

/// The one successor of `effects`, after checking it against the literal
/// construction.
fn only_successor(fx: &Fixture, effects: &[TestEffect]) -> Full {
    assert_agrees(fx, effects);
    let mut out = sparse(fx, effects);
    assert_eq!(out.len(), 1, "effects {effects:?}");
    out.pop().unwrap()
}

#[test]
fn closure_and_repair_pay_for_sources_even_when_all_are_detached() {
    let mut world = World::new();
    world.register_relation::<Holds>();
    let [target, a, b] = [(); 3].map(|_| world.spawn(EntityBuilder::new()).unwrap());
    for source in [a, b] {
        world.relate::<Holds>(source, target).unwrap();
    }
    let mut node = Node::new(&world);
    for source in [a, b] {
        node.set_relation(source, link_relation(Holds::TARGET_TAG), None);
    }
    let dead = BTreeSet::from([target]);
    // Each lookup scans both overrides. Only Holds has indexed sources.
    let kinds = world.relation_kinds();
    let cascades = kinds
        .iter()
        .filter(|k| k.cascade == Cascade::DespawnSources)
        .count();
    let close = |n| closure(&node, &[target], &mut Meter::new(n));
    let work = 2 + 3 * cascades as u64 + 2;
    assert_eq!(close(work - 1), Err(Abort::Exhausted));
    assert_eq!(close(work), Ok(dead.clone()));

    let repair = |n| repairs(&node, &dead, &mut Meter::new(n));
    let work = 3 * kinds.len() as u64 + 2;
    assert_eq!(repair(work - 1), Err(Abort::Exhausted));
    assert_eq!(repair(work), Ok(vec![]));
}

#[test]
fn an_explicit_detach_rescues_a_source_from_the_death_closure() {
    let fx = fixture([None; 3], [None; 3], false);
    let destroyed = only_successor(&fx, &[TestEffect::Destroy(0)]);
    assert_eq!(destroyed.live, [false, true, false, false, false, false]);
    let rescued = only_successor(&fx, &[TestEffect::Destroy(0), TestEffect::Clear(4, 2)]);
    assert_eq!(rescued.live, [false, true, true, false, false, false]);
}

#[test]
fn reparent_moves_a_survivor_to_the_first_live_ancestor() {
    let fx = fixture([None, Some(0), Some(1)], [None; 3], false);
    let after = only_successor(&fx, &[TestEffect::Kill(1)]);
    assert_eq!(after.relations[CONTAINMENT][2], Some(0));
}

#[test]
fn a_patched_cycle_through_a_dying_entity_is_accepted() {
    let fx = fixture([None; 3], [None, Some(0), Some(1)], false);
    let after = only_successor(
        &fx,
        &[TestEffect::Set(CONTROLS, 0, 2), TestEffect::Destroy(1)],
    );
    assert_eq!(after.relations[CONTROLS][0], Some(2));
    assert_eq!(after.relations[CONTROLS][2], None);
}

#[test]
fn a_death_inside_a_controls_chain_clears_the_focus_above_it() {
    let mut fx = fixture([None; 3], [None, Some(0), Some(1)], false);
    fx.world.relate::<Focus>(fx.ids[0], fx.ids[2]).unwrap();
    let after = only_successor(&fx, &[TestEffect::Destroy(1)]);
    assert_eq!(after.relations[CONTROLS][2], None);
    assert_eq!(after.relations[FOCUS][0], None);
}
