use super::*;
use musce_core::{EntityBuilder, World};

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
