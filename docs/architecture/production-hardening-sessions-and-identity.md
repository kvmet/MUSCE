# Production Hardening: Sessions, Recovery, and Identity

> Status: deferred. Resumption needs a reconnect client; recovery needs operated
> accounts; each additional identity method needs a concrete client or deployment.
> These features have independent triggers. See [production-hardening.md](production-hardening.md).

## Resumable sessions: pair with a reconnect client

**Outcome.** A new protected connection can prove continuity with a prior login
without resending the password. Resumption restores account identity and current
authorization only; it does not persist a socket, the quell bit, a modal overlay,
or an `@play` attachment.

### Token and store contract

Mint at least 256 random bits from the OS CSPRNG after successful authentication.
Return the opaque bearer secret only through a typed protected response. Store a
SHA-256-class digest, never the bearer value, with a stable record id, `AccountId`,
issue time, absolute expiry, idle expiry/last-use, and revocation metadata. On
successful resume, rotate in one storage transaction: the presented record becomes
unusable and one replacement is returned. Concurrent reuse has one winner.

Add a `SessionStore` concern to the shared `WorldStore` with equivalent SQLite and
Postgres implementations. Required operations are insert/replace, consume-and-
rotate, revoke one, revoke all for an account, and expiry cleanup. Database time
representation and transaction isolation are fixed in trait tests, not left
backend-specific.

### Lifecycle policy

Explicit logout revokes the presented token. Self-service password change revokes
all resumable tokens and ends the account's other live sessions, while allowing the
connection that proved the old password to remain live. Operator reset revokes all tokens and all live sessions for the target
account. Account disablement prevents resume and invalidates tokens. Every resume
reloads the account and resolves current grants; no cached authorization is
embedded in the token.

A credential or status mutation, required token revocations, and its durable audit
record commit atomically in the shared store or through a transactional outbox.
Success is reported only after that commit. Live-session invalidation follows the
durable commit and fails closed if it cannot complete.

### Browser storage decision

The engine must not call JavaScript `localStorage` a secure long-lived token store.
Two useful slices are possible:

1. an in-memory web token supports automatic recovery from transient WebSocket
   reconnects while the page remains open;
2. persistence across browser restarts requires a same-origin HTTPS session
   endpoint that can set a `Secure`, `HttpOnly`, appropriately `SameSite` cookie,
   or an equally reviewed host adapter.

The first slice does not pretend to provide the second. Tokens never appear in a
WebSocket URL or query string. Native/terminal clients are responsible for an OS
credential store before they opt into persistent resumption.

**Tests.** Cover digest-only storage, entropy/length, protected-channel issuance,
expiry, idle timeout, atomic rotation and replay rejection, logout, password
change/reset/disable revocation, grant refresh on resume, backend parity, and no
token values in diagnostics.

**Completion gate.** The engine protocol and store support safe resumption. A web
client advertises only the persistence level its chosen token storage actually
provides.

## Operator recovery: pair with operated accounts

**Outcome.** An authorized operator can recover an account whose password is lost
without database surgery, and the action leaves no old session credential valid.

Add an operator-only password reset operation through the typed secret boundary.
Resolve the target to `AccountId` before mutation; verify the caller's live,
unquelled superuser verdict; hash off-thread under the same resource limits; update
the account; invalidate the target's live sessions and any resumable tokens; and emit a
durable security audit event containing actor account, target account, action,
timestamp, and outcome but no secret. Account disable/enable and session
revocation should use the same administration service rather than accumulating
command-specific store code.

Recovery does not require a token store when resumption is absent. Choose audit
retention and its durable sink with this feature. A lost operator password is
recovered by deleting the `operator` row, which the next boot reseeds. Resetting
another account remains a separate authorized recovery operation from both the
seed and self-service password change.

The operator supplies the replacement password through a protected/no-echo client
surface. The server does not generate a password and print it into event history.
If temporary passwords are supported, the account must change one at next login;
otherwise the operator and user coordinate the final credential out of band.

**Non-goals.** Email/SMS recovery, identity proofing, recovery codes, and customer-
support workflow are product policy and remain unbuilt. Recovery supplies the
engine's safe operator primitive.

**Tests.** Authorization and quell behavior, protected-channel requirement,
off-thread hashing, target resolution, token/live-session revocation, audit
redaction, unknown target behavior, and both database backends.

## Additional transports and identity methods

Each method uses the shared authentication result and the admission, secret, live
session, and audit contracts applicable to its deployment. Resumable tokens are
not a prerequisite.

**SSH.** Add one `Connection` implementation that loads a persistent server host
key from configured storage and defines rotation; clients verify that host key.
Add PTY size/resize, line/raw mode, and no-echo secret prompting. Decide during its
design whether SSH public keys map directly to accounts or SSH supplies only a
protected channel for engine password auth. Either route converges on the same
`AccountId` binding and verdict. If public keys map to accounts, store normalized
key fingerprints in a dedicated external-identity table and define revocation;
never translate an SSH username directly into authority. Once SSH supplies the
typed prompt and every supported client has a private typed path, remove the
remaining inline password command forms.

**External identity.** What has been called “OAuth login” should be specified as
OpenID Connect authentication. Use authorization-code flow with PKCE and current
OAuth security best practice, then map the validated `(issuer, subject)` pair to an
`AccountId`; email and display name are mutable claims, not stable account keys.
Provider tokens are not MUSCE session tokens and grant no engine capabilities.
This requires an HTTPS redirect/callback surface and is not part of the first WSS
production slice.

SSH and OpenID Connect are independent branches. Neither blocks durability work,
and neither should be built until a concrete client or deployment needs it.
