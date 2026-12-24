use std::any::TypeId;
use std::collections::{HashMap, HashSet};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::id::EntityId;

mod finite;

pub(crate) mod sealed {
    pub trait Sealed {}
}

/// Who writes a [`Component`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentRole {
    /// [`Id`], assigned by `spawn`.
    Identity,
    /// A relation's forward link, written by `relate`/`unrelate`.
    RelationLink,
    /// A [`NamedComponent`], written through the component mutators.
    Stored,
}

/// A type an entity can carry and `World` can read: every [`NamedComponent`], plus
/// the two the core writes itself, [`Id`] and a relation's forward link
/// ([`RelTarget`](crate::RelTarget)). Sealed, so the readable set is exactly that.
///
/// ```compile_fail,E0277
/// use musce_core::{Component, ComponentRole};
/// #[derive(serde::Serialize, serde::Deserialize)]
/// struct Scratch;
/// impl Component for Scratch {
///     const STORED_AS: &'static str = "scratch";
///     const ROLE: ComponentRole = ComponentRole::Stored;
/// }
/// ```
pub trait Component: Send + Sync + Serialize + DeserializeOwned + sealed::Sealed + 'static {
    /// The key this component is stored under in the per-entity JSON blob.
    const STORED_AS: &'static str;
    const ROLE: ComponentRole;
}

impl<C: NamedComponent> Component for C {
    const STORED_AS: &'static str = C::TAG;
    const ROLE: ComponentRole = ComponentRole::Stored;
}

/// A component an app defines and writes, identified by a stable string tag in the
/// per-entity JSON blob. Use finite floats and JSON-compatible map keys.
/// Snapshot capture checks that the component decodes. The app must choose a
/// representation that preserves the meaning of the data across a save and load.
///
/// Apps must keep persisted and indexed state immutable through shared reads and
/// any aliases retained after insertion. A shared write through a lock or atomic
/// bypasses the write revision, dirty set and change facts.
/// Use [`World::modify`](crate::World::modify) for in-place changes.
///
/// `Id` and relation forward links are not `NamedComponent`, so the typed write
/// paths cannot name them:
///
/// ```compile_fail,E0277
/// use musce_core::{EntityId, Id, World};
/// let mut world = World::new();
/// let _ = world.insert(EntityId(1), Id(EntityId(2)));
/// ```
///
/// ```compile_fail,E0277
/// use musce_core::{Containment, EntityId, RelTarget, World};
/// let mut world = World::new();
/// let _ = world.insert(EntityId(1), RelTarget::<Containment>::new(EntityId(2)));
/// ```
///
/// ```compile_fail,E0277
/// use musce_core::{Containment, RelTarget, World};
/// World::new().register_component::<RelTarget<Containment>>();
/// ```
pub trait NamedComponent: Send + Sync + Serialize + DeserializeOwned + 'static {
    const TAG: &'static str;
}

impl<C: NamedComponent> sealed::Sealed for C {}

// --- built-in components -------------------------------------------------

/// Global identity, present on every entity. Lets us recover an entity's
/// `EntityId` while iterating, and round-trips through the blob.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Id(pub EntityId);
impl Id {
    pub const TAG: &'static str = "id";
}
impl sealed::Sealed for Id {}
impl Component for Id {
    const STORED_AS: &'static str = Id::TAG;
    const ROLE: ComponentRole = ComponentRole::Identity;
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Description(pub String);
impl NamedComponent for Description {
    const TAG: &'static str = "description";
}

/// The short prose name a player types or sees to refer to an entity (an exit's
/// direction like "north", an item's noun phrase like "a brass key"). The primary
/// in-character handle: the match key the name resolver keys off and the token
/// narration displays. General, not exit-specific. Distinct from Description,
/// which is the longer prose a `look`/`examine` reveals.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Name(pub String);
impl NamedComponent for Name {
    const TAG: &'static str = "name";
}

/// Define a kind marker: a zero-sized [`NamedComponent`] that archetypal queries
/// filter on. Its serde impls come with it, so the caller needs no serde dependency.
/// A marker persists as JSON `null` under its tag.
///
/// ```
/// musce_core::marker!(
///     /// A movable object.
///     pub Item, "item"
/// );
/// assert_eq!(<Item as musce_core::NamedComponent>::TAG, "item");
/// ```
#[macro_export]
macro_rules! marker {
    ($(#[$meta:meta])* $vis:vis $name:ident, $tag:literal) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default)]
        $vis struct $name;
        impl $crate::__private::serde::Serialize for $name {
            fn serialize<S: $crate::__private::serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                serializer.serialize_unit_struct(stringify!($name))
            }
        }
        impl<'de> $crate::__private::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::__private::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                <() as $crate::__private::serde::Deserialize>::deserialize(deserializer)
                    .map(|()| $name)
            }
        }
        impl $crate::NamedComponent for $name {
            const TAG: &'static str = $tag;
        }
    };
}

// The one kind the engine itself reasons about: `Locus`, a scope boundary in the
// containment tree. The engine finds an entity's nearest enclosing `Locus`
// (`enclosing_locus`) and snapshots it at destruction (the `Fact` channel's
// `last_locus`); it assigns the boundary no further meaning. An app decides what a
// Locus *is*: the reference app tags its rooms with it, so co-located entities in
// a room share a perception scope, but a non-MUD application could make its loci
// anything. Everything the engine only stores and never interprets (item,
// creature, container, a player avatar, an exit, and the connectivity between
// loci) is app vocabulary and lives in the app, registered through
// `App.register`; see docs/architecture/engine-and-app.md. Permissions are not a
// marker on the actor: authorization is account-scoped (see
// docs/architecture/authorization.md).
crate::marker!(pub Locus, "locus");

// --- typed blob builder --------------------------------------------------

/// Builds a tag->value component blob from typed components, so statically-known
/// content names Rust types and the tags fall out of `NamedComponent::TAG`. The
/// finished `Value` is the same tag-keyed object `Mutation::Create`/`World::create`
/// already consume; only its construction is typed, so a tag typo is a type error
/// rather than a runtime one. The raw tag->value path serves genuinely runtime
/// input (e.g. `@set` from a user).
#[derive(Default)]
pub struct ComponentBlob {
    map: Map<String, Value>,
}

impl ComponentBlob {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a known valid component. Panics on encoding failure.
    pub fn with<C: NamedComponent>(self, c: C) -> Self {
        self.try_with(c).unwrap_or_else(|error| panic!("{error}"))
    }

    /// Add one typed component under `C::TAG`, reporting JSON encoding errors.
    pub fn try_with<C: NamedComponent>(mut self, c: C) -> Result<Self, RegistryError> {
        self.map.insert(C::TAG.to_owned(), encode(&c, None, false)?);
        Ok(self)
    }

    /// The finished tag->value object, ready for `Mutation::Create { components }`.
    pub fn build(self) -> Value {
        Value::Object(self.map)
    }
}

// --- typed entity builder ------------------------------------------------

/// The components a new entity starts with, for [`World::spawn`](crate::World::spawn).
/// `add` takes only a [`NamedComponent`], so identity and relation links cannot be
/// built in; `spawn` assigns the first and `relate` the second.
///
/// ```compile_fail,E0277
/// use musce_core::{EntityBuilder, EntityId, Id};
/// EntityBuilder::new().add(Id(EntityId(1)));
/// ```
#[derive(Default)]
pub struct EntityBuilder {
    pub(crate) components: hecs::EntityBuilder,
    pub(crate) types: Vec<(TypeId, &'static str)>,
}

impl EntityBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one component, replacing an earlier one of the same type.
    pub fn add<C: NamedComponent>(&mut self, component: C) -> &mut Self {
        self.types.push((TypeId::of::<C>(), C::TAG));
        self.components.add(component);
        self
    }
}

// --- registry ------------------------------------------------------------

type DeserFn = fn(&mut hecs::EntityBuilder, Value) -> Result<(), serde_json::Error>;
type InsertFn = fn(&mut hecs::World, hecs::Entity, Value) -> Result<(), serde_json::Error>;
type RemoveFn = fn(&mut hecs::World, hecs::Entity) -> bool;
type GetFn = fn(EntityId, hecs::EntityRef, bool) -> Result<Option<Value>, RegistryError>;
type HasFn = for<'a> fn(hecs::EntityRef<'a>) -> bool;

fn deser_one<C: Component>(b: &mut hecs::EntityBuilder, v: Value) -> Result<(), serde_json::Error> {
    let c: C = serde_json::from_value(v)?;
    b.add(c);
    Ok(())
}

/// Deserialize one component and overwrite it on a live entity.
fn insert_one<C: Component>(
    ecs: &mut hecs::World,
    e: hecs::Entity,
    v: Value,
) -> Result<(), serde_json::Error> {
    let c: C = serde_json::from_value(v)?;
    let _ = ecs.insert_one(e, c);
    Ok(())
}

/// Remove one component from a live entity (no-op if absent).
fn remove_one<C: Component>(ecs: &mut hecs::World, e: hecs::Entity) -> bool {
    ecs.remove_one::<C>(e).is_ok()
}

fn has_one<C: Component>(er: hecs::EntityRef) -> bool {
    er.has::<C>()
}

fn encode<C: Component>(
    component: &C,
    entity: Option<EntityId>,
    check_load: bool,
) -> Result<Value, RegistryError> {
    let error = |source| RegistryError::Encode {
        entity,
        tag: C::STORED_AS,
        source,
    };
    let value = finite::to_value(component).map_err(error)?;
    // Identity and links are u64. Both core text types accept every string.
    if check_load
        && C::ROLE == ComponentRole::Stored
        && TypeId::of::<C>() != TypeId::of::<Name>()
        && TypeId::of::<C>() != TypeId::of::<Description>()
    {
        // Parsing stored JSON text can reject deep containers or change floats.
        let stored = match &value {
            Value::Null | Value::Bool(_) | Value::String(_) => value.clone(),
            Value::Number(n) if !n.is_f64() => value.clone(),
            _ => serde_json::from_slice(&serde_json::to_vec(&value).map_err(error)?)
                .map_err(error)?,
        };
        serde_json::from_value::<C>(stored).map_err(error)?;
    }
    Ok(value)
}

fn get_one<C: Component>(
    id: EntityId,
    er: hecs::EntityRef,
    check_load: bool,
) -> Result<Option<Value>, RegistryError> {
    er.get::<&C>()
        .map(|c| encode(&*c, Some(id), check_load))
        .transpose()
}

/// Drives per-entity JSON (de)serialization from a set of registered component
/// types. Only registered types are written; `World` refuses to store any other.
#[derive(Default)]
pub(crate) struct ComponentRegistry {
    /// In registration order, which is the key order of a serialized entity.
    sers: Vec<(&'static str, GetFn)>,
    desers: HashMap<&'static str, DeserFn>,
    inserts: HashMap<&'static str, InsertFn>,
    removes: HashMap<&'static str, RemoveFn>,
    gets: HashMap<&'static str, GetFn>,
    has: HashMap<&'static str, HasFn>,
    relation_tags: HashSet<&'static str>,
    /// A registered component's Rust type back to its tag.
    type_tags: HashMap<TypeId, &'static str>,
}

impl ComponentRegistry {
    /// Register `C` under its tag. Panics on a duplicate tag: registration is startup
    /// wiring, and a second type under one tag would shadow the first in every map.
    pub fn register<C: Component>(&mut self) {
        let tag = C::STORED_AS;
        assert!(
            !self.desers.contains_key(tag),
            "component tag {tag:?} is already registered; tags must be unique"
        );
        self.sers.push((tag, get_one::<C>));
        self.desers.insert(tag, deser_one::<C>);
        self.inserts.insert(tag, insert_one::<C>);
        self.removes.insert(tag, remove_one::<C>);
        self.gets.insert(tag, get_one::<C>);
        self.has.insert(tag, has_one::<C>);
        self.type_tags.insert(TypeId::of::<C>(), tag);
    }

    /// The tag `C` was registered under, or `None` if it never was.
    pub fn tag_of<C: 'static>(&self) -> Option<&'static str> {
        self.tag_of_type(TypeId::of::<C>())
    }

    /// [`ComponentRegistry::tag_of`] by runtime `TypeId`, for an `EntityBuilder`'s
    /// erased component list.
    pub fn tag_of_type(&self, ty: TypeId) -> Option<&'static str> {
        self.type_tags.get(&ty).copied()
    }

    /// Resolve a runtime tag string to its interned `&'static str` key, or `None`
    /// if unregistered. The tag-driven mutation paths hold a borrowed `&str` but a
    /// `ComponentChanged` fact carries a `&'static str`; this recovers the static
    /// form from the registry's own keys.
    pub fn static_tag(&self, tag: &str) -> Option<&'static str> {
        self.desers.get_key_value(tag).map(|(k, _)| *k)
    }

    /// Mark a tag as a relation forward-link. The live mutation paths refuse it,
    /// routing the caller to `move_entity`/`relate`. Populated by `register_relation`.
    pub fn mark_relation_tag(&mut self, tag: &'static str) {
        self.relation_tags.insert(tag);
    }

    pub fn is_relation_tag(&self, tag: &str) -> bool {
        self.relation_tags.contains(tag)
    }

    /// Deserialize one component from `v` and overwrite it on a live entity.
    pub fn insert_component(
        &self,
        ecs: &mut hecs::World,
        e: hecs::Entity,
        tag: &str,
        v: Value,
    ) -> Result<(), RegistryError> {
        let f = self
            .inserts
            .get(tag)
            .ok_or_else(|| RegistryError::UnknownComponent(tag.to_string()))?;
        f(ecs, e, v)?;
        Ok(())
    }

    /// Remove one component by tag from a live entity. Returns whether it was
    /// present.
    pub fn remove_component(
        &self,
        ecs: &mut hecs::World,
        e: hecs::Entity,
        tag: &str,
    ) -> Result<bool, RegistryError> {
        let f = self
            .removes
            .get(tag)
            .ok_or_else(|| RegistryError::UnknownComponent(tag.to_string()))?;
        Ok(f(ecs, e))
    }

    /// Whether the component registered under `tag` is on the entity. Errors
    /// only when the tag is not registered.
    pub fn has_component(&self, er: hecs::EntityRef, tag: &str) -> Result<bool, RegistryError> {
        let f = self
            .has
            .get(tag)
            .ok_or_else(|| RegistryError::UnknownComponent(tag.to_string()))?;
        Ok(f(er))
    }

    /// Serialize just one named component back to JSON; `None` if absent on the
    /// entity. Reports unknown tags and encoding errors.
    pub fn component_value(
        &self,
        id: EntityId,
        er: hecs::EntityRef,
        tag: &str,
    ) -> Result<Option<Value>, RegistryError> {
        let f = self
            .gets
            .get(tag)
            .ok_or_else(|| RegistryError::UnknownComponent(tag.to_string()))?;
        f(id, er, false)
    }

    pub fn serialize_entity(
        &self,
        id: EntityId,
        er: hecs::EntityRef,
    ) -> Result<Value, RegistryError> {
        let mut map = Map::new();
        for (tag, get) in &self.sers {
            if let Some(value) = get(id, er, true)? {
                map.insert((*tag).to_string(), value);
            }
        }
        Ok(Value::Object(map))
    }

    pub fn deserialize_into(
        &self,
        data: &Value,
        b: &mut hecs::EntityBuilder,
    ) -> Result<(), RegistryError> {
        let obj = data.as_object().ok_or(RegistryError::NotObject)?;
        for (tag, v) in obj {
            let f = self
                .desers
                .get(tag.as_str())
                .ok_or_else(|| RegistryError::UnknownComponent(tag.clone()))?;
            f(b, v.clone())?;
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("entity data was not a JSON object")]
    NotObject,
    #[error("unknown component tag: {0}")]
    UnknownComponent(String),
    #[error("cannot encode component {tag:?}{}: {source}", .entity.map(|id| format!(" on {id:?}")).unwrap_or_default())]
    Encode {
        /// A typed blob can be built before the entity has an id.
        entity: Option<EntityId>,
        tag: &'static str,
        source: serde_json::Error,
    },
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "already registered")]
    fn register_rejects_duplicate_tag() {
        let mut reg = ComponentRegistry::default();
        reg.register::<Description>();
        reg.register::<Description>();
    }

    #[test]
    fn component_blob_keys_by_tag_with_marker_null_and_newtype_inner() {
        let blob = ComponentBlob::new()
            .with(Locus)
            .with(Description("x".into()))
            .build();
        assert_eq!(
            blob,
            serde_json::json!({ "locus": null, "description": "x" })
        );
    }
}
