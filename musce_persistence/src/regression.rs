use super::*;
use musce_core::{Description, EntityBuilder, World};
use std::{future::Future, task::Poll};

fn seed(world: &mut World) -> EntityId {
    let mut builder = EntityBuilder::new();
    builder.add(Description("original".into()));
    world.spawn(builder).unwrap()
}

#[tokio::test]
async fn invalid_snapshot_preserves_saved_state() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let mut world = World::new();
        let id = seed(&mut world);
        store.save(&world.snapshot()).await.unwrap();
        let valid = serde_json::json!({"id": id.0, "description": "replacement"});
        let invalid_values = [
            Json::Null,
            serde_json::json!({}),
            serde_json::json!({"id": "wrong"}),
            serde_json::json!({"id": id.0 + 1}),
        ];
        for data in invalid_values {
            let snapshot = Snapshot {
                entities: vec![EntityBlob {
                    id,
                    zone: None,
                    data,
                }],
                deletes: vec![],
                next_id: world.next_id(),
            };
            assert!(store.save(&snapshot).await.is_err());
        }
        let blob = EntityBlob {
            id,
            zone: None,
            data: valid,
        };
        for snapshot in [
            Snapshot {
                entities: vec![blob.clone(), blob.clone()],
                deletes: vec![],
                next_id: world.next_id(),
            },
            Snapshot {
                entities: vec![blob],
                deletes: vec![id],
                next_id: world.next_id(),
            },
        ] {
            assert!(store.save(&snapshot).await.is_err());
        }
        let loaded = store.load().await.unwrap();
        let mut restored = World::new();
        restored.load(&loaded.entities, loaded.next_id).unwrap();
        assert_eq!(restored.get::<Description>(id).unwrap().0, "original");
    })
    .await;
}

#[tokio::test]
async fn load_and_save_share_a_consistent_transaction_boundary() {
    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.init().await.unwrap();
    let mut world = World::new();
    let old = seed(&mut world);
    store.save(&world.snapshot()).await.unwrap();
    world.despawn(old);
    let new = seed(&mut world);
    let snapshot = world.snapshot();
    let connection = store.pool.acquire().await.unwrap();
    let mut load = std::pin::pin!(store.load());
    std::future::poll_fn(|cx| {
        assert!(load.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    let mut save = std::pin::pin!(store.save(&snapshot));
    std::future::poll_fn(|cx| {
        assert!(save.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(connection);
    let (loaded, saved) = tokio::join!(load, save);
    saved.unwrap();
    let loaded = loaded.unwrap();
    assert_eq!(loaded.entities.len(), 1);
    assert_eq!(loaded.entities[0].id, old);
    assert_eq!(store.load().await.unwrap().entities[0].id, new);
}

#[tokio::test]
async fn unsigned_ids_and_exhausted_marker_roundtrip() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let ids = [1, i64::MAX as u64 + 1, u64::MAX - 1];
        let snapshot = Snapshot {
            entities: ids
                .into_iter()
                .map(|id| EntityBlob {
                    id: EntityId(id),
                    zone: Some(EntityId(i64::MAX as u64 + 1)),
                    data: serde_json::json!({"id": id}),
                })
                .collect(),
            deletes: vec![],
            next_id: u64::MAX,
        };
        store.save(&snapshot).await.unwrap();
        store
            .execute("DELETE FROM meta WHERE key = 'next_id'")
            .await
            .unwrap();
        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.next_id, u64::MAX);
        let mut world = World::new();
        world.load(&loaded.entities, loaded.next_id).unwrap();
        assert!(matches!(
            world.spawn(EntityBuilder::new()),
            Err(musce_core::MutateError::IdSpaceExhausted)
        ));
        assert!(
            loaded
                .entities
                .iter()
                .all(|blob| blob.zone == Some(EntityId(i64::MAX as u64 + 1)))
        );
        store
            .save(&Snapshot {
                entities: vec![],
                deletes: vec![EntityId(i64::MAX as u64 + 1)],
                next_id: u64::MAX,
            })
            .await
            .unwrap();
        assert_eq!(store.load().await.unwrap().entities.len(), 2);
        let invalid = Snapshot {
            entities: vec![EntityBlob {
                id: EntityId(u64::MAX),
                zone: None,
                data: serde_json::json!({"id": u64::MAX}),
            }],
            deletes: vec![],
            next_id: u64::MAX,
        };
        assert!(matches!(
            store.save(&invalid).await,
            Err(Error::IdSpaceExhausted)
        ));
        assert!(matches!(
            assemble(
                vec![(-1, None)],
                vec![(-1, "id".into(), u64::MAX.to_string())],
                None,
                Some(1)
            ),
            Err(Error::IdSpaceExhausted)
        ));
    })
    .await;
}

#[tokio::test]
async fn present_malformed_metadata_is_not_missing() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        for (key, value) in [
            (NEXT_ID_KEY, "broken"),
            (NEXT_ID_KEY, "18446744073709551616"),
            (SCHEMA_VERSION_KEY, "broken"),
            (SCHEMA_VERSION_KEY, "4294967296"),
        ] {
            store.save(&World::new().snapshot()).await.unwrap();
            match &store {
                WorldStore::Sqlite(s) => {
                    sqlx::query("UPDATE meta SET value = ?2 WHERE key = ?1")
                        .bind(key)
                        .bind(value)
                        .execute(&s.pool)
                        .await
                        .unwrap();
                }
                WorldStore::Postgres(s) => {
                    sqlx::query("UPDATE meta SET value = $2 WHERE key = $1")
                        .bind(key)
                        .bind(value)
                        .execute(&s.pool)
                        .await
                        .unwrap();
                }
            }
            assert!(
                matches!(store.load().await, Err(Error::MalformedMetadata { key: bad, .. }) if bad == key)
            );
            store.execute("DELETE FROM meta").await.unwrap();
            assert!(store.load().await.is_ok());
        }
    }).await;
}

#[tokio::test]
async fn sqlite_rejects_malformed_authority_even_with_an_operator() {
    use sqlx::Row;
    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.accounts_init().await.unwrap();
    let mut op = Account::new("operator".parse().unwrap());
    op.su = true;
    store.account_upsert(&op).await.unwrap();
    let bad = Account::new("bad".parse().unwrap());
    store.account_upsert(&bad).await.unwrap();
    for (value, kind) in [
        ("2", "integer"),
        ("-1", "integer"),
        ("0.5", "real"),
        ("'wrong'", "text"),
        ("X'01'", "blob"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE accounts SET su = {value} WHERE username = 'bad'"
        )))
        .execute(&store.pool)
        .await
        .unwrap();
        let row = sqlx::query("SELECT typeof(su) AS kind FROM accounts WHERE username = 'bad'")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        assert_eq!(row.try_get::<String, _>("kind").unwrap(), kind);
        assert!(
            store
                .account_by_username(&"bad".parse().unwrap())
                .await
                .is_err()
        );
        assert!(store.account_by_id(&bad.id).await.is_err());
        assert!(store.any_superuser().await.is_err());
    }
    store.account_upsert(&bad).await.unwrap();
    assert!(!store.account_by_id(&bad.id).await.unwrap().unwrap().su);
    assert!(store.any_superuser().await.unwrap());
}

#[tokio::test]
async fn sqlite_decode_errors_leave_the_store_usable() {
    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.init().await.unwrap();
    store.accounts_init().await.unwrap();
    store.kv_init().await.unwrap();
    store
        .account_upsert(&Account::new("bad".parse().unwrap()))
        .await
        .unwrap();
    sqlx::query("UPDATE accounts SET caps = X'01'")
        .execute(&store.pool)
        .await
        .unwrap();
    assert!(matches!(
        store.account_by_username(&"bad".parse().unwrap()).await,
        Err(Error::Sqlx(_))
    ));
    store
        .account_upsert(&Account::new("good".parse().unwrap()))
        .await
        .unwrap();
    assert!(
        store
            .account_by_username(&"good".parse().unwrap())
            .await
            .unwrap()
            .is_some()
    );
    sqlx::query("INSERT INTO kv (key, value) VALUES ('bad', 17)")
        .execute(&store.pool)
        .await
        .unwrap();
    assert!(matches!(store.kv_get("bad").await, Err(Error::Sqlx(_))));
    store.kv_put("good", b"bytes").await.unwrap();
    assert_eq!(store.kv_get("good").await.unwrap().unwrap(), b"bytes");
    sqlx::query("INSERT INTO meta (key, value) VALUES ('next_id', X'01')")
        .execute(&store.pool)
        .await
        .unwrap();
    assert!(matches!(store.load().await, Err(Error::Sqlx(_))));
    sqlx::query("DELETE FROM meta")
        .execute(&store.pool)
        .await
        .unwrap();
    let mut world = World::new();
    let id = seed(&mut world);
    store.save(&world.snapshot()).await.unwrap();
    sqlx::query("UPDATE entities SET zone = X'01'")
        .execute(&store.pool)
        .await
        .unwrap();
    assert!(matches!(store.load().await, Err(Error::Sqlx(_))));
    sqlx::query("UPDATE entities SET zone = NULL")
        .execute(&store.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE components SET data = X'01'")
        .execute(&store.pool)
        .await
        .unwrap();
    assert!(matches!(store.load().await, Err(Error::Sqlx(_))));
    world.remark_dirty(&[id]);
    store.save(&world.snapshot()).await.unwrap();
    assert!(store.load().await.is_ok());
}

#[tokio::test]
async fn sql_failure_rolls_back_roster_components_and_metadata() {
    tests::with_store(async |store| {
        store.init().await.unwrap();
        let mut world = World::new();
        let old = seed(&mut world);
        store.save(&world.snapshot()).await.unwrap();
        let previous_next = world.next_id();
        world.despawn(old);
        seed(&mut world);

        // Fail the last write after the roster, components and counter change.
        let reject_marker = match &store {
            WorldStore::Sqlite(_) => {
                "CREATE TRIGGER reject_marker BEFORE UPDATE ON meta
                WHEN NEW.key = 'schema_version' BEGIN SELECT RAISE(ABORT, 'reject_marker'); END"
            }
            WorldStore::Postgres(_) => {
                "ALTER TABLE meta ADD CONSTRAINT reject_marker
                CHECK (key <> 'schema_version') NOT VALID"
            }
        };
        store.execute(reject_marker).await.unwrap();
        let error = store.save(&world.snapshot()).await.unwrap_err();
        assert!(error.to_string().contains("reject_marker"), "{error}");
        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.next_id, previous_next);
        assert_eq!(loaded.schema_version, SCHEMA_VERSION);
        assert_eq!(loaded.entities.len(), 1);
        let mut restored = World::new();
        restored.load(&loaded.entities, loaded.next_id).unwrap();
        assert_eq!(restored.get::<Description>(old).unwrap().0, "original");
    })
    .await;
}

#[tokio::test]
async fn postgres_load_keeps_its_snapshot_across_an_external_commit() {
    tests::with_store(async |store| {
        let WorldStore::Postgres(store) = store else {
            return;
        };
        store.init().await.unwrap();
        let mut world = World::new();
        let old = seed(&mut world);
        store.save(&world.snapshot()).await.unwrap();
        let old_next = world.next_id();
        let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        let schema: String = sqlx::query_scalar("SELECT current_schema()")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        let external = PostgresStore::connect(&std::env::var("MUSCE_TEST_DB").unwrap(), "test", 2)
            .await
            .unwrap();
        let mut tx = external.pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SET LOCAL search_path TO {schema}"
        )))
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query("LOCK TABLE components IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *tx)
            .await
            .unwrap();
        let reader = store.clone();
        let load = tokio::spawn(async move { reader.load().await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let blocked: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM pg_locks WHERE pid = $1 AND NOT granted)",
                )
                .bind(pid)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
                if blocked {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("load must wait on the locked components table");
        sqlx::query("DELETE FROM components")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("DELETE FROM entities")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE meta SET value = '99' WHERE key = 'next_id'")
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let loaded = load.await.unwrap().unwrap();
        assert_eq!(loaded.next_id, old_next);
        assert_eq!(loaded.entities.len(), 1);
        let mut restored = World::new();
        restored.load(&loaded.entities, loaded.next_id).unwrap();
        assert!(restored.contains(old));
        let after = store.load().await.unwrap();
        assert!(after.entities.is_empty());
        assert_eq!(after.next_id, 99);
    })
    .await;
}
