//! `musce_ref`: the minimal reference game that ships in this repo. It owns all
//! game content (the verbs and how they parse, the seed world, name resolution,
//! narration prose, the takeable rule, the `@play` actor policy) and builds the
//! [`App`] the engine runtime is parameterized over. The engine crates stay
//! content-free; a real game forks this crate and replaces its content. See
//! `docs/architecture/engine-and-app.md`.

mod admin;
mod affordances;
pub mod agency;
mod consume;
mod exits;
mod hoard;
mod home;
mod kinds;
mod memory;
mod names;
mod narration;
mod perception;
mod pointing;
mod seed;
mod sequences;
pub mod spatial;
mod systems;
mod verbs;

use std::sync::Arc;

use musce::App;
use musce::action::CapRegistry;
use musce::action::{Mutation, apply};
use musce::world::World;

/// Build the reference game: its bare and admin command tables, its world seed,
/// its `@play` actor policy, the tick-loop systems it runs, the world-type
/// registration the runtime applies before load, and its capability vocabulary. The
/// admin table interns its caps into the registry as it wires its gates, so the
/// registry is built first and handed over alongside the tables. `main` (and the
/// end-to-end test) pass this to `musce::run`.
pub fn app() -> App {
    let mut caps = CapRegistry::new();
    let admin = admin::commands(&mut caps);
    App {
        commands: verbs::commands(),
        admin,
        seed: seed::seed,
        choose_actor: seed::choose_actor,
        systems: vec![
            // First, so later systems in the same tick read the updated index.
            spatial::maintain,
            systems::wander,
            hoard::hoard,
            consume::consume,
            // Before pursuit, so a replan reads what each creature sees now.
            memory::remember,
            // After the drives, so a goal pursued this tick plans this tick.
            agency::pursue,
            sequences::sequence_sweep,
            systems::reap_depleted,
            systems::death_cry,
        ],
        register: systems::register,
        affordances: affordances::build,
        caps: Arc::new(caps),
        settings: Default::default(),
        // This reference game gates no logins beyond the engine's own `Disabled`
        // hard gate, so it admits every authenticated account.
        login_veto: |_| Ok(()),
        // This game's cold content is a book's text, stored as UTF-8. Decoding is
        // the game's job (it owns the encoding); the engine's cold task calls this
        // and never interprets the bytes. Non-UTF-8 is corruption on this path, so
        // it surfaces a line rather than showing replacement glyphs.
        decode_cold: |bytes| {
            String::from_utf8(bytes.to_vec()).map_err(|_| "The text is unreadable.".to_string())
        },
        // The pointing web client's seams: the containment snapshot and the
        // app-owned exposure/validation policy around canonical actions.
        snapshot: pointing::snapshot,
        interactions: musce::InteractionPolicy {
            can_reference: pointing::can_reference,
            offers: pointing::offers,
            validate: pointing::validate,
            ..musce::InteractionPolicy::none()
        },
    }
}

/// Apply a mutation whose failure modes the caller has already structurally ruled
/// out (a being into a room cannot cycle; a freshly resolved target exists; a
/// hardcoded relation kind is registered). The `Ok` subject is discarded; on the
/// should-never-happen `ApplyError` this logs loudly with `context` and returns
/// `false`, so the caller degrades (a bland message, a skipped step) without
/// swallowing the bug silently or panicking the long-lived sim over one wedged
/// mutation. Use `apply` directly when you need the new id back, or when the
/// failure is reachable play (a real cycle a player can construct, as in `take`).
pub(crate) fn apply_or_log(world: &mut World, action: Mutation, context: &str) -> bool {
    match apply(world, action) {
        Ok(_) => true,
        Err(e) => {
            tracing::error!(error = %e, context, "a mutation failed unexpectedly");
            false
        }
    }
}

#[cfg(test)]
fn event_text(staged: &musce::action::StagedEvent) -> String {
    staged.event.body.text(&Default::default()).unwrap()
}

#[cfg(test)]
fn witness(world: &mut World, room: musce::world::EntityId) -> musce::world::EntityId {
    let mut builder = musce::world::EntityBuilder::new();
    builder.add(kinds::Player);
    let observer = world.spawn(builder).unwrap();
    world.move_entity(observer, room).unwrap();
    observer
}

#[cfg(test)]
fn heard(out: &[musce::action::StagedEvent], observer: musce::world::EntityId) -> Vec<String> {
    out.iter()
        .filter(|o| o.event.to == musce::action::Audience::Entity(observer))
        .map(event_text)
        .collect()
}
