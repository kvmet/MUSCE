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
    #[error("entity {id:?} has malformed JSON for component {tag:?}: {source}")]
    ComponentJson {
        id: EntityId,
        tag: String,
        source: serde_json::Error,
    },
    #[error("entity {0:?} blob is not a JSON object")]
    NotAnObject(EntityId),
    #[error("entity {0:?} has no Id component")]
    IdlessEntity(EntityId),
    #[error("component rows reference entities absent from the roster: {0:?}")]
    OrphanComponents(Vec<EntityId>),
    #[error("persisted world has rows but no schema_version marker")]
    MissingSchemaVersion,
    #[error("malformed account row: {0}")]
    MalformedAccount(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Engine format for stored component tags and values. Apps version their
/// own data through [`WorldStore::for_app`].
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
    /// Apply an ordered delta to a fresh or current world. The counter must
    /// cover every submitted ID and never fall below the stored counter.
    fn save(&self, snapshot: &Snapshot) -> impl std::future::Future<Output = Result<()>> + Send;
    /// Load the full world.
    fn load(&self) -> impl std::future::Future<Output = Result<Loaded>> + Send;
}

/// A content store for cold data: large, rarely-read payloads (a book's text, a
/// mail archive, PC notes) kept on disk instead of resident in the world. Separate
/// from [`Persistence`] (the whole-world save/load contract) because it is a
/// different concern with a different access pattern, so cold storage can be backed
/// differently (object storage) later without disturbing the world-save contract.
/// Portable keys exclude NUL because PostgreSQL stores keys as text.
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
/// mutation, and a superuser check at bootstrap. The [`Account`] type lives in
/// `musce_auth`. The store indexes `id` and `username` for lookups and checks the
/// `su` column at startup.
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
    /// Check authority and superuser IDs before deciding whether to seed an operator.
    fn any_superuser(&self) -> impl std::future::Future<Output = Result<bool>> + Send;
}

const NEXT_ID_KEY: &str = "next_id";
const SCHEMA_VERSION_KEY: &str = "schema_version";
const APP_ID_KEY: &str = "app_id";
const APP_VERSION_KEY: &str = "app_version";

#[derive(Clone, PartialEq)]
struct AppIdentity {
    id: String,
    version: u32,
}

impl AppIdentity {
    fn new(id: String, version: u32) -> Result<Self> {
        if id.is_empty() || id.contains('\0') {
            return Err(Error::MalformedMetadata {
                key: APP_ID_KEY.into(),
                cause: "expected a nonempty ID without NUL".into(),
            });
        }
        if version == 0 {
            return Err(Error::MalformedMetadata {
                key: APP_VERSION_KEY.into(),
                cause: "expected a positive version".into(),
            });
        }
        Ok(Self { id, version })
    }
}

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
            id         TEXT NOT NULL PRIMARY KEY,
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

// Distinct text keys must never resolve to the same session identity.
fn stored_account_id(id: &str) -> Result<AccountId> {
    let parsed = id
        .parse::<AccountId>()
        .map_err(|e| Error::MalformedAccount(format!("account {id}: id: {e}")))?;
    if parsed.to_string() != id {
        return Err(Error::MalformedAccount(format!(
            "account {id}: id: must be stored as {parsed}"
        )));
    }
    Ok(parsed)
}

fn encode_app_data(account: &Account) -> Result<String> {
    encode_json(&account.app_data)
        .map_err(|e| Error::MalformedAccount(format!("account {}: app_data: {e}", account.id)))
}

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
    let account_id = stored_account_id(&id)?;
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
        let value = serde_json::from_str(&data).map_err(|source| Error::ComponentJson {
            id: EntityId(id as u64),
            tag: tag.clone(),
            source,
        })?;
        groups.entry(id).or_default().insert(tag, value);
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

    /// Require this app ID and saved data version on every world load and save.
    /// The ID must be nonempty and exclude NUL. The version must be positive.
    /// The first save to a fresh store records both. Existing unmarked worlds
    /// require an unbound store. Accounts and cold content are independent.
    pub fn for_app(mut self, app_id: &str, app_version: u32) -> Result<Self> {
        let app = AppIdentity::new(app_id.to_owned(), app_version)?;
        match &mut self {
            Self::Sqlite(store) => store.app = Some(app),
            Self::Postgres(store) => store.app = Some(app),
        }
        Ok(self)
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

fn encode_json(value: &Json) -> serde_json::Result<String> {
    let text = serde_json::to_string(value)?;
    // The reader limits container depth even when the writer accepts it.
    if value.is_array() || value.is_object() || value.is_f64() {
        serde_json::from_str::<Json>(&text)?;
    }
    Ok(text)
}

struct SaveRows<'a> {
    entities: Vec<(i64, Option<i64>)>,
    components: Vec<(i64, &'a str, String)>,
}

fn prepare_snapshot(snapshot: &Snapshot) -> Result<SaveRows<'_>> {
    let mut live = HashSet::with_capacity(snapshot.entities.len());
    let mut entities = Vec::with_capacity(snapshot.entities.len());
    let mut components = Vec::new();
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
        let id = blob.id.0 as i64;
        entities.push((id, blob.zone.map(|z| z.0 as i64)));
        for (tag, value) in object {
            components.push((id, tag.as_str(), encode_json(value)?));
        }
    }
    for id in &snapshot.deletes {
        if live.contains(id) {
            return Err(Error::InvalidSnapshot(format!(
                "live ID {id:?} is also deleted"
            )));
        }
    }
    if let Some(id) = live
        .iter()
        .chain(&snapshot.deletes)
        .find(|id| id.0 >= snapshot.next_id)
    {
        return Err(Error::InvalidSnapshot(format!(
            "next_id {} must exceed {id:?}",
            snapshot.next_id
        )));
    }
    Ok(SaveRows {
        entities,
        components,
    })
}

const READ_METADATA: &str = "SELECT
    (SELECT value FROM meta WHERE key = $1),
    (SELECT value FROM meta WHERE key = $2),
    (SELECT value FROM meta WHERE key = $3),
    (SELECT value FROM meta WHERE key = $4),
    EXISTS(SELECT 1 FROM entities) OR EXISTS(SELECT 1 FROM components),
    EXISTS(SELECT 1 FROM meta)";
const INSERT_APP: &str = "INSERT INTO meta (key, value) VALUES ($1, $2), ($3, $4)";

type MetadataRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
    bool,
);

struct Metadata {
    next_id: Option<u64>,
    schema_version: Option<u32>,
    populated: bool,
    fresh: bool,
}

impl Metadata {
    fn read(
        (marker, schema, id, version, populated, has_meta): MetadataRow,
        expected: Option<&AppIdentity>,
    ) -> Result<Self> {
        let stored = match (id, parse_meta(APP_VERSION_KEY, version)?) {
            (Some(id), Some(version)) => Some(AppIdentity::new(id, version)?),
            (None, None) => None,
            (id, _) => {
                let missing = if id.is_none() {
                    APP_ID_KEY
                } else {
                    APP_VERSION_KEY
                };
                return Err(Error::MalformedMetadata {
                    key: missing.into(),
                    cause: "missing from app metadata".into(),
                });
            }
        };
        // A save can outlive its last entity and still own the ID counter.
        let fresh = !populated && !has_meta;
        match (expected, stored) {
            (Some(app), Some(saved)) if *app != saved => {
                return Err(Error::InvalidSnapshot(format!(
                    "expected app {:?} version {}, found {:?} version {}",
                    app.id, app.version, saved.id, saved.version
                )));
            }
            (Some(_), None) if !fresh => {
                return Err(Error::InvalidSnapshot(
                    "existing world has no app metadata".into(),
                ));
            }
            (None, Some(saved)) => {
                return Err(Error::InvalidSnapshot(format!(
                    "world requires app {:?} version {}",
                    saved.id, saved.version
                )));
            }
            _ => {}
        }
        Ok(Self {
            next_id: parse_meta(NEXT_ID_KEY, marker)?,
            schema_version: parse_meta(SCHEMA_VERSION_KEY, schema)?,
            populated,
            fresh,
        })
    }

    fn validate_save(&self, next_id: u64) -> Result<()> {
        match self.schema_version {
            Some(stored) if stored != SCHEMA_VERSION => {
                return Err(Error::InvalidSnapshot(format!(
                    "cannot save schema {SCHEMA_VERSION} over stored schema {stored}"
                )));
            }
            None if self.populated => return Err(Error::MissingSchemaVersion),
            _ => {}
        }
        if let Some(stored) = self.next_id
            && next_id < stored
        {
            return Err(Error::InvalidSnapshot(format!(
                "next_id would decrease from {stored} to {next_id}"
            )));
        }
        Ok(())
    }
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
mod tests;

#[cfg(test)]
mod regression;

#[cfg(test)]
mod account_regression;

#[cfg(test)]
mod save_tests;
