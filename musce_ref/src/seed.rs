//! The reference game's starting world and its `@play` actor policy. The seed is
//! spawned into an empty database on first boot so there is ground truth to play
//! and test against before any builder tools exist; `choose_actor` is the policy
//! the runtime injects for `@play`, choosing which actor a connection comes to
//! drive. Both are game content over the world API the engine exposes. See
//! `docs/architecture/engine-and-app.md`.

use musce::world::EntityBuilder;
use musce::world::{Controls, Description, EntityId, Locus, Name, World};

use crate::exits::{LeadsFrom, LeadsTo};

use crate::consume::Hunger;
use crate::hoard::{Curiosity, Hoarder, Nest};
use crate::kinds::{Container, Creature, Edible, Exit, GiftRecipient, Item, Player, Shiny};
use crate::memory::Memory;
use crate::names::Aliases;
use crate::sequences::{Beat, Intent, Program, attach};
use crate::verbs::{Health, Readable, Special, book_key};

/// Ticks between the patrolling sentry's beats, and the torch's burn-out lifetime.
/// Sized against the e2e harness rather than arbitrarily small: at its 10ms tick
/// rate a 40-tick patrol beat is 400ms, longer than the 300ms read gap the e2e
/// uses to delimit a response burst, so the sentry's ambient narration never
/// starves that gap and hangs an unrelated test. The torch outlives the `@play`
/// handshake so its burn-out cry has a connected listener.
const PATROL_BEAT: u32 = 40;
const TORCH_LIFETIME: u32 = 60;

/// Build the starter map into an empty world: a hall, a garden to its north, and
/// a cellar below it; a takeable key in the garden; a player avatar standing in
/// the hall; and a patrol drone beside it that the avatar controls, to exercise
/// `pilot`/`release`.
///
/// The drone ships with a `Controls` edge to the avatar so there is a controllable
/// thing in the world out of the box for `pilot`/`release` to exercise. See
/// `docs/architecture/networking-and-sessions.md`.
pub fn seed(world: &mut World, _operator: Option<musce::auth::AccountId>) -> Result<(), String> {
    let hall = room(
        world,
        "Stone Hall",
        "The flagstones are worn smooth by centuries of travel.",
    );
    let garden = room(
        world,
        "Walled Garden",
        "Weeds grow between the paving stones beneath a high garden wall.",
    );
    let cellar = room(world, "Cellar", "Moisture beads on the low stone ceiling.");

    link(world, hall, garden, "north");
    link(world, hall, cellar, "down");
    link(world, garden, hall, "south");
    link(world, cellar, hall, "up");

    // Coordinates matching the exits: the garden lies north of the hall, the cellar
    // below it. Gives the spatial index and `@nearby` something to work on at boot.
    world
        .insert(hall, crate::spatial::Xyz { x: 0, y: 0, z: 0 })
        .expect("seed: position hall");
    world
        .insert(garden, crate::spatial::Xyz { x: 0, y: 10, z: 0 })
        .expect("seed: position garden");
    world
        .insert(cellar, crate::spatial::Xyz { x: 0, y: 0, z: -10 })
        .expect("seed: position cellar");

    let key = item(
        world,
        "a brass key",
        "A small brass key, its teeth worn smooth. It may fit an old lock.",
    );
    world.move_entity(key, garden).expect("seed: place key");

    // A container and a loose item to exercise `put`/`give`: a heavy chest that
    // stays put (no `Item` marker, so it is not takeable) and a coin the player can
    // pick up and either stash in the chest or hand to a being.
    let chest = spawn(world, |b| {
        b.add(Container);
        b.add(Name("a wooden chest".into()));
        b.add(Description(
            "A banded wooden chest, lid thrown back, roomy enough to stash things in.".into(),
        ));
    });
    world.move_entity(chest, hall).expect("seed: place chest");
    let coin = item(
        world,
        "a copper coin",
        "A dull copper coin, edges worn round.",
    );
    world.move_entity(coin, hall).expect("seed: place coin");

    // A readable book to exercise the cold content store: the entity stays resident
    // carrying only its key; its text lives cold in `kv` and is fetched by `read`.
    // The key is entity-scoped, so it is set once here and never changes. It ships
    // unwritten (the seed has no store), so the first `read` reads blank until an
    // `inscribe`, which demonstrates the write->read round-trip.
    let journal = spawn(world, |b| {
        b.add(Item);
        b.add(Name("a leather journal".into()));
        b.add(Description(
            "A slim leather journal, its pages soft with handling.".into(),
        ));
        b.add(Aliases(vec!["journal".into(), "book".into()]));
    });
    world
        .insert(
            journal,
            Readable {
                key: book_key(journal),
            },
        )
        .expect("seed: mark journal readable");
    world
        .move_entity(journal, hall)
        .expect("seed: place journal");

    // A live autonomous agent: a magpie in the garden with two competing drives. It
    // hoards (stow a shiny in its nest) and it admires (hold a shiny to turn over), so
    // the glass bead is pulled toward the nest and toward its claws at once; the
    // arbiter's incumbent goal is what makes it finish one before the other rather than
    // yo-yoing the bead. This exercises the whole agency stack (drives -> arbiter ->
    // planner -> driver) on the sim tick. The nest is a container it owns via a `Nest`
    // edge. See `docs/architecture/agency/drives.md`.
    let nest = spawn(world, |b| {
        b.add(Container);
        b.add(Name("a twiggy nest".into()));
        b.add(Description(
            "A ragged nest of twigs and filched wire, wedged in a corner of the wall.".into(),
        ));
    });
    world.move_entity(nest, garden).expect("seed: place nest");
    let bead = spawn(world, |b| {
        b.add(Item);
        b.add(Shiny);
        b.add(Name("a glass bead".into()));
        b.add(Description(
            "A bead of bright blue glass, winking in the light.".into(),
        ));
    });
    world.move_entity(bead, garden).expect("seed: place bead");
    let magpie = creature(
        world,
        "a magpie",
        "A glossy magpie hops along the wall, head cocked at anything that glitters.",
    );
    world
        .insert(magpie, Hoarder { urge: 0 })
        .expect("seed: initialize hoard drive");
    world
        .insert(magpie, Curiosity { itch: 0 })
        .expect("seed: initialize curiosity drive");
    world
        .insert(magpie, Memory::default())
        .expect("seed: give the magpie a memory");
    world
        .move_entity(magpie, garden)
        .expect("seed: place magpie");
    world
        .relate::<Nest>(magpie, nest)
        .expect("seed: wire the magpie's nest");

    // A second live agent sharing the garden: a hungry field mouse with a crust of
    // bread. Its single drive is hunger, and it exercises the planner's mid-search
    // binding: the consume goal is `fed(actor)`, about the mouse, so the food it
    // must find never appears in the goal; the planner binds it in `eat`'s guard
    // against what the mouse knows, then plans `take -> eat`. Once it eats, the crust
    // is spent and the mouse rests fed. See `docs/architecture/agency/drives.md`.
    let bread = spawn(world, |b| {
        b.add(Item);
        b.add(Edible);
        b.add(Name("a crust of bread".into()));
        b.add(Description(
            "A dry crust of bread, dropped and forgotten among the weeds.".into(),
        ));
    });
    world.move_entity(bread, garden).expect("seed: place bread");
    let mouse = creature(
        world,
        "a field mouse",
        "A small brown field mouse, whiskers twitching as it noses about the garden.",
    );
    world
        .insert(mouse, Hunger { pang: 0 })
        .expect("seed: initialize hunger drive");
    world.move_entity(mouse, garden).expect("seed: place mouse");

    let avatar = avatar(
        world,
        "a weathered adventurer",
        "A weathered adventurer, road dust still on well-worn boots.",
    );
    world.move_entity(avatar, hall).expect("seed: place avatar");

    let drone = creature(
        world,
        "a patrol drone",
        "A battered patrol drone idles on its treads, lenses whirring as they track you.",
    );
    world.move_entity(drone, hall).expect("seed: place drone");
    world
        .relate::<Controls>(drone, avatar)
        .expect("seed: wire control");

    // The two sequence demonstrators on one skeleton: a clockwork sentry that
    // patrols hall <-> garden forever (a repeating movement program, its "wait"
    // beats expressed as the inter-beat delays), and a torch that burns out (a
    // finite program whose terminal beat destroys the carrier, which the
    // `death_cry` reaction then narrates). See `docs/architecture/sequences.md`.
    let patrol = program(
        world,
        vec![
            Beat {
                delay: PATROL_BEAT,
                intent: Intent::Move {
                    dir: "north".into(),
                },
            },
            Beat {
                delay: PATROL_BEAT,
                intent: Intent::Move {
                    dir: "south".into(),
                },
            },
        ],
    );
    let sentry = creature(
        world,
        "a clockwork sentry",
        "A clockwork sentry paces a fixed beat, gears ticking behind a dented breastplate.",
    );
    world.move_entity(sentry, hall).expect("seed: place sentry");
    attach(world, sentry, patrol, true).expect("seed: attach patrol");

    let burn = program(
        world,
        vec![Beat {
            delay: TORCH_LIFETIME,
            intent: Intent::Destroy,
        }],
    );
    // The torch carries aliases (`light`, `flame`) that its name does not contain,
    // to exercise the resolver's alias tier out of the box.
    let torch = spawn(world, |b| {
        b.add(Item);
        b.add(Name("a guttering torch".into()));
        b.add(Description(
            "A pitch-soaked torch, its flame guttering low as it burns toward the grip.".into(),
        ));
        b.add(Aliases(vec!["light".into(), "flame".into()]));
    });
    world.move_entity(torch, hall).expect("seed: place torch");
    attach(world, torch, burn, false).expect("seed: attach torch burn-out");

    // A stationary foe for combat: a giant rat in the cellar, with hit points but
    // no `Wander` marker so it holds still to be fought. The avatar's Strength-5
    // blows drop its 8 HP in two hits, the second firing the death cry.
    let rat = spawn(world, |b| {
        b.add(Creature);
        b.add(GiftRecipient);
        b.add(Name("a giant rat".into()));
        b.add(Description(
            "A giant rat the size of a dog, yellow teeth bared, cornered and hissing.".into(),
        ));
        b.add(Health { current: 8, max: 8 });
    });
    world.move_entity(rat, cellar).expect("seed: place rat");
    Ok(())
}

/// Spawn a program entity carrying a `Program`. A program is location-less,
/// shared content referenced by id from a `Sequences` instance.
fn program(world: &mut World, beats: Vec<Beat>) -> EntityId {
    spawn(world, |b| {
        b.add(Program(beats));
    })
}

/// The `@play` policy: choose which actor a connection comes to drive. The floor
/// records the attachment; this only selects. For now every principal gets the
/// seeded player avatar; a real app can use the supplied account identity to
/// select one of that account's characters.
pub fn choose_actor(world: &World, _account: Option<musce::auth::AccountId>) -> Option<EntityId> {
    find_player(world)
}

/// Find the player avatar in the world. Returns the first `Player` entity, of
/// which the seed makes exactly one. The real flow will instead resolve the
/// account's chosen character.
fn find_player(world: &World) -> Option<EntityId> {
    world
        .query::<(&musce::world::Id, &Player)>()
        .iter()
        .next()
        .map(|(id, _)| id.0)
}

fn room(world: &mut World, name: &str, desc: &str) -> EntityId {
    spawn(world, |b| {
        b.add(Locus);
        b.add(Name(name.into()));
        b.add(Description(desc.into()));
    })
}

fn item(world: &mut World, name: &str, desc: &str) -> EntityId {
    spawn(world, |b| {
        b.add(Item);
        b.add(Name(name.into()));
        b.add(Description(desc.into()));
    })
}

fn avatar(world: &mut World, name: &str, desc: &str) -> EntityId {
    spawn(world, |b| {
        b.add(Player);
        b.add(GiftRecipient);
        // No permission marker on the body: admin authority is account-scoped. See
        // docs/architecture/authorization.md.
        b.add(Name(name.into()));
        b.add(Description(desc.into()));
        // A stat block so the avatar can fight: `attack` reads Strength for damage.
        // No `Health` yet, because nothing damages the player back (retaliation is
        // a later consumer).
        b.add(Special {
            strength: 5,
            ..Default::default()
        });
    })
}

fn creature(world: &mut World, name: &str, desc: &str) -> EntityId {
    spawn(world, |b| {
        b.add(Creature);
        b.add(GiftRecipient);
        b.add(Name(name.into()));
        b.add(Description(desc.into()));
    })
}

fn spawn(world: &mut World, f: impl FnOnce(&mut EntityBuilder)) -> EntityId {
    let mut b = EntityBuilder::new();
    f(&mut b);
    world.spawn(b).expect("seed: spawn entity")
}

/// Spawn an exit entity leading from `from` to `to`, named `name` (its direction),
/// wiring both endpoint relations.
fn link(world: &mut World, from: EntityId, to: EntityId, name: &str) {
    let exit = spawn(world, |b| {
        b.add(Exit);
        b.add(Name(name.into()));
    });
    world
        .relate::<LeadsFrom>(exit, from)
        .expect("seed: exit origin");
    world
        .relate::<LeadsTo>(exit, to)
        .expect("seed: exit destination");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exits::ExitQueries;

    #[test]
    fn seed_links_rooms_and_places_things() {
        let mut w = World::new();
        crate::systems::register(&mut w);
        seed(&mut w, None).unwrap();

        // The seed makes exactly one player avatar, standing in a room.
        let avatar = find_player(&w).expect("seed places a player");
        let start = w.enclosing_locus(avatar).expect("avatar is in a room");

        // North out of the start room reaches a room.
        let north = w
            .exits_of(start)
            .iter()
            .copied()
            .find(|&e| w.name_of(e).as_deref() == Some("north"))
            .expect("a north exit out of the start room");
        assert!(w.exit_destination(north).is_some());
    }

    #[test]
    fn choose_actor_selects_the_seeded_avatar() {
        let mut w = World::new();
        crate::systems::register(&mut w);
        seed(&mut w, None).unwrap();
        assert_eq!(choose_actor(&w, None), find_player(&w));
        assert!(choose_actor(&w, None).is_some());
    }

    #[test]
    fn seed_wires_a_controllable_drone() {
        let mut w = World::new();
        crate::systems::register(&mut w);
        seed(&mut w, None).unwrap();
        let avatar = find_player(&w).expect("seed places a player");

        // The avatar controls exactly one thing, in the same room as the avatar.
        let controlled = w.sources_of::<Controls>(avatar);
        assert_eq!(controlled.len(), 1);
        let drone = controlled[0];
        assert_eq!(w.target_of::<Controls>(drone), Some(avatar));
        assert_eq!(w.enclosing_locus(drone), w.enclosing_locus(avatar));
    }

    #[test]
    fn seed_wires_the_sequence_demonstrators() {
        use crate::sequences::Sequences;
        let mut w = World::new();
        crate::systems::register(&mut w);
        seed(&mut w, None).unwrap();

        // The sentry runs one repeating patrol; the torch runs one finite burn.
        let sentry = find_described(&w, "clockwork sentry").expect("a seeded sentry");
        let patrol = sequences_of(&w, sentry);
        assert_eq!(patrol.len(), 1);
        assert!(patrol[0].repeat, "the patrol repeats");

        let torch = find_described(&w, "guttering torch").expect("a seeded torch");
        let burn = sequences_of(&w, torch);
        assert_eq!(burn.len(), 1);
        assert!(!burn[0].repeat, "the torch is a one-shot");

        fn sequences_of(w: &World, e: EntityId) -> Vec<crate::sequences::Instance> {
            w.get::<Sequences>(e)
                .map(|s| s.0.clone())
                .expect("entity carries Sequences")
        }
    }

    /// First entity whose `Name` contains `needle`, for finding seeded content by
    /// its handle in tests.
    fn find_described(w: &World, needle: &str) -> Option<EntityId> {
        w.query::<(&musce::world::Id, &Name)>()
            .iter()
            .find(|(_, n)| n.0.contains(needle))
            .map(|(id, _)| id.0)
    }
}
