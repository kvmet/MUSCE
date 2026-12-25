use super::*;
use musce_core::EntityBuilder;
use musce_core::{Description, Locus, Name, World};

impl WorldStore {
    pub(super) async fn execute(&self, statement: &'static str) -> sqlx::Result<()> {
        match self {
            Self::Sqlite(store) => {
                sqlx::query(statement).execute(&store.pool).await?;
            }
            Self::Postgres(store) => {
                sqlx::query(statement).execute(&store.pool).await?;
            }
        }
        Ok(())
    }
}

pub(super) async fn with_store<F>(test: impl FnOnce(WorldStore) -> F)
where
    F: Future<Output = ()> + Send + 'static,
{
    let Some(base) = std::env::var_os("MUSCE_TEST_DB") else {
        test(
            WorldStore::connect("sqlite::memory:", "test", 2)
                .await
                .unwrap(),
        )
        .await;
        return;
    };
    let base = base.into_string().expect("MUSCE_TEST_DB must be UTF-8");
    let admin = PostgresStore::connect(&base, "test", 2).await.unwrap();
    let schema: String =
        sqlx::query_scalar("SELECT 'musce_test_' || replace(gen_random_uuid()::text, '-', '')")
            .fetch_one(&admin.pool)
            .await
            .unwrap();
    let sep = if base.contains('?') { '&' } else { '?' };
    let url = format!("{base}{sep}options=-c%20search_path%3D{schema}");
    let store = PostgresStore::connect(&url, "test", 2).await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin.pool)
        .await
        .unwrap();

    // Joining the test lets teardown run even when an assertion panics.
    let result = tokio::spawn(test(WorldStore::Postgres(store))).await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&admin.pool)
        .await
        .unwrap();
    result.unwrap();
}

/// A component row carrying the mandatory `Id` tag, the minimum that lets a
/// roster entity pass `assemble`'s Id-less check.
fn id_row(id: i64) -> (i64, String, String) {
    (id, Id::TAG.to_string(), id.to_string())
}

fn name(text: &str) -> Username {
    text.parse().unwrap()
}

#[tokio::test]
async fn preferences_are_independent_of_other_keys_and_account_writes() {
    with_store(async |store| {
        store.accounts_init().await.unwrap();
        let mut alice = Account::new(name("alice"));
        let bob = Account::new(name("bob"));
        for account in [&alice, &bob] {
            store.account_upsert(account).await.unwrap();
        }
        store.accounts_init().await.unwrap();
        assert!(store.preferences(&alice.id).await.unwrap().is_empty());
        store
            .set_preference(&alice.id, "layout", Some("short"))
            .await
            .unwrap();
        store
            .set_preference(&alice.id, "unused", Some("old"))
            .await
            .unwrap();
        store
            .set_preference(&alice.id, "layout", Some("long"))
            .await
            .unwrap();
        store
            .set_preference(&bob.id, "layout", Some("short"))
            .await
            .unwrap();
        alice.su = true;
        store.account_upsert(&alice).await.unwrap();
        assert_eq!(
            store.preferences(&alice.id).await.unwrap(),
            [
                ("layout".into(), "long".into()),
                ("unused".into(), "old".into())
            ]
        );
        store
            .set_preference(&alice.id, "layout", None)
            .await
            .unwrap();
        assert_eq!(
            store.preferences(&alice.id).await.unwrap(),
            [("unused".into(), "old".into())]
        );
        assert_eq!(
            store.preferences(&bob.id).await.unwrap(),
            [("layout".into(), "short".into())]
        );
        assert!(store.account_by_id(&alice.id).await.unwrap().unwrap().su);
    })
    .await;
}

#[tokio::test]
async fn account_upsert_then_by_username_roundtrips_every_column() {
    with_store(async |store| {
        store.accounts_init().await.unwrap();

        let mut acc = Account::new(name("alice"));
        acc.credential = Some(Credential::hash("password").unwrap());
        acc.caps.insert("teleport".into());
        acc.caps.insert("build".into());
        acc.su = true;
        acc.status = AccountStatus::Disabled;
        acc.app_data = serde_json::json!({ "tier": "founder" });
        store.account_upsert(&acc).await.unwrap();

        let back = store
            .account_by_username(&name("alice"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(back, acc, "every column round-trips through the store");
    })
    .await;
}

#[tokio::test]
async fn account_by_username_unknown_is_none() {
    with_store(async |store| {
        store.accounts_init().await.unwrap();
        assert!(
            store
                .account_by_username(&name("nobody"))
                .await
                .unwrap()
                .is_none()
        );
    })
    .await;
}

#[tokio::test]
async fn account_by_id_fetches_the_same_row_as_by_username() {
    with_store(async |store| {
        store.accounts_init().await.unwrap();

        let acc = Account::new(name("dave"));
        store.account_upsert(&acc).await.unwrap();

        let back = store.account_by_id(&acc.id).await.unwrap().unwrap();
        assert_eq!(back, acc, "by-id returns the full record");
        assert!(
            store
                .account_by_id(&AccountId::generate())
                .await
                .unwrap()
                .is_none(),
            "an unknown id is None"
        );
    })
    .await;
}

#[tokio::test]
async fn account_upsert_replaces_the_row_with_the_same_id() {
    with_store(async |store| {
        store.accounts_init().await.unwrap();

        let mut acc = Account::new(name("bob"));
        store.account_upsert(&acc).await.unwrap();
        // Same id, mutated: the row updates in place rather than duplicating.
        acc.caps.insert("build".into());
        acc.status = AccountStatus::Disabled;
        store.account_upsert(&acc).await.unwrap();

        let back = store
            .account_by_username(&name("bob"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(back, acc);
    })
    .await;
}

#[tokio::test]
async fn any_superuser_tracks_su_accounts() {
    with_store(async |store| {
        store.accounts_init().await.unwrap();
        assert!(
            !store.any_superuser().await.unwrap(),
            "an empty store has no superuser"
        );

        store
            .account_upsert(&Account::new(name("plain")))
            .await
            .unwrap();
        assert!(
            !store.any_superuser().await.unwrap(),
            "a non-su account does not flip it"
        );

        let mut op = Account::new(name("operator"));
        op.su = true;
        store.account_upsert(&op).await.unwrap();
        assert!(
            store.any_superuser().await.unwrap(),
            "an su account flips it"
        );
    })
    .await;
}

/// The stored columns of a valid passwordless account, for one field to be
/// corrupted at a time.
struct StoredAccount {
    id: String,
    username: String,
    credential: Option<String>,
    caps: String,
    status: String,
    app_data: String,
}

impl StoredAccount {
    fn valid() -> Self {
        StoredAccount {
            id: AccountId::generate().to_string(),
            username: "alice".into(),
            credential: None,
            caps: "[]".into(),
            status: "active".into(),
            app_data: "{}".into(),
        }
    }

    fn assemble(self) -> Result<Account> {
        assemble_account(
            self.id,
            self.username,
            self.credential,
            self.caps,
            false,
            self.status,
            self.app_data,
        )
    }

    /// The error text of a row that must not load, checked to name the account
    /// and the corrupt field.
    fn refusal(self, field: &str) -> String {
        let id = self.id.clone();
        let Err(Error::MalformedAccount(text)) = self.assemble() else {
            panic!("a corrupt {field} must be a MalformedAccount");
        };
        assert!(
            text.starts_with(&format!("account {id}: {field}: ")),
            "{text}"
        );
        text
    }
}

#[test]
fn stored_account_with_valid_columns_loads() {
    let credential = Credential::hash("password").unwrap();
    let account = StoredAccount {
        credential: Some(credential.expose().to_owned()),
        caps: r#"["teleport","build"]"#.into(),
        ..StoredAccount::valid()
    }
    .assemble()
    .unwrap();
    assert_eq!(account.username, name("alice"));
    assert_eq!(account.credential, Some(credential));
    assert_eq!(
        account.caps,
        BTreeSet::from(["build".to_string(), "teleport".to_string()]),
        "an unsorted stored array is valid"
    );
}

#[test]
fn stored_username_in_another_spelling_is_corrupt() {
    for stored in ["Operator", "two words", "", "caf\u{e9}"] {
        StoredAccount {
            username: stored.into(),
            ..StoredAccount::valid()
        }
        .refusal("username");
    }
}

#[test]
fn stored_duplicate_capability_is_corrupt() {
    StoredAccount {
        caps: r#"["build","read","build"]"#.into(),
        ..StoredAccount::valid()
    }
    .refusal("caps");
    StoredAccount {
        caps: "not json".into(),
        ..StoredAccount::valid()
    }
    .refusal("caps");
}

#[test]
fn stored_credential_that_cannot_verify_is_corrupt_and_stays_secret() {
    for stored in [
        "hunter2",
        "$argon2id",
        "$argon2i$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$AAAA",
    ] {
        let text = StoredAccount {
            credential: Some(stored.into()),
            ..StoredAccount::valid()
        }
        .refusal("credential");
        assert!(!text.contains(stored), "{text}");
    }
}

#[test]
fn stored_id_status_and_app_data_are_checked() {
    let Err(Error::MalformedAccount(text)) = (StoredAccount {
        id: "not-a-uuid".into(),
        ..StoredAccount::valid()
    })
    .assemble() else {
        panic!("a corrupt id must be a MalformedAccount");
    };
    assert!(text.starts_with("account not-a-uuid: id: "), "{text}");
    StoredAccount {
        status: "banned".into(),
        ..StoredAccount::valid()
    }
    .refusal("status");
    StoredAccount {
        app_data: "{".into(),
        ..StoredAccount::valid()
    }
    .refusal("app_data");
}

// `assemble` is the backend-free heart of every `load`: both stores hand it
// the same primitives, so testing it here covers the risky invariants (Id-less
// rejection, orphan detection, the next_id floor) for SQLite and Postgres at
// once, with no database.

#[test]
fn assemble_reassembles_entities_with_zone() {
    let loaded = assemble(vec![(1, Some(2))], vec![id_row(1)], Some(2), Some(1)).unwrap();
    assert_eq!(loaded.entities.len(), 1);
    assert_eq!(loaded.entities[0].id, EntityId(1));
    assert_eq!(loaded.entities[0].zone, Some(EntityId(2)));
}

#[test]
fn assemble_rejects_an_idless_entity() {
    // A roster row whose component rows are missing reassembles Id-less.
    let err = assemble(vec![(1, None)], vec![], Some(1), Some(1)).unwrap_err();
    assert!(matches!(err, Error::IdlessEntity(EntityId(1))));
}

#[test]
fn assemble_rejects_orphan_components() {
    // A component row whose entity has no roster row is an orphan.
    let err = assemble(vec![], vec![id_row(99)], Some(1), Some(1)).unwrap_err();
    assert!(matches!(err, Error::OrphanComponents(ids) if ids == vec![EntityId(99)]));
}

#[test]
fn assemble_next_id_clears_the_live_max() {
    // A marker at or below the live max would reissue a stored id; the floor
    // (live_max + 1) wins.
    let loaded = assemble(vec![(5, None)], vec![id_row(5)], Some(3), Some(1)).unwrap();
    assert_eq!(loaded.next_id, 6);
}

#[test]
fn assemble_next_id_honors_a_marker_above_the_floor() {
    // A marker past the live max is authoritative: ids were minted for
    // entities since removed, and must not be reissued.
    let loaded = assemble(vec![(5, None)], vec![id_row(5)], Some(10), Some(1)).unwrap();
    assert_eq!(loaded.next_id, 10);
}

#[test]
fn assemble_missing_next_id_uses_the_live_floor() {
    let loaded = assemble(vec![(2, None)], vec![id_row(2)], None, Some(1)).unwrap();
    assert_eq!(loaded.next_id, 3);
}

#[test]
fn assemble_rejects_an_unversioned_nonempty_world() {
    let err = assemble(vec![(2, None)], vec![id_row(2)], None, None).unwrap_err();
    assert!(matches!(err, Error::MissingSchemaVersion));
}

#[test]
fn assemble_allows_an_unversioned_empty_database() {
    let loaded = assemble(vec![], vec![], None, None).unwrap();
    assert_eq!(loaded.schema_version, SCHEMA_VERSION);
}

#[tokio::test]
async fn save_load_roundtrip() {
    with_store(async |store| {
        // Build a world: hall contains bag contains coin.
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Locus);
        b.add(Description("hall".into()));
        let hall = w.spawn(b).unwrap();

        // bag/coin are just described entities: container/item are app kinds and
        // this test exercises the kind-agnostic DB round-trip.
        let mut b = EntityBuilder::new();
        b.add(Description("bag".into()));
        let bag = w.spawn(b).unwrap();

        let mut b = EntityBuilder::new();
        b.add(Description("coin".into()));
        let coin = w.spawn(b).unwrap();

        w.move_entity(bag, hall).unwrap();
        w.move_entity(coin, bag).unwrap();

        let snap = w.snapshot();

        store.init().await.unwrap();
        store.save(&snap).await.unwrap();

        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.next_id, snap.next_id);

        let mut w2 = World::new();
        w2.load(&loaded.entities, loaded.next_id).unwrap();

        // Structure and reverse lists survive the DB round-trip.
        assert_eq!(w2.container_of(coin), Some(bag));
        assert_eq!(w2.container_of(bag), Some(hall));
        assert_eq!(w2.enclosing_locus(coin), Some(hall));
        assert_eq!(w2.contents(bag), &[coin]);
        assert!(w2.has::<Locus>(hall));
        assert_eq!(w2.get::<Description>(bag).unwrap().0, "bag");
        assert_eq!(w2.get::<Description>(coin).unwrap().0, "coin");
    })
    .await;
}

#[tokio::test]
async fn removed_component_does_not_survive_reload() {
    with_store(async |store| {
        // A component dropped between two saves must not resurrect on reload: the
        // save rewrites the whole component set, so the stale row is gone.
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a sign".into()));
        b.add(Name("north".into()));
        let sign = w.spawn(b).unwrap();

        store.init().await.unwrap();
        store.save(&w.snapshot()).await.unwrap();

        // Drop the Name component and save again.
        w.remove::<Name>(sign).unwrap();
        store.save(&w.snapshot()).await.unwrap();

        let loaded = store.load().await.unwrap();
        let mut w2 = World::new();
        w2.load(&loaded.entities, loaded.next_id).unwrap();

        assert!(
            !w2.has::<Name>(sign),
            "the removed Name should not survive the reload"
        );
        assert_eq!(w2.get::<Description>(sign).unwrap().0, "a sign");
    })
    .await;
}

#[tokio::test]
async fn save_stamps_the_schema_version() {
    with_store(async |store| {
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a thing".into()));
        w.spawn(b).unwrap();

        store.init().await.unwrap();
        store.save(&w.snapshot()).await.unwrap();

        assert_eq!(store.load().await.unwrap().schema_version, SCHEMA_VERSION);
    })
    .await;
}

#[tokio::test]
async fn unversioned_nonempty_world_is_rejected() {
    let mut w = World::new();
    let mut b = EntityBuilder::new();
    b.add(Description("a thing".into()));
    w.spawn(b).unwrap();

    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.init().await.unwrap();
    store.save(&w.snapshot()).await.unwrap();
    // Simulate the pre-versioning world: drop the marker.
    sqlx::query("DELETE FROM meta WHERE key = ?")
        .bind(SCHEMA_VERSION_KEY)
        .execute(&store.pool)
        .await
        .unwrap();

    assert!(matches!(
        store.load().await.unwrap_err(),
        Error::MissingSchemaVersion
    ));
}

#[tokio::test]
async fn next_id_never_reissues_a_live_id() {
    // Entities present but the counter missing:
    // next_id must land above the live max, never reset to 1 and reissue.
    let mut w = World::new();
    for _ in 0..3 {
        let mut b = EntityBuilder::new();
        b.add(Description("x".into()));
        w.spawn(b).unwrap();
    }

    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.init().await.unwrap();
    let snap = w.snapshot();
    let expected = snap.next_id;
    store.save(&snap).await.unwrap();

    // Drop the marker to simulate a partial restore.
    sqlx::query("DELETE FROM meta WHERE key = ?")
        .bind(NEXT_ID_KEY)
        .execute(&store.pool)
        .await
        .unwrap();

    let next_id = store.load().await.unwrap().next_id;
    assert_eq!(
        next_id, expected,
        "recovered next_id must clear the live max"
    );
    assert!(next_id > 1, "a missing marker must not reset to 1");
}

#[tokio::test]
async fn idless_entity_is_rejected() {
    // A roster row with no component rows reassembles to an Id-less entity.
    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.init().await.unwrap();
    store.save(&World::new().snapshot()).await.unwrap();
    sqlx::query("INSERT INTO entities (entity_id, zone) VALUES (1, NULL)")
        .execute(&store.pool)
        .await
        .unwrap();

    assert!(matches!(store.load().await, Err(Error::IdlessEntity(_))));
}

#[tokio::test]
async fn orphan_component_rows_are_rejected() {
    // A component row whose entity has no roster row. The FK would reject this
    // insert, so disable it for this connection to seed the corrupt state a
    // pragma-off writer could leave; load must surface it, not drop it.
    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.init().await.unwrap();
    store.save(&World::new().snapshot()).await.unwrap();
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&store.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO components (entity_id, tag, data) VALUES (99, 'id', '99')")
        .execute(&store.pool)
        .await
        .unwrap();

    assert!(matches!(
        store.load().await,
        Err(Error::OrphanComponents(_))
    ));
}

#[tokio::test]
async fn deletes_are_applied() {
    with_store(async |store| {
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a thing".into()));
        let thing = w.spawn(b).unwrap();

        store.init().await.unwrap();
        store.save(&w.snapshot()).await.unwrap();
        assert_eq!(store.load().await.unwrap().entities.len(), 1);

        w.despawn(thing);
        store.save(&w.snapshot()).await.unwrap();
        assert_eq!(store.load().await.unwrap().entities.len(), 0);
    })
    .await;
}

#[tokio::test]
async fn kv_put_get_roundtrip() {
    with_store(async |store| {
        store.kv_init().await.unwrap();

        assert_eq!(store.kv_get("book:abc").await.unwrap(), None);
        store.kv_put("book:abc", b"once upon a time").await.unwrap();
        assert_eq!(
            store.kv_get("book:abc").await.unwrap().as_deref(),
            Some(&b"once upon a time"[..])
        );
        // Overwrite in place.
        store.kv_put("book:abc", b"a new tale").await.unwrap();
        assert_eq!(
            store.kv_get("book:abc").await.unwrap().as_deref(),
            Some(&b"a new tale"[..])
        );
    })
    .await;
}

#[tokio::test]
async fn kv_shared_key_and_prefix_namespacing() {
    with_store(async |store| {
        store.kv_init().await.unwrap();

        // Many referents, one row: the shared-key (book-copy) case.
        store.kv_put("book:tome", b"shared text").await.unwrap();
        // Distinct prefixes are distinct keys: no collision across subsystems.
        store.kv_put("notes:1", b"private note").await.unwrap();

        assert_eq!(
            store.kv_get("book:tome").await.unwrap().as_deref(),
            Some(&b"shared text"[..])
        );
        assert_eq!(
            store.kv_get("notes:1").await.unwrap().as_deref(),
            Some(&b"private note"[..])
        );
    })
    .await;
}
