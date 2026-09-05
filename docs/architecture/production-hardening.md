# Security, Transport, and Operational Hardening

> Status: current guarantees are built. The work and conditional designs below
> remain unbuilt unless explicitly identified as baseline.

These concerns cross crate boundaries, but they do not form one mandatory program.
Local browser improvements and durability work can proceed independently of remote
login, reconnect support, and operator recovery. Subsystem documents define the
current contracts.

## Current baseline

- Raw TCP and WebSocket implement one `Connection` interface and default to
  loopback. Peer address and presentation capabilities reach the sim.
- Password-bearing commands reject non-loopback peers. Passwordless
  `@operator`
  requires an actual loopback peer. Neither transport attests encryption.
- Argon2id hashing and verification run off the sim thread. The serial account
  task already limits active password jobs to one; its queue remains unbounded.
  Each connection permits one in-flight authentication operation.
- Malformed stored password hashes produce operational errors and a generic
  public
  refusal. Password policy has no composition rules.
- Tungstenite already bounds frames and messages. Explicit application
  budgets,
  raw TCP line bounds, and queue/backpressure policy remain work.
- Listener startup is atomic. The host propagates bind failures and owns network
  shutdown, including pending handshakes and live connections.
- Sessions end on disconnect. Durable `Controls`/`Focus` survives; account
  login
  and the `@play` attachment must be established again.
- Transactional delta snapshots capture persisted world mutations. Failed
  saves stop the writer and sim before any later queued delta can commit.
  Shutdown settles successful pending saves before its final snapshot and returns
  an error on any save failure or persistence channel closure.

## Work justified now

1. Inventory secret inputs and logs. Add one typed browser credential slice with
   redacted requests, typed replies, and private input controls.
2. Choose explicit listener exposure and resource budgets. Bound raw TCP lines,
   handshakes, outbound mailboxes,
   authentication admission, and net-to-sim admission. Define slow-consumer and
   tick-fairness behavior while preserving lifecycle delivery. Add browser Origin
   policy and username/password byte limits.
3. Choose a crash-loss window and success promise, then benchmark existing delta
   saves at the required cadence before deciding whether a journal earns its cost.

See [transport and authentication](production-hardening-transport-and-auth.md) and
[world durability](production-hardening-durability.md) for scope and verification.

## Conditional features and their triggers

- **Native WSS and transport security metadata.** First authenticated non-
  loopback deployment; metadata must be attested by the acceptor before remote
  secrets are allowed.
- **Remote verifier defenses.** Ship with that remote login path: throttling,
  generic pre-proof failures, dummy verification, and deployment password
  policy.
- **Trusted proxy adapter.** An actual deployment terminates TLS at a trusted
  proxy.
- **First-message timeout.** A chosen policy forbids idle clients after
  handshake.
- **Resumable sessions.** A reconnect client needs continuity; token lifecycle
  and storage ship together.
- **Browser-restart persistence.** An HTTPS/cookie host can protect persistent
  credentials.
- **Native persistent resumption.** A client has an OS credential store.
- **Operator recovery.** Operated accounts need recovery; typed secret
  handling, live authorization, invalidation, and audit ship together. Revoke
  resumable tokens when present.
- **SSH, Telnet, or OpenID Connect.** A named client or identity-provider
  requirement; each uses the shared account result and applicable admission
  policy.
- **World-delta journal.** Delta-save measurements fail the selected crash-
  window or throughput requirement.

Recovery does not depend on first implementing resumable tokens. Additional
identity methods do not require every other transport. The session and identity
contracts are in [sessions and identity](production-hardening-sessions-and-identity.md).

## Remote trust contract

When protected remote login is needed, keep security facts separate from
presentation `Capabilities`. The configured acceptor creates immutable connection
metadata after its handshake. Carry peer address, protection state, and presentation
capabilities through the connect path to the session floor.

Secret operations require an authenticated protected channel or an actual loopback
peer. Passwordless operator bootstrap remains actual-loopback-only even on an
encrypted connection. `Protected` must mean confidentiality, integrity, and
server authentication established by the acceptor; client headers such as `Origin`
or `X-Forwarded-Proto` cannot assert it.

## Ownership of proposed extensions

- `musce_net`: handshakes, protection attestation, framing, Origin policy, and
  socket backpressure.
- `musce_proto`: typed net/host requests and replies, redacted secret fields,
  and
  generated web bindings.
- `musce_host`: admission, authentication orchestration, live sessions, and
  any
  resumption or recovery policy. Every method resolves the same current account
  authorization and app login veto.
- `musce_auth`: password and token domain primitives, without sockets or
  storage.
- `musce_persistence`: any required token, audit, or journal storage, with
  equivalent
  SQLite and Postgres contracts behind the shared store.
- The app: character selection and gameplay policy. Accounts, connections,
  resumption credentials, and world embodiment retain distinct lifetimes.

Choose certificate operation, exact budgets, password parameters, token lifetimes,
audit retention, and the durable success promise with their respective feature.
They are decisions to resolve before implementation, not silently chosen defaults.

## Standards inputs

These documents inform the security constraints; they do not replace MUSCE's own
threat model and tests:

- [RFC 6455](https://www.rfc-editor.org/rfc/rfc6455.html), especially
  WebSocket
  TLS (`wss`) and `Origin` handling.
- [NIST SP 800-63B](https://pages.nist.gov/800-63-4/sp800-63b.html), for
  protected
  password submission, verifier throttling, session secrets, expiration, logout,
  and browser-cookie handling.
- [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106.html), for Argon2id
  parameter
  selection inputs.
- [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-
  core-1_0.html)
  and [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html), for future external
  authentication and current OAuth security practice.
- [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252.html), if a native client
  later
  initiates external authentication.
