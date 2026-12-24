# Cold storage

> Status: the cold content store (`KvStore`) is built (`kv_init`/`kv_get`/`kv_put`)
> and wired to verbs: the reference app's `read`/`inscribe` fetch and overwrite a
> book's cold text through the async cold-op path (below). App-chosen shared keys
> (deliberate dedup) work today; automatic content-addressed dedup is deliberately an
> app/plugin concern, not an engine feature (see "Dedup is an app decision"). Cold
> *entities* (paging) remain unbuilt.

MUSCE splits durable data into two tiers. Everything registered is **hot**: resident
in memory and written into the world's per-component rows when it changes (the world
save/load model is [persistence.md](persistence.md)). That is the only tier that
reaches the world, and is right for the data an entity reasons about each tick. Some
data is different: large, rarely read, and wasteful to keep resident (a book's full
text, a mail archive, a long audit log). The home for it is **cold storage**, and the
model already leaves room for it without a migration.

- **Cold content, `KvStore`.** The entity stays resident (its name, location, and a
  small hot component holding a **key**), but the heavy payload lives in a separate
  content store, `kv (key TEXT PRIMARY KEY, value BLOB)`, fetched on demand (the
  reference app's `read` verb pulls a book's text by key; `inscribe` overwrites it).
  The app namespaces keys by prefix (`book:<id>`, `notes:<id>`). Portable keys
  must exclude NUL. SQLite accepts NUL in a key, but PostgreSQL rejects it
  in a text column. Multiple copies of a book can share one key. Values are
  engine-opaque bytes the app encodes and decodes; the engine never interprets cold
  data, which is why it can stay off-heap. `KvStore` is a **separate trait** from
  `Persistence` (the whole-world save/load contract) precisely so cold storage can
  be backed by object storage when payload size or operating requirements justify
  it, without disturbing world save. Core
  needs no change: a cold payload is simply *not a registered hot component*, so it
  never enters the component rows. The invariant to preserve: the `ComponentRegistry`
  stays the single authority for what the component rows contain, so "cold" means
  exactly "not registered hot," with no competing notion of what is persisted.
- **The wired path: async, off the sim thread, decode injected by the app.** A verb
  cannot touch the store (the sim holds none, and `kv_get`/`kv_put` are async), so it
  records a cold request (`ColdOp`) exactly as it records perception output; the
  runtime routes these to a cold task that owns the store, and the task's result rides
  the normal event outbox **straight to the reader's connection** (no round-trip back
  through the sim, since a read mutates nothing). Decoding a fetched value into
  deliverable text is **app knowledge** (the app encoded it), so it is an injected
  `App.decode_cold` the task calls. An absent key delivers a blank-page line.
  A decoder panic closes the queue and stops the sim. The worker refuses
  remaining reads and finishes accepted writes before propagating the panic.
  The task applies same-key ops in
  issue order (read-your-writes, no lost writes), free today from the single consumer;
  parallelize only if measured queue pressure requires it, preserving that
  *per-key* order (route by `hash(key)`).
  This is the task's processing order, distinct from the cold-data-first write
  sequencing below (which concerns only content-derived keys).
- **Queue limit.** `RuntimeLimits.cold_capacity` counts waiting operations
  (1024 by default), regardless of payload size. The host reserves space for
  all cold requests from one command without waiting. If the batch cannot
  fit, the host queues none of it and sends feedback to the caller. World
  changes made by the command stand.
- **No cascade, no cross-store transaction.** A deleted entity does **not** delete
  `kv` rows: a row may be shared, so its lifetime is not entity-scoped. Orphans (a `kv`
  row no entity references) are an accepted storage cost; a GC pass (mark-sweep over
  referenced keys, or a refcount) is deferred until measured orphan growth warrants
  it. The reference app's book path
  keys cold rows to the entity id (`book:<id>`), so the key is fixed at spawn and the
  referencing component is written *before* any bytes exist: reading an unwritten key
  reads as blank, not as a dangling reference, so write ordering is moot for it (a
  failed `kv_put` just leaves the page blank until the next `inscribe`). The stricter
  **cold-data-first** ordering matters only when a key is *derived from its bytes* (a
  content hash), where the key changes on every edit. That is deliberately not an
  engine feature (see the next bullet).
- **Dedup is an app decision, and that is where the seam ends.** There are two ways to
  make copies share a `kv` row, and the engine owns neither, on purpose:
  - **An app-chosen shared key**, used *deliberately*: an app points many entities at
    one key (`book:<title-version>`) because it means them to be the same, and treats
    that row as **immutable by convention** (you author a canonical book, you do not
    `inscribe` it). The app chooses the shared key in place of the entity ID.
  - **A content-addressed key** (`book:<hash(bytes)>`) makes dedup *automatic* but only
    stays coherent while the content is immutable: editing one copy changes its hash,
    so the key must be reallocated and the referencing hot component rewritten
    (copy-on-write), and orphaned hashes then need GC. That is the mutable-and-shared
    corner, the most complex place to add automatic collapse and the least often
    wanted (immutable shared content is already served by the shared-key case above,
    with no hashing). So the engine stays out of it: a consumer that wants content
    addressing builds a hash-id scheme *on top of* `KvStore` (an app module today, a
    plugin crate later); the engine provides the opaque byte store and the async
    read/write path, and nothing about identity or dedup.

  Not an offline cleanup job, either: the key lives in a **hot** component, so
  collapsing rows after the fact means rewriting live entities' keys, i.e. mutating
  world-truth out of band, which fights "the world is authoritative, the DB is
  derived." Sharing is decided at authoring time or not at all.
- **Cold content uses explicit access.** The book path fetches opaque bytes by
  key through `ColdOp`; registered components stay resident world state.

- **Cold entities (paging) is a different feature.** A vast library where most
  entities are not resident until browsed is not field-laziness; it is paging, and
  it lands on the `EntityIndex`, which today is binary (an id resolves to a live
  handle or is absent) and would need a third "exists but not loaded" state. It
  overlaps sharding's zone-scoped load (the same `zone` column selects a subset),
  so review both with a shared subset-load consumer. Defer paging until measured
  resident-world size requires it.
