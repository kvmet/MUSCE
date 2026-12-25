# Accounts

> Status: built. The `Account` row, `Username`, `Credential`, and account
> preferences on SQLite and Postgres are implemented and tested. Deferred work is
> listed in [authorization.md](authorization.md).

An account is infrastructure, not a world entity (see
[authorization.md](authorization.md) for why, and for how a login and a grant flow
through the runtime). This doc covers the record itself: its fields, the types that
hold their invariants, and how the row is stored.

## Accounts live in the one store, not a parallel one

Accounts follow the same rule as the rest of the engine: **one persistence path.**
The `accounts` table lives in the shared `WorldStore` (same database, same trait,
same pool, same migration story), written with ordinary per-row upserts. A
dedicated *table* is not a separate *path*.

**One writer.** `account_upsert` replaces the whole row, so two writers that each
read, change, and write one account would lose one change. The upsert is safe
because the account task is the only writer after boot and it serves one op at a
time: each read, change, and write of a row finishes before the next op starts. The
operator seed writes before that task starts.

The account authentication secret is not special-cased out of this. A password hash
is a column on the account row like any other, kept out of the hot world for free
because accounts are not resident world state to begin with.

## The account record

`Account` ([account.rs](../../musce_auth/src/account.rs)) is a plain row with
public fields. The store checks username uniqueness and whether it can read the
encoded app data before replacing an account.

- **`id: AccountId`**: a stable, opaque v7-UUID surrogate key, minted by
  `Account::new`, never reused. Everything durable points at the id, not at the
  name.
- **`username: Username`**: the unique login name
  ([username.rs](../../musce_auth/src/username.rs)). A `Username` is 1 to 32 bytes
  of `a-z`, `0-9`, `_`, and `-`. Parsing folds ASCII uppercase to lowercase and
  refuses everything else: no trimming, no whitespace, no other characters. The
  rule is strict from the start because it is the uniqueness rule: with one
  spelling per name, the store's `UNIQUE` column alone guarantees that no two
  accounts differ only by case or by a character a person cannot see, and widening
  the alphabet later is an addition while narrowing it would strand stored names.
  The session floor parses the typed name, the one synchronous place that can tell
  the connection the rule (`Usernames use 1 to 32 of the characters a-z, 0-9, _
  and -.`); past the floor only a `Username` travels, through `AccountOp` and into
  `AccountStore::account_by_username`. The name is not the key, so a rename would
  touch one column, but no rename path exists.
- **`credential: Option<Credential>`**: the password hash. `None` is an account no
  password logs in to; the engine writes none, and the state is kept for accounts
  that authenticate another way. Boot refuses a superuser `operator` in this state
  (see [authorization.md](authorization.md)).
- **`caps: BTreeSet<String>`**: capability *names*. Names, not ids, because a
  `CapId` is a runtime handle, not a stable key (see
  [authorization.md](authorization.md)). A set, so a name is
  held once: `insert` and `remove` report whether the grant or revoke changed
  anything. Stored as a JSON array; a stored array that lists a name twice is
  corrupt data and fails the load.
- **`su: bool`**: the superuser bit, its own column. A distinct axis, *not* a
  capability, so it maps onto the verdict's su override, the generic grant path
  cannot set it, and "who are the superusers" is a real query. The operator seed
  is the only operation that sets it.
- **`status: AccountStatus`**: `Active` or `Disabled`, the one authorization axis
  the engine enforces itself: a `Disabled` account cannot authenticate. No
  operation writes it; disabling an account is a manual database edit, and it does
  not end that account's live sessions.
- **`app_data: Json`**: an opaque JSON value the engine stores and hands back but
  never reads, reserved for the app's own account machinery (subscriber tiers,
  approval flags, ban reasons). `Account::new` sets an empty object and nothing an
  app can reach writes it; the login veto reads it.

`AccountStatus` has one string form, `as_str` and `FromStr`, used by the store
column. The record has no serde form: the store is its only encoding.

The engine reads exactly two account axes, `su` and `status`, and holds each as a
column; caps are opaque membership; everything else is app data. That is "the engine
owns a kind iff it reads it" applied to accounts.

## Credentials and hashing

`Credential` ([credential.rs](../../musce_auth/src/credential.rs)) is an argon2id
PHC string (algorithm, version, cost parameters, a per-hash random salt, and the
digest in one string) that this build can verify. It has two constructors and both
guarantee that; a password generator sits beside them:

- `Credential::hash(password)` hashes with the default cost parameters and a fresh
  salt from the OS random source.
- `generate_password()` returns 128 bits from the OS random source as 32 hex
  characters; the operator seed hashes one with `Credential::hash`.
- `Credential::from_stored(phc)` accepts a stored string only if the algorithm is
  `argon2id`, the version is 19, the cost parameters are ones argon2 accepts, the
  salt decodes to at least 8 bytes, and the digest is 32 bytes. It parses and
  computes no hash, so the store runs it on every account read.

`verify(password)` returns `Ok(true)` or `Ok(false)`. It keeps an `Err` for a fault
argon2 reports on a credential that passed construction, so that fault is logged
and refused instead of panicking the account task.

Three rules it holds:

- **Never on the sim thread.** argon2 is deliberately slow; a verify on the 10 Hz
  tick would stall every connected player. `hash` and `verify` run on the account
  task's blocking pool.
- **A corrupt hash is not a wrong password.** A stored string that `from_stored`
  refuses fails the account read as a storage error, before any login is judged.
  The connection sees the generic `Authentication failed.` and the fault is logged.
- **The hash stays out of text.** `Credential` has no `Display` and no serde form,
  its `Debug` prints a redaction, and `MalformedCredential` carries a fixed reason,
  never any part of the stored string. `expose` returns the string for the store
  column.

## Storage: the `accounts` table

The table is columnar, one column per field
([accounts_table_ddl](../../musce_persistence/src/lib.rs)): `id`, `username`
(`UNIQUE`), `credential` (nullable), `caps` (JSON text), `su` (the dialect's boolean
word, `INTEGER` on SQLite / `BOOLEAN` on Postgres), `status`, and `app_data` (JSON
text). The database indexes `id` and `username`. Bootstrap checks the `su`
column once at startup.

Both backends use `assemble_account` to validate a stored row. The UUID must
match the lowercase, hyphenated text that `AccountId` displays. Otherwise two
distinct database keys could share a session identity. The username must also
match its stored spelling exactly. A present credential must pass
`Credential::from_stored`. Errors omit credential contents. The status must be
known. Reads accept capability names in any order and reject duplicates.
Writes sort the names. An update that exceeds the JSON reader's depth limit
leaves the previous `app_data` and all other columns intact.

Bootstrap validates every superuser ID before deciding whether to create an
operator. Both stores require a nonnull primary key. SQLite also checks for
null IDs in existing tables and accepts only integer 0 or 1 for `su`, even
when another row holds a valid superuser. PostgreSQL uses a boolean column.
The account worker finishes accepted mutations even after the sim exits
or the [login veto](authorization.md) panics. A veto panic closes the queue
and refuses pending logins. When a requester disconnects, the host still
refreshes grants, updates preferences and ends sessions affected by password
changes before discarding the requester's reply.

`AccountStore` is a trait beside `Persistence` and `KvStore`, implemented on both
backends and forwarded through `WorldStore`. Its methods are `accounts_init`,
`account_by_username` (login and admin lookup, keyed by a `Username`),
`account_by_id` (self-service, where a connection holds its authenticated
`AccountId`, not a typed username), `account_upsert` (the operator seed, create,
grant, revoke, and password change), `preferences`, `set_preference`, and
`any_superuser` (the seed gate). No full load, no whole-set snapshot: the sim
holds no global account map, so the store is read by username or id on demand and
written per row on mutation.

## Player preferences

`accounts_init` also creates `account_preferences`. Each row stores one explicit
choice as canonical text under the primary key `(account_id, key)`. The foreign
key references `accounts.id` with cascading deletion. Existing accounts start
with no rows. Saving a value equal to the current default pins that choice.
Reset deletes just the named row, so later defaults apply.

Only registered keys are visible. A stored value must parse and encode back to
the same word. An invalid value leaves the row intact, uses the declared default
and reports the key privately at login and in diagnostics. Unknown keys stay
untouched. A failed read refuses the login. Player writes cannot reach
`app_data`, which may contain login policy.

Authenticated writes run on the serial account task. On success, the host
updates all sessions of that account and clears their temporary choice for
that key, even if the writer disconnected. Only a connection still bound to
that account receives the reply. Until success, every session keeps its last
confirmed values. A full queue or a failed write reports the failure privately.

The [session floor](networking-and-sessions.md) owns temporary overrides.
The [app registry](engine-and-app.md) defines the available keys.
