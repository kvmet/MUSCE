//! The reference game's coordinate layer: an integer `XYZ` on rooms, and the
//! secondary index that answers range queries over it without scanning every
//! room. This is game vocabulary, not engine machinery: the engine never reads a
//! coordinate; it only carries the `xyz` component and the `ComponentChanged`
//! trigger the index rides on. So it lives here and registers through
//! `App.register`/`App.systems`, like any other game type.
//!
//! [`Spatial`] holds the game's indexes over `xyz` as typed fields: `cell`, a
//! spatial hash keyed by the cell a room falls in, so `near` retrieves a region by
//! unioning the buckets of the cells it covers. `Spatial` is derived, in-memory
//! state held in a `World` resource and rebuilt on boot; nothing about it
//! persists. See `docs/architecture/indexes.md`.

use musce::action::SystemCtx;
use musce::index::{Index, UnregisteredSource};
use musce::world::{EntityId, NamedComponent, World};
use serde::{Deserialize, Serialize};

/// A room's integer position. Rooms only: it exists for range and line-of-sight
/// queries between places, while ordinary containment (a thing in a room) stays
/// room-based. Registered for persistence in [`register`]; [`Spatial::build`] opts it
/// into tracking before its scan, so every later write feeds the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Xyz {
    pub x: i64,
    pub y: i64,
    pub z: i64,
}

impl NamedComponent for Xyz {
    const TAG: &'static str = "xyz";
}

/// Edge length of a spatial-hash cell, in coordinate units, and the grid a range
/// query quantizes to. `near` retrieves every room in the cells a query region
/// covers, so this is a precision/lookups tradeoff: smaller cells hug the requested
/// radius more tightly but make more bucket lookups; larger cells mean fewer
/// lookups over a coarser region. Also the default `@nearby` radius.
pub const CELL: i64 = 10;

/// A spatial-hash cell coordinate: a room's `Xyz` floored to the cell grid.
pub type Cell = (i64, i64, i64);

fn cell_of(p: &Xyz) -> Cell {
    (
        p.x.div_euclid(CELL),
        p.y.div_euclid(CELL),
        p.z.div_euclid(CELL),
    )
}

/// Register the game's `xyz` component for persistence. [`Spatial::build`] owns
/// trigger tracking. Called from `App.register`, before load or seed.
pub(crate) fn register(world: &mut World) {
    world.register_component::<Xyz>();
}

/// The game's indexes over `xyz`, stored as a `World` resource.
pub struct Spatial {
    pub cell: Index<Xyz, Cell>,
}

impl Spatial {
    /// Build every index from a full scan of the world.
    pub fn build(world: &mut World) -> Result<Self, UnregisteredSource> {
        Ok(Spatial {
            cell: Index::build(world, cell_of)?,
        })
    }
}

/// `near` found no [`Spatial`] resource: the maintainer has not run yet.
#[derive(Debug, PartialEq, Eq)]
pub struct SpatialNotBuilt;

impl std::fmt::Display for SpatialNotBuilt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the spatial index is not built yet")
    }
}

impl std::error::Error for SpatialNotBuilt {}

/// The index maintainer, registered first in `App.systems` so later systems in
/// the same tick read the updated index. The first run builds [`Spatial`]; every
/// later tick applies the tick's facts. `Spatial` is taken out of the world so it
/// can reread components through `&World`, then put back.
pub(crate) fn maintain(ctx: &mut SystemCtx) {
    let spatial = match ctx.world.take_resource::<Spatial>() {
        Some(Spatial { mut cell }) => {
            cell.apply(ctx.world, ctx.facts);
            Spatial { cell }
        }
        None => Spatial::build(ctx.world).expect("`register` registers `xyz` before any tick"),
    };
    ctx.world.insert_resource(spatial);
}

/// An entity's coordinates, if it has any.
pub fn coords(world: &World, entity: EntityId) -> Option<Xyz> {
    world.get::<Xyz>(entity).map(|c| *c)
}

/// Rooms whose cell falls within `radius` of `center`, in arbitrary order. A pure
/// index retrieve: it enumerates the cell keys the query region covers and unions
/// their buckets, reading no room's position. The region is quantized to the cell
/// grid (`CELL`), so results are a superset of an exact sphere near the boundary; a
/// caller that needs exact distance filters this batch itself (the index does
/// retrieval, not geometry). Errors before the maintainer's first run builds the
/// index.
pub fn near(world: &World, center: &Xyz, radius: i64) -> Result<Vec<EntityId>, SpatialNotBuilt> {
    let idx = &world.resource::<Spatial>().ok_or(SpatialNotBuilt)?.cell;
    let (cx, cy, cz) = cell_of(center);
    let span = radius.div_euclid(CELL) + 1;
    let mut out = Vec::new();
    for dx in -span..=span {
        for dy in -span..=span {
            for dz in -span..=span {
                out.extend_from_slice(idx.get(&(cx + dx, cy + dy, cz + dz)));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce::world::EntityBuilder;

    fn place(world: &mut World, x: i64, y: i64, z: i64) -> EntityId {
        let mut b = EntityBuilder::new();
        b.add(Xyz { x, y, z });
        world.spawn(b).unwrap()
    }

    fn build_index(world: &mut World) {
        let spatial = Spatial::build(world).unwrap();
        world.insert_resource(spatial);
    }

    #[test]
    fn near_retrieves_the_covered_region() {
        let mut w = World::new();
        register(&mut w);
        let here = place(&mut w, 0, 0, 0);
        let close = place(&mut w, 3, 0, 0);
        let far = place(&mut w, 100, 0, 0); // cell (10,0,0), outside the covered span
        build_index(&mut w);

        let hits = near(&w, &Xyz { x: 0, y: 0, z: 0 }, 10).unwrap();
        assert!(hits.contains(&here) && hits.contains(&close));
        assert!(!hits.contains(&far));
    }

    #[test]
    fn near_spans_adjacent_cells() {
        // Two rooms straddling a cell boundary: the region unions both cells, not
        // just the center's.
        let mut w = World::new();
        register(&mut w);
        let a = place(&mut w, CELL - 1, 0, 0); // cell 0
        let b = place(&mut w, CELL + 1, 0, 0); // cell 1
        build_index(&mut w);

        let hits = near(
            &w,
            &Xyz {
                x: CELL - 1,
                y: 0,
                z: 0,
            },
            5,
        )
        .unwrap();
        assert!(hits.contains(&a) && hits.contains(&b));
    }

    #[test]
    fn near_errors_before_the_index_exists() {
        let w = World::new();
        assert_eq!(
            near(&w, &Xyz { x: 0, y: 0, z: 0 }, 10),
            Err(SpatialNotBuilt)
        );
    }
}
