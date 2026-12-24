use musce_core::EntityBuilder;
use musce_core::{
    Cascade, Change, Containment, Controls, DestroyCause, EntityId, Fact, Focus, LoadError, Locus,
    Name, Relation, RelationError, RelationKind, Walk, World,
};

fn spawn(world: &mut World) -> EntityId {
    world.spawn(EntityBuilder::new()).unwrap()
}

struct Owns;
impl Relation for Owns {
    const ACYCLIC: bool = true;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "owned_by";
}

struct Requires;
impl Relation for Requires {
    const ACYCLIC: bool = true;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "requires";
}

struct CyclicReparent;
impl Relation for CyclicReparent {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Reparent;
    const TARGET_TAG: &'static str = "cyclic_reparent";
}

#[test]
fn unregistered_relation_write_is_rejected_without_side_effects() {
    let mut world = World::new();
    let source = spawn(&mut world);
    let target = spawn(&mut world);
    world.snapshot();
    assert!(matches!(
        world.relate::<Owns>(source, target),
        Err(RelationError::UnknownKind(kind)) if kind == Owns::TARGET_TAG
    ));
    assert_eq!(world.target_of::<Owns>(source), None);
    assert!(world.sources_of::<Owns>(target).is_empty());
    assert!(world.snapshot().entities.is_empty());
    assert!(world.take_facts().is_empty());
    world.register_relation::<Owns>();
    world.relate::<Owns>(source, target).unwrap();
    world.despawn(target);
    assert!(!world.contains(source));
}

#[test]
fn a_walk_after_a_move_sees_later_removals_and_pickups_in_the_same_batch() {
    let mut world = World::new();
    let [hall, garden, bag, coin, key] = [(); 5].map(|_| spawn(&mut world));
    world.insert(hall, Locus).unwrap();
    world.insert(garden, Locus).unwrap();
    world.move_entity(bag, hall).unwrap();
    world.move_entity(coin, bag).unwrap();
    world.move_entity(key, garden).unwrap();
    world.take_facts();

    world.move_entity(bag, garden).unwrap();
    world.despawn(coin);
    world.move_entity(key, bag).unwrap();

    let facts = world.take_facts();
    assert!(
        matches!(
            facts.as_slice(),
            [
                Fact::Moved { entity: mover, .. },
                Fact::LocusChanged { entity: crossing, from: Some(from), to: Some(to) },
                Fact::Destroyed { entity: removed, last_locus: Some(last), .. },
                Fact::Moved { entity: pickup, to: Some(target), .. },
            ] if *mover == bag
                && (*crossing, *from, *to) == (bag, hall, garden)
                && (*removed, *last) == (coin, garden)
                && (*pickup, *target) == (key, bag)
        ),
        "{facts:?}"
    );
    let mut contents = Vec::new();
    world.walk_descendants::<Containment>(bag, |entity| {
        contents.push(entity);
        Walk::Descend
    });
    assert_eq!(contents, [key]);
}

fn control_chain(world: &mut World) -> (EntityId, EntityId, EntityId) {
    let pilot = spawn(world);
    let mech = spawn(world);
    let drone = spawn(world);
    world.relate::<Controls>(mech, pilot).unwrap();
    world.relate::<Controls>(drone, mech).unwrap();
    world.set_focus(pilot, drone).unwrap();
    (pilot, mech, drone)
}

#[test]
fn destroying_intermediate_controller_clears_focus_and_persists_it() {
    let mut world = World::new();
    let (pilot, mech, drone) = control_chain(&mut world);
    world.snapshot();
    world.despawn(mech);
    assert_eq!(world.control_root(drone), drone);
    assert_eq!(world.focus_of(pilot), None);
    assert!(world.sources_of::<Focus>(drone).is_empty());
    let delta = world.snapshot();
    let pilot_blob = delta.entities.iter().find(|blob| blob.id == pilot).unwrap();
    assert!(pilot_blob.data.get("focus").is_none());
}

#[test]
fn control_reparent_clears_only_cursors_outside_the_new_chain() {
    let mut world = World::new();
    let (pilot, mech, drone) = control_chain(&mut world);
    let rival = spawn(&mut world);
    world.set_focus(mech, drone).unwrap();
    world.relate::<Controls>(mech, rival).unwrap();
    assert_eq!(world.control_root(drone), rival);
    assert_eq!(world.focus_of(pilot), None);
    assert_eq!(world.focus_of(mech), Some(drone));
    assert_eq!(world.sources_of::<Focus>(drone), &[mech]);
    world.set_focus(rival, drone).unwrap();
    world.unrelate_tag(mech, Controls::TARGET_TAG).unwrap();
    assert_eq!(world.focus_of(rival), None);
    assert_eq!(world.focus_of(mech), Some(drone));
}

#[test]
fn control_reparent_preserves_focus_within_the_same_ancestry() {
    let mut world = World::new();
    let (pilot, mech, drone) = control_chain(&mut world);
    world.set_focus(mech, drone).unwrap();
    world.relate::<Controls>(drone, pilot).unwrap();
    assert_eq!(world.focus_of(pilot), Some(drone));
    assert_eq!(world.focus_of(mech), None);
}

#[test]
fn every_focus_write_checks_control_membership() {
    let mut world = World::new();
    let (pilot, _, drone) = control_chain(&mut world);
    let stranger = spawn(&mut world);
    world.snapshot();
    assert!(world.relate::<Focus>(pilot, stranger).is_err());
    assert!(
        world
            .relate_tag(pilot, stranger, Focus::TARGET_TAG)
            .is_err()
    );
    assert_eq!(world.focus_of(pilot), Some(drone));
    assert!(world.sources_of::<Focus>(stranger).is_empty());
    assert!(world.snapshot().entities.is_empty());
}

#[test]
fn load_rejects_focus_outside_control_chain_and_remains_retryable() {
    let mut world = World::new();
    let (pilot, _, drone) = control_chain(&mut world);
    let snapshot = world.snapshot();
    let mut invalid = snapshot.entities.clone();
    for blob in &mut invalid {
        blob.data
            .as_object_mut()
            .unwrap()
            .remove(Controls::TARGET_TAG);
    }
    let mut loaded = World::new();
    let error = loaded.load(&invalid, snapshot.next_id).unwrap_err();
    assert!(
        matches!(error, LoadError::InvalidFocus { controller, target } if controller == pilot && target == drone)
    );
    assert_eq!(loaded.entity_count(), 0);
    loaded.load(&snapshot.entities, snapshot.next_id).unwrap();
    assert!(loaded.focus_of(pilot).is_some());
}

#[test]
fn deep_cascade_journals_on_entry_and_finishes_children_first() {
    let mut world = World::new();
    world.register_relation::<Owns>();
    let chain: Vec<_> = (0..10_000).map(|_| spawn(&mut world)).collect();
    for pair in chain.windows(2) {
        world.relate::<Owns>(pair[0], pair[1]).unwrap();
    }
    let root = *chain.last().unwrap();
    let mark = world.journal_mark();

    world.despawn(root);

    assert_eq!(world.entity_count(), 0);
    assert!(
        world
            .changes_since(mark)
            .iter()
            .copied()
            .eq(chain.iter().rev().copied().map(Change::Died))
    );
    let facts = world.take_facts();
    assert_eq!(facts.len(), chain.len());
    for (&id, fact) in chain.iter().zip(facts) {
        let expected = if id == root {
            DestroyCause::Direct
        } else {
            DestroyCause::Cascade
        };
        assert!(
            matches!(fact, Fact::Destroyed { entity, cause, .. } if entity == id && cause == expected)
        );
    }
    assert_eq!(world.snapshot().deletes, chain);
}

#[test]
fn spill_into_occupied_room_precedes_later_cascades() {
    let mut world = World::new();
    world.register_relation::<Owns>();
    world.register_relation::<Requires>();
    let room = spawn(&mut world);
    world.insert(room, Locus).unwrap();
    let resident = spawn(&mut world);
    let bag = spawn(&mut world);
    let coin = spawn(&mut world);
    let key = spawn(&mut world);
    let lock = spawn(&mut world);
    world.move_entity(resident, room).unwrap();
    world.move_entity(bag, room).unwrap();
    world.move_entity(coin, bag).unwrap();
    world.move_entity(key, bag).unwrap();
    world.relate::<Owns>(key, bag).unwrap();
    world.relate::<Requires>(lock, bag).unwrap();
    let contents = world.contents(bag).to_vec();
    world.take_facts();
    world.snapshot();

    world.despawn(bag);

    let mut facts = world.take_facts().into_iter();
    for child in contents {
        assert!(
            matches!(facts.next(), Some(Fact::Moved { entity, from, to })
            if entity == child && from == Some(bag) && to == Some(room))
        );
    }
    for id in [key, lock, bag] {
        assert!(matches!(facts.next(), Some(Fact::Destroyed { entity, .. }) if entity == id));
    }
    assert!(facts.next().is_none());
    let mut survivors = world.contents(room).to_vec();
    survivors.sort();
    assert_eq!(survivors, [resident, coin]);
    assert!(world.contents(bag).is_empty());
    let delta = world.snapshot();
    assert_eq!(delta.deletes, [key, lock, bag]);
    assert_eq!(delta.entities.len(), 1);
    assert_eq!(delta.entities[0].id, coin);
    assert_eq!(delta.entities[0].data[Containment::TARGET_TAG], room.0);
}

#[test]
fn destruction_captures_locus_before_a_cascade_removes_it() {
    let mut world = World::new();
    world.register_relation::<Owns>();
    let room = spawn(&mut world);
    world.insert(room, Locus).unwrap();
    let item = spawn(&mut world);
    world.move_entity(item, room).unwrap();
    world.relate::<Owns>(room, item).unwrap();
    world.take_facts();
    world.despawn(item);
    assert!(!world.contains(room));
    assert!(world.take_facts().iter().any(|fact| matches!(
        fact,
        Fact::Destroyed { entity, last_locus: Some(locus), .. }
            if *entity == item && *locus == room
    )));
}

#[test]
fn mixed_cascade_destroys_each_entity_once_with_original_cause_and_name() {
    let mut world = World::new();
    world.register_relation::<Owns>();
    world.register_relation::<Requires>();
    let a = spawn(&mut world);
    let b = spawn(&mut world);
    world.insert(a, Name("a".into())).unwrap();
    world.relate::<Owns>(b, a).unwrap();
    world.relate::<Requires>(a, b).unwrap();
    world.despawn(a);
    let facts = world.take_facts();
    let destroyed: Vec<_> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Destroyed {
                entity,
                cause,
                name,
                ..
            } => Some((*entity, *cause, name.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(destroyed.len(), 2, "{facts:?}");
    assert!(destroyed.contains(&(a, DestroyCause::Direct, Some("a"))));
    assert!(destroyed.contains(&(b, DestroyCause::Cascade, None)));
    let mut deletes = world.snapshot().deletes;
    deletes.sort();
    assert_eq!(deletes, [a, b]);
    world.despawn(a);
    assert!(world.take_facts().is_empty());
}

#[test]
fn reparenting_past_a_destroyed_self_parent_clears_the_target() {
    let mut world = World::new();
    world.register_relation::<CyclicReparent>();
    let parent = spawn(&mut world);
    let child = spawn(&mut world);
    world.relate::<CyclicReparent>(parent, parent).unwrap();
    world.relate::<CyclicReparent>(child, parent).unwrap();

    world.despawn(parent);

    assert!(!world.contains(parent));
    assert!(world.contains(child));
    assert_eq!(world.target_of::<CyclicReparent>(child), None);
    assert!(world.sources_of::<CyclicReparent>(parent).is_empty());
    let snapshot = world.snapshot();
    let mut restored = World::new();
    restored.register_relation::<CyclicReparent>();
    restored.load(&snapshot.entities, snapshot.next_id).unwrap();
    assert!(restored.contains(child));
}

#[test]
fn reparenting_preserves_a_surviving_cycle_until_its_target_dies() {
    let mut world = World::new();
    world.register_relation::<CyclicReparent>();
    let first = spawn(&mut world);
    let second = spawn(&mut world);
    let child = spawn(&mut world);
    world.relate::<CyclicReparent>(first, second).unwrap();
    world.relate::<CyclicReparent>(second, first).unwrap();
    world.relate::<CyclicReparent>(child, second).unwrap();

    world.despawn(first);
    assert_eq!(world.target_of::<CyclicReparent>(second), Some(second));
    assert_eq!(world.target_of::<CyclicReparent>(child), Some(second));

    world.despawn(second);
    assert!(world.contains(child));
    assert_eq!(world.target_of::<CyclicReparent>(child), None);
    assert!(world.sources_of::<CyclicReparent>(second).is_empty());
}

#[test]
fn reparenting_escapes_a_cycle_removed_by_another_cascade() {
    for reparent_first in [false, true] {
        let mut world = World::new();
        if reparent_first {
            world.register_relation::<CyclicReparent>();
            world.register_relation::<Owns>();
        } else {
            world.register_relation::<Owns>();
            world.register_relation::<CyclicReparent>();
        }
        let first = spawn(&mut world);
        let second = spawn(&mut world);
        let child = spawn(&mut world);
        world.relate::<CyclicReparent>(first, second).unwrap();
        world.relate::<CyclicReparent>(second, first).unwrap();
        world.relate::<CyclicReparent>(child, second).unwrap();
        world.relate::<Owns>(second, first).unwrap();

        world.despawn(first);

        assert!(!world.contains(first));
        assert!(!world.contains(second));
        assert!(world.contains(child));
        assert_eq!(world.target_of::<CyclicReparent>(child), None);
        assert!(world.sources_of::<CyclicReparent>(first).is_empty());
        assert!(world.sources_of::<CyclicReparent>(second).is_empty());
        let destroyed: Vec<_> = world
            .take_facts()
            .into_iter()
            .filter_map(|fact| match fact {
                Fact::Destroyed { entity, cause, .. } => Some((entity, cause)),
                _ => None,
            })
            .collect();
        assert_eq!(destroyed.len(), 2);
        assert!(destroyed.contains(&(first, DestroyCause::Direct)));
        assert!(destroyed.contains(&(second, DestroyCause::Cascade)));
    }
}

#[test]
fn relation_kinds_list_registered_kinds_in_order() {
    let mut world = World::new();
    world.register_relation::<CyclicReparent>();
    let kind = |tag, acyclic, cascade| RelationKind {
        tag,
        acyclic,
        cascade,
    };
    assert_eq!(
        world.relation_kinds(),
        [
            kind(Containment::TARGET_TAG, true, Cascade::Reparent),
            kind(Controls::TARGET_TAG, true, Cascade::Detach),
            kind(Focus::TARGET_TAG, true, Cascade::Detach),
            kind("cyclic_reparent", false, Cascade::Reparent),
        ]
    );
}

#[test]
fn target_by_tag_reads_the_typed_target() {
    let mut world = World::new();
    world.register_relation::<Owns>();
    let owner = spawn(&mut world);
    let owned = spawn(&mut world);
    world.relate::<Owns>(owned, owner).unwrap();

    assert_eq!(world.target_by_tag(owned, "owned_by").unwrap(), Some(owner));
    assert_eq!(world.target_by_tag(owner, "owned_by").unwrap(), None);
    world.despawn(owner);
    assert!(!world.contains(owned));
    assert_eq!(world.target_by_tag(owned, "owned_by").unwrap(), None);
    assert!(matches!(
        world.target_by_tag(owned, "requires"),
        Err(RelationError::UnknownKind(tag)) if tag == "requires"
    ));
}
