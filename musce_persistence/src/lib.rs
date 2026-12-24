//! Durable storage for the MUSCE world. The DB is save/load only: the in-memory
//! World is authoritative, this is its persisted form. An entity is stored shredded
//! into one row per component, so the same save/load-only data is also amenable to
//! out-of-band analytics (a component census, cross-entity aggregation) run off the
//! runtime tick path, which itself never queries the DB. Cold payloads that should
//! not stay resident live in a separate content store ([`KvStore`]). SQLite and
//! Postgres both back these, one schema behind the traits, picked by the
//! connection URL's scheme. See `docs/architecture/persistence.md`.

use std::collections::{BTreeSet, HashMap, HashSet};

use musce_auth::{Account, AccountId, AccountStatus, Credential, Username};
use musce_core::{EntityBlob, EntityId, Id, Json, Map, Snapshot};

mod postgres;
mod sqlite;

pub use postgres::PostgresStore;
pub use sqlite::SqliteStore;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid snapshot: {0}")]
    InvalidSnapshot(String),
    #[error("entity ID space has no successor")]
    IdSpaceExhausted,
    #[error("malformed metadata {key}: {cause}")]
    MalformedMetadata { key: String, cause: String },
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error("malformed component value: {0}")]
    Json(#[from] serde_json::Error),
    #[error("entity {0:?} blob is not a JSON object")]
    NotAnObject(EntityId),
    #[error("entity {0:?} has no Id component")]
    IdlessEntity(EntityId),
    #[error("component rows reference entities absent from the roster: {0:?}")]
    OrphanComponents(Vec<EntityId>),
    #[error("persisted world has entities but no schema_version marker")]
    MissingSchemaVersion,
    #[error("malformed account row: {0}")]
    MalformedAccount(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The schema version a freshly written world carries. Bump this whenever a
/// persisted component's tag or value shape changes in a way old rows cannot be
/// read as; the load path compares the stored version against this and runs the
/// migration seam to bring older data up to it. It versions the logical component
/// vocabulary, *not* the physical table layout: a storage-layout change (like the
/// shift to per-component rows) is not expressible through this marker and is
/// handled operationally, not through the seam. No migrations exist yet (the schema
/// has only ever been at version 1); this marker is what makes the first one
/// possible without retrofitting versioning onto already-written worlds. See
/// `docs/architecture/persistence.md`.
pub const SCHEMA_VERSION: u32 = 1;

/// What `load` returns: the persisted entities, the id high-water mark, and the
/// schema version the entities were written at (for the migration seam).
#[derive(Debug)]
pub struct Loaded {
    pub entities: Vec<EntityBlob>,
    pub next_id: u64,
    pub schema_version: u32,
}

/// Backend-agnostic save/load contract for the world. Implemented per database
/// engine. Cold content is a separate concern; see [`KvStore`].
pub trait Persistence {
    /// Create tables if absent.
    fn init(&self) -> impl std::future::Future<Output = Result<()>> + Send;
    /// Apply a snapshot: upsert live entities, delete despawned, record next_id.
    fn save(&self, snapshot: &Snapshot) -> impl std::future::Future<Output = Result<()>> + Send;
    /// Load the full world.
    fn load(&self) -> impl std::future::Future<Output = Result<Loaded>> + Send;
}

/// A content store for cold data: large, rarely-read payloads (a book's text, a
/// mail archive, PC notes) kept on disk instead of resident in the world. Separate
/// from [`Persistence`] (the whole-world save/load contract) because it is a
/// different concern with a different access pattern, so cold storage can be backed
/// differently (object storage) later without disturbing the world-save contract.
/// Keys are a flat, app-owned namespace, exactly like an object store: the app
/// namespaces by key prefix (`book:<hash>`, `notes:<id>`), and a shared key is how
/// many-to-one dedup falls out (every copy of a book points at one row). Values are
/// engine-opaque bytes the app encodes and decodes. See
/// `docs/architecture/persistence.md`.
pub trait KvStore {
    /// Create the content table if absent.
    fn kv_init(&self) -> impl std::future::Future<Output = Result<()>> + Send;
    /// Fetch a key's bytes, or `None` if the key is absent.
    fn kv_get(
        &self,
        key: &str,
    ) -> impl std::future::Future<Output = Result<Option<Vec<u8>>>> + Send;
    /// Store bytes under a key, overwriting any existing value.
    fn kv_put(
        &self,
        key: &str,
        value: &[u8],
    ) -> impl std::future::Future<Output = Result<()>> + Send;
}

/// Storage for accounts, a third concern beside [`Persistence`] and [`KvStore`] with
/// its own access pattern: point reads by username at login, per-row upserts on
/// mutation, and an existence check at bootstrap. The [`Account`] type lives in
/// `musce_auth`; this keeps it durable in the same store as the world, columnar (one
/// column per field), so the row stays legible and `username`/`su` are real indexed
/// columns rather than fields buried in a blob.
pub trait AccountStore {
    /// Create the account and preference tables if absent.
    fn accounts_init(&self) -> impl std::future::Future<Output = Result<()>> + Send;
    /// The account with this username, or `None` if there is none.
    fn account_by_username(
        &self,
        username: &Username,
    ) -> impl std::future::Future<Output = Result<Option<Account>>> + Send;
    /// The account with this id, or `None` if there is none. The by-id counterpart of
    /// [`account_by_username`](Self::account_by_username), for a caller that already
    /// holds an authenticated [`AccountId`] (self-service password change), where the
    /// stable id, not a typed username, identifies the account to touch.
    fn account_by_id(
        &self,
        id: &AccountId,
    ) -> impl std::future::Future<Output = Result<Option<Account>>> + Send;
    /// Insert the account, or replace the existing row with the same id.
    fn account_upsert(
        &self,
        account: &Account,
    ) -> impl std::future::Future<Output = Result<()>> + Send;
    fn preferences(
        &self,
        id: &AccountId,
    ) -> impl std::future::Future<Output = Result<Vec<(String, String)>>> + Send;
    /// A reset deletes just this override so future default changes apply.
    fn set_preference(
        &self,
        id: &AccountId,
        key: &str,
        value: Option<&str>,
    ) -> impl std::future::Future<Output = Result<()>> + Send;
    /// Whether any superuser account exists. The bootstrap gate: `false` means the
    /// runtime must seed an operator before it can be administered.
    fn any_superuser(&self) -> impl std::future::Future<Output = Result<bool>> + Send;
}

const NEXT_ID_KEY: &str = "next_id";
const SCHEMA_VERSION_KEY: &str = "schema_version";

/// The world's table definitions, written once so the two backends cannot drift
/// apart structurally. Only the dialect's type words vary: `int_ty` spells the
/// 64-bit id columns (`INTEGER` on SQLite, `BIGINT` on Postgres). The `data`
/// column is JSON text on both. Returns the entities/components/meta trio the
/// `Persistence::init` contract creates; the cold `kv` table is [`kv_table_ddl`].
fn world_tables_ddl(int_ty: &str) -> [String; 3] {
    [
        format!(
            "CREATE TABLE IF NOT EXISTS entities (
                entity_id {int_ty} PRIMARY KEY,
                zone      {int_ty}
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS components (
                entity_id {int_ty} NOT NULL REFERENCES entities(entity_id),
                tag       TEXT NOT NULL,
                data      TEXT NOT NULL,
                PRIMARY KEY (entity_id, tag)
            )"
        ),
        "CREATE TABLE IF NOT EXISTS meta (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            )"
        .to_string(),
    ]
}

/// The cold content table, kept parallel to [`world_tables_ddl`]. Only the byte
/// column's type word varies: `BLOB` on SQLite, `BYTEA` on Postgres.
fn kv_table_ddl(bytes_ty: &str) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS kv (
            key   TEXT PRIMARY KEY,
            value {bytes_ty} NOT NULL
        )"
    )
}

/// The accounts table, kept parallel to the world and kv DDL. Columnar: one column
/// per account field. `caps` and `app_data` are JSON text (the same choice as the
/// world's `data` column), `credential` is nullable (an account may have no
/// password), and `username` is `UNIQUE` (the store-level enforcement the record
/// cannot do on its own). Only the boolean type word varies: `INTEGER` on SQLite,
/// `BOOLEAN` on Postgres.
fn accounts_table_ddl(bool_ty: &str) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS accounts (
            id         TEXT PRIMARY KEY,
            username   TEXT NOT NULL UNIQUE,
            credential TEXT,
            caps       TEXT NOT NULL,
            su         {bool_ty} NOT NULL,
            status     TEXT NOT NULL,
            app_data   TEXT NOT NULL
        )"
    )
}

const PREFERENCES_DDL: &str = "CREATE TABLE IF NOT EXISTS account_preferences (
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (account_id, key)
)";
const READ_PREFERENCES: &str =
    "SELECT key, value FROM account_preferences WHERE account_id = $1 ORDER BY key";
const SAVE_PREFERENCE: &str = "INSERT INTO account_preferences (account_id, key, value)
    VALUES ($1, $2, $3) ON CONFLICT(account_id, key) DO UPDATE SET value = excluded.value";
const RESET_PREFERENCE: &str = "DELETE FROM account_preferences WHERE account_id = $1 AND key = $2";

/// Rebuild an [`Account`] from the primitives a backend read out of a row, enforcing
/// the parse invariants once for both stores. Corrupt data is an error naming the
/// account and the field, never a silently defaulted or repaired value.
fn assemble_account(
    id: String,
    username: String,
    credential: Option<String>,
    caps: String,
    su: bool,
    status: String,
    app_data: String,
) -> Result<Account> {
    let malformed = |field: &str, reason: &dyn std::fmt::Display| {
        Error::MalformedAccount(format!("account {id}: {field}: {reason}"))
    };
    let account_id = id.parse::<AccountId>().map_err(|e| malformed("id", &e))?;
    // A name that parses but is stored in another spelling (`Operator`) would be
    // unreachable by lookup, so only the exact stored form is accepted.
    let username = match username.parse::<Username>() {
        Ok(parsed) if parsed.as_str() == username => parsed,
        Ok(parsed) => {
            let reason = format!("{username:?} must be stored as {parsed}");
            return Err(malformed("username", &reason));
        }
        Err(e) => return Err(malformed("username", &e)),
    };
    let credential = credential
        .map(Credential::from_stored)
        .transpose()
        .map_err(|e| malformed("credential", &e))?;
    let listed: Vec<String> = serde_json::from_str(&caps).map_err(|e| malformed("caps", &e))?;
    let listed_len = listed.len();
    let caps: BTreeSet<String> = listed.into_iter().collect();
    if caps.len() != listed_len {
        return Err(malformed("caps", &"a capability is listed twice"));
    }
    let status = status
        .parse::<AccountStatus>()
        .map_err(|e| malformed("status", &e))?;
    let app_data: Json = serde_json::from_str(&app_data).map_err(|e| malformed("app_data", &e))?;
    Ok(Account {
        id: account_id,
        username,
        credential,
        caps,
        su,
        status,
        app_data,
    })
}

/// Reassemble the rows a backend read into the world's `Loaded` form, enforcing
/// the load invariants. Pure and backend-free: each store extracts primitives
/// from its own driver, then hands them here, so both inherit exactly the same
/// checks (every entity carries an `Id`, no orphan component rows, `next_id`
/// clears the live max). Unit-tested without a database.
///
/// `marker`/`schema_version` are the parsed `meta` values, `None` when the row is
/// missing.
fn assemble(
    roster: Vec<(i64, Option<i64>)>,
    comp_rows: Vec<(i64, String, String)>,
    marker: Option<u64>,
    schema_version: Option<u32>,
) -> Result<Loaded> {
    // Group every component row by entity, rebuilding each `{tag: value}` object.
    let mut groups: HashMap<i64, Map<String, Json>> = HashMap::new();
    for (id, tag, data) in comp_rows {
        groups
            .entry(id)
            .or_default()
            .insert(tag, serde_json::from_str(&data)?);
    }

    let mut entities = Vec::with_capacity(roster.len());
    for (id, zone) in &roster {
        let map = groups.remove(id).unwrap_or_default();
        // Every entity carries an Id; an Id-less reassembly means its component
        // rows are missing (corrupt or partial write). Surface it rather than
        // load an Id-less entity that only detonates at the next snapshot.
        if !map.contains_key(Id::TAG) {
            return Err(Error::IdlessEntity(EntityId(*id as u64)));
        }
        entities.push(EntityBlob {
            id: EntityId(*id as u64),
            zone: zone.map(|z| EntityId(z as u64)),
            data: Json::Object(map),
        });
    }

    // Component rows left ungrouped reference entities with no roster row:
    // orphans the roster-driven assembly would otherwise drop silently.
    if !groups.is_empty() {
        let mut orphans: Vec<EntityId> = groups.keys().map(|&i| EntityId(i as u64)).collect();
        orphans.sort();
        return Err(Error::OrphanComponents(orphans));
    }

    // next_id can never fall to or below a live id, or the next save would
    // reissue it over a stored entity. Enforce max(marker, live_max + 1); a
    // missing or stale-low marker (a restored dump without meta) is corrected
    // and warned, not silently trusted.
    let floor = roster
        .iter()
        .map(|(id, _)| *id as u64)
        .max()
        .map(|id| id.checked_add(1).ok_or(Error::IdSpaceExhausted))
        .transpose()?
        .unwrap_or(1);
    let marker = marker.unwrap_or(1);
    if marker < floor {
        tracing::warn!(
            marker,
            floor,
            "next_id marker below the live max; using the floor to avoid reissuing a live id"
        );
    }
    let next_id = marker.max(floor);

    // An empty database has no marker until its first snapshot and contains no
    // vocabulary to migrate. A nonempty unversioned world is ambiguous: assuming
    // it is current would let the next save stamp today's version over unknown
    // blobs, so refuse it rather than manufacture a version.
    let schema_version = match schema_version {
        Some(version) => version,
        None if entities.is_empty() => SCHEMA_VERSION,
        None => return Err(Error::MissingSchemaVersion),
    };

    Ok(Loaded {
        entities,
        next_id,
        schema_version,
    })
}

/// The world store as the runtime holds it: one of the concrete backends, chosen
/// at connect time by the URL scheme. Forwards the `Persistence`/`KvStore`
/// contract to the variant, so the runtime and an app program against the store
/// without naming a backend. Adding a backend is a variant here plus its impl;
/// no call site changes.
#[derive(Clone)]
pub enum WorldStore {
    Sqlite(SqliteStore),
    Postgres(PostgresStore),
}

impl WorldStore {
    /// Connect to whichever backend the URL scheme names: `postgres://` or
    /// `postgresql://` to Postgres, anything else (`sqlite://…`, `sqlite::memory:`)
    /// to SQLite.
    pub async fn connect(url: &str) -> Result<Self> {
        if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            Ok(WorldStore::Postgres(PostgresStore::connect(url).await?))
        } else {
            Ok(WorldStore::Sqlite(SqliteStore::connect(url).await?))
        }
    }
}

impl Persistence for WorldStore {
    async fn init(&self) -> Result<()> {
        match self {
            WorldStore::Sqlite(s) => s.init().await,
            WorldStore::Postgres(p) => p.init().await,
        }
    }

    async fn save(&self, snapshot: &Snapshot) -> Result<()> {
        match self {
            WorldStore::Sqlite(s) => s.save(snapshot).await,
            WorldStore::Postgres(p) => p.save(snapshot).await,
        }
    }

    async fn load(&self) -> Result<Loaded> {
        match self {
            WorldStore::Sqlite(s) => s.load().await,
            WorldStore::Postgres(p) => p.load().await,
        }
    }
}

impl KvStore for WorldStore {
    async fn kv_init(&self) -> Result<()> {
        match self {
            WorldStore::Sqlite(s) => s.kv_init().await,
            WorldStore::Postgres(p) => p.kv_init().await,
        }
    }

    async fn kv_get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        match self {
            WorldStore::Sqlite(s) => s.kv_get(key).await,
            WorldStore::Postgres(p) => p.kv_get(key).await,
        }
    }

    async fn kv_put(&self, key: &str, value: &[u8]) -> Result<()> {
        match self {
            WorldStore::Sqlite(s) => s.kv_put(key, value).await,
            WorldStore::Postgres(p) => p.kv_put(key, value).await,
        }
    }
}

impl AccountStore for WorldStore {
    async fn accounts_init(&self) -> Result<()> {
        match self {
            WorldStore::Sqlite(s) => s.accounts_init().await,
            WorldStore::Postgres(p) => p.accounts_init().await,
        }
    }

    async fn account_by_username(&self, username: &Username) -> Result<Option<Account>> {
        match self {
            WorldStore::Sqlite(s) => s.account_by_username(username).await,
            WorldStore::Postgres(p) => p.account_by_username(username).await,
        }
    }

    async fn account_by_id(&self, id: &AccountId) -> Result<Option<Account>> {
        match self {
            WorldStore::Sqlite(s) => s.account_by_id(id).await,
            WorldStore::Postgres(p) => p.account_by_id(id).await,
        }
    }

    async fn account_upsert(&self, account: &Account) -> Result<()> {
        match self {
            WorldStore::Sqlite(s) => s.account_upsert(account).await,
            WorldStore::Postgres(p) => p.account_upsert(account).await,
        }
    }

    async fn preferences(&self, id: &AccountId) -> Result<Vec<(String, String)>> {
        match self {
            WorldStore::Sqlite(s) => s.preferences(id).await,
            WorldStore::Postgres(p) => p.preferences(id).await,
        }
    }

    async fn set_preference(&self, id: &AccountId, key: &str, value: Option<&str>) -> Result<()> {
        match self {
            WorldStore::Sqlite(s) => s.set_preference(id, key, value).await,
            WorldStore::Postgres(p) => p.set_preference(id, key, value).await,
        }
    }

    async fn any_superuser(&self) -> Result<bool> {
        match self {
            WorldStore::Sqlite(s) => s.any_superuser().await,
            WorldStore::Postgres(p) => p.any_superuser().await,
        }
    }
}

fn validate_snapshot(snapshot: &Snapshot) -> Result<()> {
    let mut live = HashSet::with_capacity(snapshot.entities.len());
    for blob in &snapshot.entities {
        let object = blob.data.as_object().ok_or(Error::NotAnObject(blob.id))?;
        let value = object.get(Id::TAG).ok_or(Error::IdlessEntity(blob.id))?;
        let id: Id = serde_json::from_value(value.clone())?;
        if id.0 != blob.id {
            return Err(Error::InvalidSnapshot(format!(
                "Id does not match {:?}",
                blob.id
            )));
        }
        if blob.id.0 == u64::MAX {
            return Err(Error::IdSpaceExhausted);
        }
        if !live.insert(blob.id) {
            return Err(Error::InvalidSnapshot(format!(
                "duplicate live ID {:?}",
                blob.id
            )));
        }
    }
    for id in &snapshot.deletes {
        if live.contains(id) {
            return Err(Error::InvalidSnapshot(format!(
                "live ID {id:?} is also deleted"
            )));
        }
    }
    Ok(())
}

fn parse_meta<T: std::str::FromStr>(key: &str, value: Option<String>) -> Result<Option<T>>
where
    T::Err: std::fmt::Display,
{
    value
        .map(|value| {
            value
                .parse()
                .map_err(|error: T::Err| Error::MalformedMetadata {
                    key: key.to_owned(),
                    cause: error.to_string(),
                })
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_core::EntityBuilder;
    use musce_core::{Description, Locus, Name, World};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// The store under test. `MUSCE_TEST_DB` unset → a private in-memory SQLite
    /// (the local default); set → that URL's backend, so CI reruns the same
    /// black-box assertions against Postgres. On Postgres each test gets its own
    /// schema for parallel isolation, the equivalent of SQLite's per-connection
    /// `:memory:` database.
    pub(super) async fn test_world_store() -> WorldStore {
        match std::env::var("MUSCE_TEST_DB") {
            Ok(base) => {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let schema = format!("musce_test_{}", NEXT.fetch_add(1, Ordering::Relaxed));
                // Create the schema on a plain connection, then pin the store's
                // search_path to it via the connection `options`, so every query
                // this test runs lands in its own schema.
                let admin = PostgresStore::connect(&base).await.unwrap();
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "CREATE SCHEMA IF NOT EXISTS {schema}"
                )))
                .execute(&admin.pool)
                .await
                .unwrap();
                let sep = if base.contains('?') { '&' } else { '?' };
                let url = format!("{base}{sep}options=-c%20search_path%3D{schema}");
                WorldStore::Postgres(PostgresStore::connect(&url).await.unwrap())
            }
            Err(_) => WorldStore::connect("sqlite::memory:").await.unwrap(),
        }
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
        let store = test_world_store().await;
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
    }

    #[tokio::test]
    async fn account_upsert_then_by_username_roundtrips_every_column() {
        let store = test_world_store().await;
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
    }

    #[tokio::test]
    async fn account_by_username_unknown_is_none() {
        let store = test_world_store().await;
        store.accounts_init().await.unwrap();
        assert!(
            store
                .account_by_username(&name("nobody"))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn account_by_id_fetches_the_same_row_as_by_username() {
        let store = test_world_store().await;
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
    }

    #[tokio::test]
    async fn account_upsert_replaces_the_row_with_the_same_id() {
        let store = test_world_store().await;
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
    }

    #[tokio::test]
    async fn any_superuser_tracks_su_accounts() {
        let store = test_world_store().await;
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

        let store = test_world_store().await;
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
    }

    #[tokio::test]
    async fn removed_component_does_not_survive_reload() {
        // A component dropped between two saves must not resurrect on reload: the
        // save rewrites the whole component set, so the stale row is gone.
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a sign".into()));
        b.add(Name("north".into()));
        let sign = w.spawn(b).unwrap();

        let store = test_world_store().await;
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
    }

    #[tokio::test]
    async fn save_stamps_the_schema_version() {
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a thing".into()));
        w.spawn(b).unwrap();

        let store = test_world_store().await;
        store.init().await.unwrap();
        store.save(&w.snapshot()).await.unwrap();

        assert_eq!(store.load().await.unwrap().schema_version, SCHEMA_VERSION);
    }

    #[tokio::test]
    async fn unversioned_nonempty_world_is_rejected() {
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a thing".into()));
        w.spawn(b).unwrap();

        let store = SqliteStore::connect("sqlite::memory:").await.unwrap();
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
        // Entities present but the marker missing (a restored dump without meta):
        // next_id must land above the live max, never reset to 1 and reissue.
        let mut w = World::new();
        for _ in 0..3 {
            let mut b = EntityBuilder::new();
            b.add(Description("x".into()));
            w.spawn(b).unwrap();
        }

        let store = SqliteStore::connect("sqlite::memory:").await.unwrap();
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
        let store = SqliteStore::connect("sqlite::memory:").await.unwrap();
        store.init().await.unwrap();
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
        let store = SqliteStore::connect("sqlite::memory:").await.unwrap();
        store.init().await.unwrap();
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
        let mut w = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a thing".into()));
        let thing = w.spawn(b).unwrap();

        let store = test_world_store().await;
        store.init().await.unwrap();
        store.save(&w.snapshot()).await.unwrap();
        assert_eq!(store.load().await.unwrap().entities.len(), 1);

        w.despawn(thing);
        store.save(&w.snapshot()).await.unwrap();
        assert_eq!(store.load().await.unwrap().entities.len(), 0);
    }

    #[tokio::test]
    async fn kv_put_get_roundtrip() {
        let store = test_world_store().await;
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
    }

    #[tokio::test]
    async fn kv_shared_key_and_prefix_namespacing() {
        let store = test_world_store().await;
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
    }
}

#[cfg(test)]
mod regression;
