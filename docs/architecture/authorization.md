# Authorization

> Status: built for local use. Typed browser login and password change, redacted
> secrets, the username rule, a password byte limit, bounded account admission, and
> the seeded operator password are implemented. Local raw TCP retains inline
> credential commands; local WebSocket accepts only typed secret operations. Every
> login verifies a password. Command authority is enforced by `CommandTable`
> gates and canonical affordance authority by the shared performer before app code
> runs. Protected remote login, hostile-load verifier controls, operator recovery,
> OpenID Connect, and revocable session resumption remain conditional. See
> [production-hardening.md](production-hardening.md).

Two things are kept apart. **Authentication** proves which account a connection is:
a credential check that yields an `AccountId`. **Authorization** decides what that
connection may do: a `Verdict` the gate consults. They are separate because a
connection has an account long before it has a body, and because the credential
check is slow and off-thread while the gate check is a hot per-command read.

The shaping decision: **an account is infrastructure, not a world entity.** Accounts
exist before any character, must not ride the world's snapshot cadence, and must not
be walked by app systems or the reflection admin layer. So they are *not* entities
in the ECS world. They are a thin, columnar table in the same store as the world.
Authorization is then a `Verdict` resolved from an account's capabilities and its
superuser bit. `Caller` keeps the actor, connection, and verdict together; the built
command dispatch seam constructs `Ctx` from that one bundle and consults the verdict
through a verb's `CommandTable` gate. Verbs retain read-only `verdict`, `permits`,
and `is_su` queries for scoped rules. The canonical performer likewise consults
the same verdict through the affordance's own gate before app code runs. Player
perform is lent through `Ctx`, which also rejects an action naming a different
actor; autonomous perform is lent through `SystemCtx` with an explicit verdict
(see [affordances.md](affordances.md)): the app's chosen default, or, for a
pursuit a player started, that player's connection's verdict, read fresh from
the session floor each turn ([goal commands](agency/goal-commands.md)).

## The account record and its storage

The `Account` row, the `Username` and `Credential` types that hold its invariants,
and the `accounts` table are in [accounts.md](accounts.md). This doc uses three
facts from there: an account holds capability *names* and a separate `su` bit; a
`Disabled` status refuses authentication; the account task is the only writer.

## Capabilities and the verdict

Capabilities are **strings in code and in the database, interned to a `CapId` at
startup.** They cannot be a single compile-time enum: the engine and the app are
different crates that must share one `CapId` space so a single `Verdict` can hold
both, and an enum cannot span crates. So the app declares its vocabulary while
wiring its gates, and `CapRegistry` ([registry.rs](../../musce_action/src/registry.rs))
mints a `CapId` per name. Gate registration and grant resolution both go through
that one registry, so a gate's id and a grant's id denote one capability. The
**engine registers no capabilities of its own** (su and status are columns, not
caps); every name is the app's.

A `CapId` includes a private process-unique provenance token minted by its
`CapRegistry`, in addition to its registry-local slot. Two registries' first ids
therefore cannot compare equal accidentally: wiring a gate from one registry to a
grant set resolved by another fails closed. Names remain idempotent within one
registry and the token is runtime-only; persisted grants are still strings. Both
the provenance counter and registry-local slot allocation fail closed on exhaustion
rather than wrapping an identity.

Because ids are runtime handles, grants persist as *names* and resolve at load.
`CapRegistry::resolve_set` returns any names it could not resolve *separately* from
the ones it could, so vocabulary drift (a grant naming a capability the current
build no longer defines) surfaces as a log line rather than a silently dropped
grant.

The `Verdict` ([caps.rs](../../musce_action/src/caps.rs)) is the pure primitive the
gate compares against: a resolved `CapSet` plus a superuser override. `permits(cap)`
is `su_override || caps.contains(cap)`. `Verdict::resolved(caps, su, quelled)`
builds it from an account's authorization and a connection's quell state, and is the
one place the quell rule lives.

Two properties the verdict enforces:

- **Authority is per-account, not per-body.** The verdict keys off the connection's
  account, never the resolved actor, so possessing or `@play`-selecting a privileged
  body cannot borrow its authority.
- **`@quell` suppresses account permissions on one connection.** The guest
  verdict sets aside both superuser access and granted capabilities. Repeating
  the command restores the account's current permissions.

## The runtime flow

**Startup.** The app declares its cap vocabulary. The host opens the shared
store and loads the saved world. The sim thread checks the schema and rebuilds
the world before the host can create an operator. An unreadable world leaves
the account rows untouched. The operator check must succeed before the app
can seed an empty world.

**Authenticate** (an async round-trip, the `ColdOp` analogue). A typed message or
local raw TCP login reaches the sim. The session floor parses the name into a
`Username`, refusing an invalid one with the rule, then issues an auth op to the
bounded account task and marks the connection pending. While a login or
password change is pending, the host pauses waiting commands and refuses new
lines, pointed actions and credential requests. Snapshot and offer lookups
still use the current actor. Offers use the current verdict, including
`@quell`. A successful login installs the new account's permissions.

The account task looks up the username, applies the **engine hard gate** (`Disabled` is refused,
unconditionally), verifies the password against the stored argon2 hash on a blocking
pool (an account with no credential refuses every password), then runs the **app
login veto**: an injected hook given
an `AccountView` (the username, the status, and `app_data`) that may refuse the
account (approval workflows, region locks). The veto runs after the hard gate, so
the status it sees is always `Active`; it is not given `su` or the credential. The
veto can only *further restrict*; it cannot lift `Disabled`. On success the task hands the sim
`{ conn, AccountId, CapSet, su }` and the account's preference rows. The session
stores preferences separately from the verdict. Only the authenticated account
ID can select the target of a preference write. Changing account identity clears the character attachment;
reauthenticating the same account preserves it. Account outcomes distinguish
authentication completion, credential-operation completion, feedback, and
authorization refresh. Each credential operation clears only its connection's
pending flag. A grant or unrelated feedback cannot complete a pending login.

**Authorized command.** The gate builds the `Verdict` from the session's cached
`{ CapSet, su, quelled }`, no store touch on the hot path.

**Account writes.** `@grant` / `@revoke` / `@account new` (su-gated) carry a `Username`
parsed at the floor. Grant and revoke load the target by username, change `caps`,
and upsert the row; if the target is online, its cached caps are refreshed too.
Grant refuses a name outside the vocabulary. Revoke removes any name the account
holds, so a grant that outlived its capability can be removed. An outcome is
`accepted` only when the operation changed the store.

**Self-service password change.** A typed message, or local raw TCP
`@password <old> <new>` with alias `@pw`, changes the authenticated account's own
password. It loads by the session's `AccountId`, verifies the current password on
the blocking pool, hashes the new one there, and upserts. Once the row is written,
the sim ends every other session of that account: each drops to a guest with no
character, stays connected, and is told to log in again. The connection that
proved the old password stays bound. A password is often changed because someone
else knows it, so a session opened with the old password must not outlive it.
`Sessions::end_sessions(account, keep)` is the one primitive for this; a disable
verb and operator reset use it with no connection kept.

**New passwords.** Every path that sets a password (`@account new`, the typed and
inline password change) refuses an empty one at the session floor. That is the
whole password policy. A login attempt may be empty; it fails verification.

Typed passwords preserve their full UTF-8 byte sequence, including spaces. Local
raw TCP compatibility commands split on whitespace and therefore cannot represent
every password the typed path can. `@login`, `@password`, and `@account new`
refuse with their usage line when a word follows the last argument, so a password
with a space is never stored cut short. They remain migration forms, not the
remote API.

**Task failure.** If the app's login veto panics, the account task closes
its queue and refuses the current and remaining logins. The task processes
accepted mutations in order with the usual checks, then propagates the panic.
The sim stops on the next tick and `run` reports the cause.

## The operator seed

There is one login path: a password checked against a stored credential. No verb
grants authority by transport. A loopback raw TCP peer is not proof of an
operator: the listener accepts any newline-delimited bytes, and a web page in a
local browser can POST a text body to it, each body line arriving as a command.

So operator authority is proven by reading the server log. When the store holds no
superuser, boot generates a random password (128 bits from the OS random source,
32 hex characters), hashes it on the blocking pool, stores the superuser
`operator` with that credential, and logs the password once at `info`.
Browser users log in and change the password through the private account
controls. Only loopback raw TCP accepts `@login operator <password>` and
`@password` as command lines. Before hashing or writing, boot checks that the password
fits `max_password_bytes` and that `musce_host` info events with a message
are enabled. These checks apply even in headless mode. The host cannot
verify log delivery. A store with a superuser skips seeding and both checks.

For an empty world, `App.seed` receives the `AccountId` of the new or existing
active superuser named `operator`. If another superuser exists but `operator`
is absent or lacks superuser authority, the app receives `None`. A disabled
operator also yields `None`. A superuser named `operator` without a credential
blocks boot before the app can seed. Boot never rewrites a stored credential.

Deleting the only superuser account lets the next boot create a new operator
with a new ID. Existing characters keep their stored owner IDs. The app owns
any transfer of ownership.

## Sessions and resumption

A session is in-memory and connection-scoped: the floor maps a `ConnectionId` to the
account it authenticated as, plus play state (the driven character, the quell bit).
It dies with the connection, which is correct: a process restart drops every
connection anyway, so persisting session state would persist garbage.

**Resumable sessions** (a new connection resumes account identity without resending
the password) are deferred until a reconnect client needs them. The proposed
durable record holds only a digest of a random,
opaque, expiring and revocable bearer token plus its `AccountId` and lifecycle
metadata; successful use rotates it atomically. The plaintext token crosses only a
protected typed channel and never enters a URL or ordinary diagnostic. Two
decisions already in place keep this additive: the record references the immutable
id (not the rename-able username), and every authentication method already
converges on an `AccountId`. Getting the *body* back is separate (durable
`Controls`/`Focus` plus a fresh `@play` attachment), not the token's job. The full
contract and browser-storage boundary are in
[production-hardening.md](production-hardening.md).

## Built vs deferred

Built and tested:

- [`Credential`](accounts.md#credentials-and-hashing) validates stored Argon2id
  hashes at load and verifies passwords using the cost parameters in each hash.
- `Username`: the one login-name rule, applied at the session floor and checked
  again on every account read.
- The `Account` row with public fields, `caps` as a set, and the string forms the
  store uses (`AccountId: Display + FromStr`, `AccountStatus::as_str` + `FromStr`).
- The `accounts` table and `AccountStore` (including `account_by_id`) on SQLite and
  Postgres, with every stored field checked on read and corrupt rows reported by
  account id and field.
- The `CapRegistry` interner and `Verdict::resolved` (the quell rule).
- The bounded off-thread account task and its ops (authenticate, create,
  grant/revoke, preference edits and self-service password change), the pending
  input rules, the app login veto, the operator seed with its logged
  password, and session-cached authorization. A failed account task stops the run.
- Typed WebSocket credential messages and replies, redacted secret diagnostics,
  private browser controls, and the password byte limit.
- Real credential verification: local raw TCP and typed local WebSocket login
  verify the stored Argon2 hash off-thread. No login skips the password.
- New passwords are non-empty. Inline credential commands, `@grant`, and `@revoke`
  refuse extra words.
- Self-service password change keyed by the session's `AccountId`, with both
  hashing steps off-thread, ending the account's other sessions.

Deferred with triggers:

- Operator reset for other accounts; pair live authorization, `end_sessions`,
  and redacted durable audit. Revoke resumable tokens when present, without making
  tokens a prerequisite.
- Protected remote passwords and cross-connection abuse controls with the first
  authenticated nonloopback deployment. Current remote refusal remains in force.
- Resumable tokens with a reconnect client and its storage/lifecycle policy.
- OpenID Connect with an identity-provider requirement, resolving the same
  `AccountId` and current authorization.
- Ownership and character selection with a multi-character account consumer.
- A disable verb, paired with `end_sessions`, with the first operator who
  must lock an account out without a database edit. `status` has no write path.
- An `app_data` write path with the first app whose login veto or account
  machinery needs stored data. Nothing an app can reach writes `app_data`.
- A rename verb with the first request to change a login name. It writes one
  column because nothing durable points at the name.
- Login replies that do not reveal account state. The replies distinguish an
  unknown name, a disabled account, an account with no password, and a wrong
  password, and an unknown name skips argon2, so an unauthenticated connection can
  enumerate accounts by reply text or by timing. Fix it with the first
  authenticated nonloopback deployment (see
  [transport and auth hardening](production-hardening-transport-and-auth.md)).

See [production hardening](production-hardening.md) for the coupled contracts.
