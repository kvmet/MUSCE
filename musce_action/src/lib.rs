//! The action layer: the engine's in-app command surface over the structural
//! mutation path. Pure synchronous logic (no tokio), depending only on `musce_core`
//! (the world) and `musce_proto` (the incoming message and event vocabulary), so it stays fast
//! to test and free of the transport. It holds engine mechanism only; the verbs,
//! their parsing, name resolution, and the seed world are app content and live
//! in the reference app `musce_ref`. See `docs/architecture/mutations.md` and
//! `docs/architecture/engine-and-app.md`.
//!
//! The action layer connects these operations.
//! - [`apply`] writes a typed [`Mutation`] to the world, structurally only.
//! - the [`CommandTable`] looks an app's registered verbs up and
//!   `dispatch_command` runs them through a [`Ctx`] whose emit API is the surface
//!   verbs program against; the host points it at the embodiment or admin
//!   table per the input-stack frame.
//! - [`AffordanceRegistry`] freezes canonical schemas with their handlers, and
//!   `Ctx`/`SystemCtx` lend it actions through one shared performer.
//! - [`Output`] queues typed observations for systems and resolves deliveries
//!   to the connections that should see them.

mod audience;
mod bindings;
mod caps;
pub mod contract;
mod ctx;
mod dispatch;
mod event;
mod gauge;
mod meter;
mod mutation;
mod offers;
mod output;
pub mod perform;
mod registry;
mod render;
pub mod schema;
mod sessions;
mod settings;
pub mod state;

use musce_core::{EntityId, World};

pub use audience::{StagedEvent, resolve};
pub use bindings::Actors;
pub use caps::{CapId, CapSet, Verdict};
pub use contract::{EffectContractError, EffectOracle};
pub use ctx::{Caller, ColdOp, Ctx, Dispatched, System, SystemCtx, run_systems};
pub use dispatch::{
    CommandTable, Gate, QueueInput, VerbFn, dispatch_command, dispatch_command_with_audience,
    dispatch_perform, dispatch_perform_with_audience,
};
pub use event::{Audience, Body, Delivery, Event};
pub use gauge::{GaugeDirection, GaugeId};
pub use meter::{Abort, Exhausted, Meter};
pub use musce_proto::ConnectionId;
pub use mutation::{ApplyError, Mutation, MutationKind, apply};
pub use offers::{BindingError, ClassifiedOffer, InputCandidates, OfferProposal, OfferStatus};
pub use output::{EventBatch, ObservationQueue, Output};
pub use perform::{
    AdapterError, AffordanceDefinition, AffordanceHandler, AffordanceRegistry,
    AffordanceRegistryBuilder, HandlerOutcome, NarrationCtx, PerformCtx, PerformError,
    PerformOutcome, Refusal, RegistryError, SchemaError, TypedHandlerOutcome,
};
pub use registry::CapRegistry;
pub use render::{Present, RenderError, RenderNode};
pub use sessions::{NoSessions, SessionView};
pub use settings::{Preference, SCREENREADER, Setting, SettingRegistry, Settings};

/// The actor's own description, for floor confirmations like "You are now X."
/// `None` if the entity has no description. This is a plain component read, not
/// name *resolution* (matching a typed noun against descriptions), which is app
/// policy and lives in `musce_ref`.
pub fn actor_name(world: &World, actor: EntityId) -> Option<String> {
    world
        .get::<musce_core::Description>(actor)
        .map(|d| d.0.clone())
}
