use std::collections::BTreeMap;

use musce_core::{ComponentBlob, EntityBuilder, Json, Locus, NamedComponent, RegistryError, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
enum Reading {
    Optional(Option<f64>),
    Pair(u8, f32),
    Series { samples: Vec<BTreeMap<u8, f64>> },
    Grid(BTreeMap<(i32, i32), f64>),
    Raw(Json),
}
impl NamedComponent for Reading {
    const TAG: &'static str = "reading";
}

#[test]
fn invalid_values_report_the_component_in_every_encoding_path() {
    let mut world = World::new();
    world.register_component::<Reading>();
    let id = world.spawn(EntityBuilder::new()).unwrap();
    for bad in [
        Reading::Optional(Some(f64::NAN)),
        Reading::Pair(0, f32::INFINITY),
        Reading::Series {
            samples: vec![BTreeMap::from([(1, f64::NEG_INFINITY)])],
        },
        Reading::Grid(BTreeMap::from([((1, 2), 3.0)])),
    ] {
        assert!(matches!(
            ComponentBlob::new().try_with(bad.clone()),
            Err(RegistryError::Encode {
                entity: None,
                tag: Reading::TAG,
                ..
            })
        ));
        world.insert(id, bad).unwrap();
        for error in [
            world.component_value(id, Reading::TAG).unwrap_err(),
            world.try_snapshot().unwrap_err(),
        ] {
            assert!(matches!(
                error,
                RegistryError::Encode { entity: Some(entity), tag: Reading::TAG, .. } if entity == id
            ));
        }
    }
}

#[test]
fn nulls_and_valid_nested_values_keep_their_json_representation() {
    let mut world = World::new();
    world.register_component::<Reading>();
    for reading in [
        Reading::Optional(None),
        Reading::Pair(1, 1.25),
        Reading::Series {
            samples: vec![BTreeMap::from([(1, -2.5)])],
        },
    ] {
        let expected = serde_json::json!({"locus": null, "reading": reading});
        let blob = ComponentBlob::new()
            .try_with(Locus)
            .unwrap()
            .try_with(reading)
            .unwrap()
            .build();
        assert_eq!(blob, expected);
        let id = world.create(&blob).unwrap();
        let snapshot = world.try_snapshot().unwrap();
        let data = &snapshot.entities[0].data;
        assert_eq!(data.get("locus"), Some(&Json::Null));
        assert_eq!(data[Reading::TAG], expected[Reading::TAG]);
        assert_eq!(
            world.component_value(id, Reading::TAG).unwrap().as_ref(),
            data.get(Reading::TAG)
        );
    }
}

#[derive(Serialize, Deserialize)]
struct Asymmetric {
    #[serde(rename(serialize = "other"))]
    needed: u8,
}
impl NamedComponent for Asymmetric {
    const TAG: &'static str = "asymmetric";
}

#[test]
fn snapshot_requires_the_component_to_decode_its_own_json() {
    let mut world = World::new();
    world.register_component::<Asymmetric>();
    let mut builder = EntityBuilder::new();
    builder.add(Asymmetric { needed: 3 });
    let id = world.spawn(builder).unwrap();
    assert!(matches!(
        world.try_snapshot(),
        Err(RegistryError::Encode { entity: Some(entity), tag: Asymmetric::TAG, .. }) if entity == id
    ));
}

#[test]
fn snapshot_rejects_json_deeper_than_the_store_can_read() {
    let mut world = World::new();
    world.register_component::<Reading>();
    let deep = (0..128).fold(Json::Null, |value, _| Json::Array(vec![value]));
    let mut builder = EntityBuilder::new();
    builder.add(Reading::Raw(deep));
    let id = world.spawn(builder).unwrap();
    let reflected = world.component_value(id, Reading::TAG).unwrap().unwrap();
    assert!(serde_json::from_value::<Reading>(reflected).is_ok());
    assert!(matches!(
        world.try_snapshot(),
        Err(RegistryError::Encode { entity: Some(entity), tag: Reading::TAG, .. }) if entity == id
    ));
}
