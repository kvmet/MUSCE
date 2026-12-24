# Security, Transport, and Operational Hardening

> Status: the local transport and credential hardening tranche is built. Protected
> remote access, hostile-load verifier controls, resumable sessions, operator
> recovery, additional identity methods, and stronger crash durability remain
> conditional work.

These concerns cross crate boundaries, but they do not form one mandatory
program. Local safety, remote deployment, session continuity, account recovery,
and world durability have separate completion gates.

## Built baseline

- Raw TCP and WebSocket use one `Connection` interface. Both listeners default to
  loopback and have explicit configuration.
- The acceptor attaches immutable peer, transport, and protection facts to each
  connection. Presentation `Capabilities` remain separate and cannot assert
  security properties.
- Every login verifies a password; no transport grants authority. A store with no
  superuser needs room for a 32-byte password and `musce_host` info logging
  enabled to [seed an operator](authorization.md#the-operator-seed). Boot logs
  the password once. Loopback raw TCP alone proves nothing, because a web page in a
  local browser can POST command lines to that port. A lost operator password is
  recovered by deleting the `operator` row; the next boot seeds a new one.
- Browser password operations use typed messages, redacted secret wrappers, typed
  replies, and private password inputs. Generic line diagnostics redact the full
  input because local raw TCP still supports migration forms with inline secrets.
- Plain remote connections cannot carry secret operations. Local WebSocket can use
  typed credentials, but cannot submit inline password commands. Inline credential
  commands, `@grant`, and `@revoke` refuse extra words, and a new password is
  non-empty.
- WebSocket handshakes enforce a configured exact Origin allowlist for browser
  requests. Missing Origin can be allowed explicitly for nonbrowser local clients;
  it grants no authority.
- Limits cover TCP lines, WebSocket frames and messages, pending handshakes, live
  connections, handshake time, write time, per-connection output, net-to-sim input,
  sim-to-net output, queued account and cold work, credential size, and incoming
  messages per tick.
- Mailbox overflow or a write timeout closes that connection. A full shared
  output queue stops the sim because silently losing committed narration or replies
  would violate delivery semantics. A per-tick budget of incoming messages keeps
  systems and persistence scheduling live under continuous input.
- Argon2id hashing and verification run off the sim thread. The bounded serial
  account task permits one active password job and rejects excess queued work
  without leaving a session pending. A login veto or cold decoder panic closes
  the affected queue and stops the sim. The worker drains accepted writes
  before propagating the panic.
- Malformed stored password hashes produce operational errors and a generic public
  refusal. The warning for an unparseable WebSocket frame logs the error category
  and position, never the error text, which can quote a value from the frame.
- Listener startup is atomic. Shutdown stops admission, cancels pending
  handshakes, drains queued output, bounds close writes, and releases listeners.
- Sessions end on disconnect. Durable `Controls` and `Focus` survive; account login
  and the `@play` attachment must be established again.
- Transactional delta snapshots capture persisted world mutations. Failed saves
  stop the writer and sim before a later dependent delta can commit. Shutdown
  settles successful pending saves before its final snapshot.

The concrete transport defaults are 16 KiB TCP lines, 1 MiB WebSocket messages,
256 KiB WebSocket frames, 64 pending handshakes, 1024 live connections, 256
outbound messages per connection, 1024 incoming messages, 1024 shared outbound
messages, 128 incoming messages per tick, 64 account operations, 1024 cold
operations, 1024-byte passwords, and 10-second handshake and write deadlines.
Zero limits and channel capacities above Tokio's maximum fail startup.
The username rule (1 to 32 bytes of `a-z`, `0-9`, `_`, `-`) is
fixed by the `Username` type, not configured.

## Next decision: protected remote access

Do not select a TLS dependency or proxy trust model without a deployment. The
first authenticated nonloopback deployment must choose one of these ingress
contracts:

1. Native TLS terminates in `musce_net`, so the WebSocket acceptor can attest
   protection directly.
2. A trusted proxy terminates TLS, and a dedicated adapter promotes connections
   only from configured proxy peers using a reviewed forwarding contract.

Ordinary headers, including `Origin` and `X-Forwarded-Proto`, never promote a
connection to `Protected`. The choice must fail startup on unsafe listener or trust
configuration. See
[transport and authentication](production-hardening-transport-and-auth.md).

Ship hostile-load verifier controls with protected remote password login, not
before and not afterward. That tranche includes bounded account and source state,
failure backoff, generic pre-proof failures, dummy verification for unknown
accounts, explicit password policy and Argon2 parameters, and rehash on successful
login when policy changes. The current local path stays usable while remote
password authentication remains denied.

## Independent conditional work

- **Crash durability:** choose a crash-loss window and success promise, then
  benchmark the current delta saves at that cadence. Build a journal only if those
  measurements fail the requirement.
- **Resumable sessions:** add token lifecycle and storage when a reconnect client
  needs identity continuity.
- **Browser restart continuity:** requires a same-origin HTTPS cookie host or an
  equally reviewed host adapter. Page-memory reconnect is a smaller separate
  feature.
- **Operator recovery:** add operated-account recovery with live session
  invalidation and redacted durable audit. Reseeding the operator by deleting its
  row is built and is not this feature.
- **SSH, Telnet, or OpenID Connect:** require a named client or deployment. Each
  converges on the existing `AccountId` and current authorization.
- **First-message timeout:** add only if deployment policy forbids idle established
  clients.

Recovery does not require resumable tokens. Additional identity methods do not
require every other transport. See
[sessions and identity](production-hardening-sessions-and-identity.md) and
[world durability](production-hardening-durability.md).

## Ownership

- `musce_net`: handshakes, trusted protection facts, framing, Origin policy, and
  socket backpressure.
- `musce_proto`: typed net and host requests and replies, redacted secret fields,
  and generated web bindings.
- `musce_host`: admission, authentication orchestration, live sessions, and any
  resumption or recovery policy. Every identity method resolves current account
  authorization and the app login veto.
- `musce_auth`: password and token domain primitives, without sockets or storage.
- `musce_persistence`: token, audit, or journal storage when selected, with
  equivalent SQLite and Postgres contracts behind the shared store.
- The app: character selection and gameplay policy. Accounts, connections,
  resumption credentials, and world embodiment retain distinct lifetimes.

## Standards inputs

These documents inform the constraints; they do not replace MUSCE's threat model
and tests:

- [RFC 6455](https://www.rfc-editor.org/rfc/rfc6455.html), especially WebSocket
  TLS and Origin handling.
- [NIST SP 800-63B](https://pages.nist.gov/800-63-4/sp800-63b.html), for protected
  password submission, verifier throttling, session secrets, expiration, logout,
  and browser-cookie handling.
- [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106.html), for Argon2id parameter
  selection.
- [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html)
  and [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html), for future external
  authentication.
- [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252.html), if a native client later
  starts external authentication.
