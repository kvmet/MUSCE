use super::*;
use musce_core::{EntityBuilder, World};

#[tokio::test]
async fn connect_validates_app_identity_before_opening_either_backend() {
    for (id, version, field) in [
        ("", 1, "app_id"),
        ("a\0b", 1, "app_id"),
        ("a", 0, "app_version"),
    ] {
        for url in ["sqlite://invalid?unknown_option=true", "postgres://["] {
            assert!(matches!(
                WorldStore::connect(url, id, version).await,
                Err(Error::MalformedMetadata { key, .. }) if key == field
            ));
        }
    }
}

async fn assert_incompatible(store: &WorldStore, delta: &Snapshot) {
    assert!(
        matches!(store.load().await, Err(Error::InvalidSnapshot(message)) if message.contains("app"))
    );
    assert!(matches!(
        store.save(delta).await,
        Err(Error::InvalidSnapshot(message)) if message.contains("app")
    ));
}

#[tokio::test]
async fn app_identity_and_version_protect_even_an_emptied_world() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        assert!(store.load().await.unwrap().entities.is_empty());
        let mut world = World::new();
        let id = world.spawn(EntityBuilder::new()).unwrap();
        let mut delta = world.snapshot();
        delta.entities[0].data["count"] = 42.into();
        store.clone().save(&delta).await.unwrap();

        delta.entities[0].data["count"] = 43.into();
        store
            .execute("UPDATE meta SET value = 'other' WHERE key = 'app_id'")
            .await
            .unwrap();
        assert_incompatible(&store, &delta).await;
        store
            .execute("UPDATE meta SET value = 'test' WHERE key = 'app_id'")
            .await
            .unwrap();
        for version in [
            "UPDATE meta SET value = '1' WHERE key = 'app_version'",
            "UPDATE meta SET value = '3' WHERE key = 'app_version'",
        ] {
            store.execute(version).await.unwrap();
            assert_incompatible(&store, &delta).await;
        }
        store
            .execute("UPDATE meta SET value = '2' WHERE key = 'app_version'")
            .await
            .unwrap();
        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.entities[0].data["count"], 42);
        assert_eq!(loaded.schema_version, SCHEMA_VERSION);

        world.despawn(id);
        let deletion = world.snapshot();
        store.save(&deletion).await.unwrap();
        world.confirm_saved(&deletion.deletes);
        let loaded = store.load().await.unwrap();
        assert!(loaded.entities.is_empty());
        assert_eq!(loaded.next_id, world.next_id());
        store
            .execute("UPDATE meta SET value = 'other' WHERE key = 'app_id'")
            .await
            .unwrap();
        assert_incompatible(&store, &world.snapshot()).await;
    })
    .await;
}

#[tokio::test]
async fn only_a_fresh_store_can_acquire_app_metadata() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let mut world = World::new();
        let empty = world.snapshot();
        for marker in [
            "INSERT INTO meta VALUES ('next_id', '1')",
            "INSERT INTO meta VALUES ('schema_version', '1')",
            "INSERT INTO meta VALUES ('other', 'value')",
        ] {
            store.execute(marker).await.unwrap();
            assert_incompatible(&store, &empty).await;
            store.execute("DELETE FROM meta").await.unwrap();
        }

        for populated in [false, true] {
            if populated {
                world.spawn(EntityBuilder::new()).unwrap();
            }
            let delta = world.snapshot();
            store.save(&delta).await.unwrap();
            store
                .execute("DELETE FROM meta WHERE key IN ('app_id', 'app_version')")
                .await
                .unwrap();
            assert_incompatible(&store, &delta).await;
            store.execute("DELETE FROM meta").await.unwrap();
        }
        assert_incompatible(&store, &world.snapshot()).await;
    })
    .await;
}

#[tokio::test]
async fn malformed_or_partial_app_markers_block_all_world_access() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let empty = World::new().snapshot();
        for markers in [
            "INSERT INTO meta VALUES ('app_id', 'coins')",
            "INSERT INTO meta VALUES ('app_version', '1')",
            "INSERT INTO meta VALUES ('app_id', ''), ('app_version', '1')",
            "INSERT INTO meta VALUES ('app_id', 'coins'), ('app_version', '0')",
            "INSERT INTO meta VALUES ('app_id', 'coins'), ('app_version', 'bad')",
            "INSERT INTO meta VALUES ('app_id', 'coins'), ('app_version', '4294967296')",
        ] {
            store.execute(markers).await.unwrap();
            assert!(
                matches!(store.load().await, Err(Error::MalformedMetadata { .. })),
                "{markers}"
            );
            assert!(
                matches!(
                    store.save(&empty).await,
                    Err(Error::MalformedMetadata { .. })
                ),
                "{markers}"
            );
            store.execute("DELETE FROM meta").await.unwrap();
        }
    })
    .await;
}

#[tokio::test]
async fn empty_delta_rechecks_app_version_after_load() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let empty = World::new().snapshot();
        store.save(&empty).await.unwrap();
        store.load().await.unwrap();
        store
            .execute("UPDATE meta SET value = '3' WHERE key = 'app_version'")
            .await
            .unwrap();
        assert_incompatible(&store, &empty).await;
    })
    .await;
}

#[tokio::test]
async fn failed_app_marker_insert_rolls_back_the_first_save() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let (reject, restore) = match &store {
            WorldStore::Sqlite(_) => (
                "CREATE TRIGGER reject_version BEFORE INSERT ON meta
                WHEN NEW.key = 'app_version' BEGIN SELECT RAISE(ABORT, 'reject_version'); END",
                "DROP TRIGGER reject_version",
            ),
            WorldStore::Postgres(_) => (
                "ALTER TABLE meta ADD CONSTRAINT reject_version CHECK (key <> 'app_version')",
                "ALTER TABLE meta DROP CONSTRAINT reject_version",
            ),
        };
        store.execute(reject).await.unwrap();
        let mut world = World::new();
        let id = world.spawn(EntityBuilder::new()).unwrap();
        let delta = world.snapshot();
        let error = store.save(&delta).await.unwrap_err();
        assert!(error.to_string().contains("reject_version"), "{error}");
        let fresh = store.load().await.unwrap();
        assert!(fresh.entities.is_empty());
        assert_eq!(fresh.next_id, 1);

        store.execute(restore).await.unwrap();
        store.save(&delta).await.unwrap();
        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.entities[0].id, id);
        assert_eq!(loaded.next_id, delta.next_id);
    })
    .await;
}

#[tokio::test]
async fn raw_snapshot_must_remain_readable() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let mut world = World::new();
        world.spawn(EntityBuilder::new()).unwrap();
        let mut delta = world.snapshot();
        let nested = (0..127).fold(Json::Null, |value, _| Json::Array(vec![value]));
        delta.entities[0].data["custom"] = nested.clone();
        store.save(&delta).await.unwrap();

        delta.entities[0].data["custom"] = Json::Array(vec![nested.clone()]);
        delta.next_id += 1;
        assert!(matches!(store.save(&delta).await, Err(Error::Json(_))));
        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.entities[0].data["custom"], nested);
        assert_eq!(loaded.next_id, world.next_id());
        assert_eq!(loaded.schema_version, SCHEMA_VERSION);
    })
    .await;
}

#[tokio::test]
async fn counter_must_clear_live_and_deleted_ids_even_without_a_marker() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let mut world = World::new();
        let id = world.spawn(EntityBuilder::new()).unwrap();
        let mut delta = world.snapshot();
        delta.next_id = id.0;
        assert!(matches!(
            store.save(&delta).await,
            Err(Error::InvalidSnapshot(_))
        ));
        assert!(store.load().await.unwrap().entities.is_empty());
        delta.next_id = world.next_id();
        store.save(&delta).await.unwrap();

        store
            .execute("DELETE FROM meta WHERE key = 'next_id'")
            .await
            .unwrap();
        world.despawn(id);
        let mut deletion = world.snapshot();
        deletion.next_id = id.0;
        assert!(matches!(
            store.save(&deletion).await,
            Err(Error::InvalidSnapshot(_))
        ));
        assert_eq!(store.load().await.unwrap().entities[0].id, id);
    })
    .await;
}

#[tokio::test]
async fn stale_empty_delta_cannot_reissue_a_deleted_id() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let mut world = World::new();
        world.spawn(EntityBuilder::new()).unwrap();
        store.save(&world.snapshot()).await.unwrap();
        let stale = world.snapshot();
        let id = world.spawn(EntityBuilder::new()).unwrap();
        store.save(&world.snapshot()).await.unwrap();
        world.despawn(id);
        store.save(&world.snapshot()).await.unwrap();
        assert!(matches!(
            store.save(&stale).await,
            Err(Error::InvalidSnapshot(_))
        ));
        let loaded = store.load().await.unwrap();
        let mut restored = World::new();
        restored.load(&loaded.entities, loaded.next_id).unwrap();
        assert_eq!(
            restored.spawn(EntityBuilder::new()).unwrap(),
            EntityId(world.next_id())
        );

        let mut exhausted = world.snapshot();
        exhausted.next_id = u64::MAX;
        store.save(&exhausted).await.unwrap();
        store.save(&exhausted).await.unwrap();
        assert!(matches!(
            store.save(&stale).await,
            Err(Error::InvalidSnapshot(_))
        ));
        assert_eq!(store.load().await.unwrap().next_id, u64::MAX);
    })
    .await;
}

#[tokio::test]
async fn delta_cannot_overwrite_unknown_or_missing_world_metadata() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let mut world = World::new();
        let id = world.spawn(EntityBuilder::new()).unwrap();
        store.save(&world.snapshot()).await.unwrap();
        let delta = world.snapshot();
        store
            .execute("UPDATE meta SET value = 'bad' WHERE key = 'next_id'")
            .await
            .unwrap();
        assert!(matches!(
            store.save(&delta).await,
            Err(Error::MalformedMetadata { .. })
        ));
        assert!(matches!(
            store.load().await,
            Err(Error::MalformedMetadata { .. })
        ));
        store
            .execute("DELETE FROM meta WHERE key = 'next_id'")
            .await
            .unwrap();

        store
            .execute("UPDATE meta SET value = '2' WHERE key = 'schema_version'")
            .await
            .unwrap();
        assert!(matches!(
            store.save(&delta).await,
            Err(Error::InvalidSnapshot(_))
        ));
        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.schema_version, 2);
        assert_eq!(loaded.entities[0].id, id);

        store
            .execute("UPDATE meta SET value = 'bad' WHERE key = 'schema_version'")
            .await
            .unwrap();
        assert!(matches!(
            store.save(&delta).await,
            Err(Error::MalformedMetadata { .. })
        ));
        assert!(matches!(
            store.load().await,
            Err(Error::MalformedMetadata { .. })
        ));
        store
            .execute("DELETE FROM meta WHERE key = 'schema_version'")
            .await
            .unwrap();
        assert!(matches!(
            store.save(&delta).await,
            Err(Error::MissingSchemaVersion)
        ));
        assert!(matches!(
            store.load().await,
            Err(Error::MissingSchemaVersion)
        ));
    })
    .await;
}

#[test]
fn malformed_json_identifies_the_entity_and_component() {
    let id = u64::MAX - 1;
    let error = assemble(
        vec![(id as i64, None)],
        vec![(id as i64, "payload".into(), "private text".into())],
        None,
        Some(SCHEMA_VERSION),
    )
    .unwrap_err();
    let message = error.to_string();
    assert!(message.contains(&id.to_string()));
    assert!(message.contains("payload"));
    assert!(!message.contains("private text"));
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .is::<serde_json::Error>()
    );
}
