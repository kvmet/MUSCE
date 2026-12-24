//! The one crate an app depends on. `musce` re-exports the engine's app-facing
//! surface and nothing else: an app programs against this, never against the
//! internal crates (`musce_core`, `musce_action`, `musce_host`, ...) directly.
//!
//! The re-exports are grouped by concept (`world`, `action`, `store`, `wire`),
//! not by originating crate, so a public path here is decoupled from which
//! internal crate currently holds the type. Moving `Ctx` between crates, or
//! merging two crates, does not move `musce::action::Ctx`. This facade is the
//! only stability contract; the internal split stays free to churn behind it.
//!
//! `musce_ref` depends on this crate alone for its binary, which makes the
//! surface self-testing: a gap is a compile error there, not a discovery by a
//! downstream consumer. See `docs/architecture/engine-and-app.md`.

pub use musce_macros::affordance;

/// Identity, components, relations, and the world queries: the `musce_core`
/// layer an app builds its entities and rules on.
pub mod world {
    pub use musce_core::marker;
    pub use musce_core::{Json, Map};

    pub use musce_core::{
        AcyclicRelation, Cascade, Containment, RelTarget, Relation, RelationError, RelationRole,
        Walk,
    };
    pub use musce_core::{
        Component, ComponentBlob, ComponentRole, Description, EntityBuilder, Id, Locus, Name,
        NamedComponent, RegistryError,
    };
    pub use musce_core::{Controls, Focus, FocusError};
    pub use musce_core::{DestroyCause, Fact};
    pub use musce_core::{EntityBlob, LoadError, Snapshot};
    pub use musce_core::{EntityId, MutateError, World};
}

/// Verbs, dispatch, the structural mutation path, and the perception/emit
/// channel: the `musce_action` layer an app's verbs and systems run
/// through.
pub mod action {
    pub use musce_action::actor_name;
    pub use musce_action::{Abort, Exhausted, Meter};
    pub use musce_action::{Actors, Audience, Event, StagedEvent, resolve};
    pub use musce_action::{
        AdapterError, AffordanceDefinition, AffordanceHandler, AffordanceRegistry,
        AffordanceRegistryBuilder, BindingError, ClassifiedOffer, EffectContractError,
        EffectOracle, HandlerOutcome, InputCandidates, NarrationCtx, OfferProposal, OfferStatus,
        PerformCtx, PerformError, PerformOutcome, Refusal, RegistryError, SchemaError,
        TypedHandlerOutcome,
    };
    pub use musce_action::{ApplyError, Mutation, MutationKind, apply};
    pub use musce_action::{Body, Present, RenderError, RenderNode};
    pub use musce_action::{
        Caller, CommandTable, Gate, QueueInput, VerbFn, dispatch_command, dispatch_perform,
    };
    pub use musce_action::{CapId, CapRegistry, CapSet, Verdict};
    pub use musce_action::{
        ColdOp, Ctx, Dispatched, NoSessions, SessionView, System, SystemCtx, run_systems,
    };
    pub use musce_action::{EventBatch, ObservationQueue, Output};
    pub use musce_action::{GaugeDirection, GaugeId, GaugeLevel, GaugeTarget};
    pub use musce_action::{SCREENREADER, Setting, SettingRegistry, Settings};

    /// Canonical typed affordance schemas and action values.
    pub mod schema {
        pub use musce_action::schema::*;
    }

    /// Typed state readers and qualitative gauge evaluation for canonical
    /// affordance conditions.
    pub mod state {
        pub use musce_action::state::*;
    }
}

/// Durable storage. `WorldStore` is the app-facing handle, chosen by URL scheme
/// at connect time; the concrete backends stay internal so an app names one type
/// whether it runs on SQLite or Postgres.
pub mod store {
    pub use musce_persistence::{Error, KvStore, Loaded, Persistence, SCHEMA_VERSION, WorldStore};
}

/// The wire vocabulary an app's output addresses: connection identity and the
/// event kinds a handler emits.
pub mod wire {
    pub use musce_proto::{
        AffordanceValue, ConnectionId, Entity, EventKind, InputCandidates, Offer, OfferStatus,
        ParameterBinding, ParameterDecl, ParameterMode, ParameterSort, Performed, SnapshotData,
        WireId,
    };
}

/// The authentication surface an app supplies to the runtime: the login veto and
/// the restricted account view it inspects. Capabilities live under `action` (an
/// authorization concern), and account identity/hashing under `musce_auth`, exposed
/// here once an app needs to build real credentials.
pub mod auth {
    pub use musce_host::{AccountId, AccountView, LoginVeto};
}

/// Generic secondary indexes over a component, behind the `musce_index` feature. An
/// app enables `features = ["musce_index"]` and reaches the index machinery here;
/// an app that does not is unaffected.
#[cfg(feature = "musce_index")]
pub mod index {
    pub use musce_index::*;
}

/// The optional planner side of the agency subsystem (the planner, its `Weights`
/// seam, the arbiter, and the pursuit driver), behind the `musce_agency` feature.
/// The affordance vocabulary it plans over is non-optional engine surface under
/// [`action`]. An app enables `features = ["musce_agency"]` and reaches it here.
/// See `docs/architecture/agency/` and `docs/architecture/affordances.md`.
#[cfg(feature = "musce_agency")]
pub mod agency {
    pub use musce_agency::*;
}

// The composition-root API: what an app's `main` wires up and hands to `run`.
pub use musce_host::{
    App, BuildAffordances, ChooseActor, Config, Disclosure, InteractionCtx, InteractionPolicy,
    LISTEN_ADDR, NetworkConfig, NetworkLimits, Register, RunReport, RuntimeLimits, SAVE_EVERY,
    Seed, TICK_INTERVAL, TcpListenerConfig, TickCtx, WS_LISTEN_ADDR, WebSocketListenerConfig, run,
};

/// The high-frequency surface, for `use musce::prelude::*;`. Curated, not a glob
/// of everything: the types an app touches on nearly every screen (the world
/// handle, the command context, the mutation path, the common components), so the
/// canonical grouped paths stay available without forcing dozens of imports.
pub mod prelude {
    pub use crate::action::{Ctx, Mutation, SystemCtx, apply};
    pub use crate::world::EntityBuilder;
    pub use crate::world::{Description, EntityId, Json, Locus, Name, NamedComponent, World};
    pub use crate::{App, Config, run};
}
