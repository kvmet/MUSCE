# Production Hardening: Transport and Password Authentication

> Status: typed local-browser credentials, acceptor-owned security metadata,
> Origin enforcement, the seeded operator password, and resource bounds are built.
> Protected remote login and hostile-load verifier controls are deferred until an
> authenticated nonloopback deployment needs them. See
> [production-hardening.md](production-hardening.md).

## Built local boundary

The WebSocket protocol carries typed login and password-change messages. Secret fields have redacted diagnostics, replies are typed, and the web
client uses private password inputs. Full line input is redacted in diagnostics
because local raw TCP compatibility commands can still contain passwords. Username
and password byte limits apply before account work is queued. Creating an
[operator](authorization.md#the-operator-seed) requires a password limit of
at least 32 bytes and enabled `musce_host` info logging.

Listener binding is atomic and failures propagate before the first tick. Network
shutdown cancels pending handshakes, then allows five seconds total to drain
the shared outbox and close connections. See
[network lifetime](concurrency.md#network-lifetime-and-framing).

Raw TCP lines, WebSocket frames and messages, pending handshakes, live connections,
handshake time, writes, per-connection output, shared input and output queues,
queued account and cold work, and incoming messages per tick have configurable
positive limits. The shared inbox, outbox, account and cold queues and each
connection's mailbox must fit within `tokio::sync::Semaphore::MAX_PERMITS`.
A slow consumer is disconnected on mailbox overflow or write timeout.
Shared output overflow stops the sim rather than hiding lost committed output. The
per-tick budget of incoming messages prevents continuous input from starving
systems. A first-message timeout still depends on a deployment policy that forbids
idle established clients.

Browser WebSocket requests require an exact allowed Origin. Missing Origin is an
explicit policy for nonbrowser clients, not identity or protection. The default
listeners remain loopback-only.

## Remote deployment: trust and threat contracts

**Outcome.** The engine has one explicit definition of a connection allowed to
carry secrets, and the risks being defended are written as executable boundaries.

**Built work.** Connection security metadata is separate from `Capabilities` and
travels through `Connection`, `spawn_serve`, `Input::Connected`, dispatch, and
`Sessions::connect`. The session floor centralizes secret-channel policy. The threat model is:

- an unauthenticated remote client controls all bytes and WebSocket headers it
  sends and may reconnect or parallelize requests;
- a browser page from an unapproved origin may try to open the WebSocket;
- a passive or active network attacker exists on plaintext links;
- the database and normal diagnostics must not contain reusable plaintext
  credentials or session tokens;
- process memory and a fully compromised host remain outside this deployment's
  protection boundary.

Tests prove raw TCP and WebSocket report their fixed state, plaintext remote
connections cannot submit secrets, an HTTP request sent to the raw TCP port
closes the connection before any body line runs, and disallowed browser origins never create a session. A future protected acceptor
may carry typed secrets, but remote release also requires the verifier controls
below.

Keep the current remote-auth denial until protection and verifier controls ship.

## Remote deployment: protected ingress decision

Do not choose native TLS or proxy termination before an actual deployment fixes the
certificate and trust operations. Both are valid if their security fact is created
by the acceptor:

1. Native WSS gives `musce_net` direct knowledge that its TLS handshake succeeded.
2. A trusted proxy adapter accepts protection only from configured proxy peers and
   a reviewed forwarding contract.

Ordinary WebSocket headers never promote a connection to `Protected`. The selected
adapter must fail boot on invalid certificate, key, Origin, listener, or peer-trust
configuration rather than start a weaker subset. Plain WebSocket and raw TCP remain
loopback development listeners by default.

The common ingress resource boundaries are already built:

- bounded WebSocket frames and messages plus raw TCP lines;
- handshake timeout, plus a first-message timeout only if idle-client policy needs it;
- bounded per-connection outbound mailboxes and a disconnect policy for slow consumers;
- a bounded net-to-sim inbox and a per-tick budget of incoming messages;
- a configured WebSocket `Origin` allowlist for browser deployments. Origin is a
  browser cross-site defense, not proof of client identity, because non-browser
  clients can forge it.

If native WSS is selected, use an ephemeral test CA and certificate to prove a
valid handshake, server-name validation, invalid-certificate rejection, and correct
`Protected` metadata. If the proxy adapter is selected, prove only configured proxy
peers can attest protection and untrusted forwarding headers fail closed. The built
common tests cover Origin acceptance and rejection, oversized input closure,
handshake timeout, connection caps, and loopback development use.

**Completion gate.** A remote WebSocket can be confidential and authenticated,
but password auth remains disabled until the verifier controls cover hostile load.

## Remote deployment: password authentication

**Outcome.** The protected WebSocket path can authenticate accounts without using
generic command text as a secret channel or exposing an unbounded verifier.

### Typed secret boundary

Explicit authentication and account-security message types are built in the
in-process and WebSocket vocabularies. Secret fields use a wrapper whose `Debug`
form redacts the value. The web client submits login and password operations through
these shapes, not `ClientMsg::Line`. Replies are typed results and never echo a secret.
The generated TypeScript bindings are committed with the protocol.

Typed passwords are UTF-8 strings whose complete bytes are preserved, including
leading, trailing, and repeated spaces. The current local path applies no Unicode
normalization or semantic character rule. The byte cap is a resource limit, not a
password policy. A production policy must define normalization and character
counting identically for password establishment and verification.

Inline forms such as `@login <username> <password>` are migration scaffolding, not
the final remote API. A terminal transport eventually turns a no-echo credential
prompt into the same typed message. The last transport that needs inline secrets
blocks their removal. Remove them once every supported client has a typed private
input path. They remain loopback-only until then and must never be accepted
remotely.

### Verifier defenses

Put admission ahead of `spawn_blocking`, not merely around the session parser:

- retain the built bounded authentication queue and one-job active bound;
- return a typed generic refusal and clear the connection's pending state when the
  queue is full;
- rate-limit by account key and source address, with a bounded global pressure
  limit and bounded-memory eviction;
- apply increasing delay after failures without sleeping the sim thread;
- use one generic response for failures before credential proof;
- perform a dummy password verification for an unknown account so the cheap miss
  does not reveal account existence by timing;
- reveal disabled-account or app-veto detail only after proving the supplied
  credential, and do not let the app veto bypass engine throttling;
- retain the built username rule and password byte limit before hashing;
- retain the built malformed-hash operational error and generic public refusal.

Successful authentication clears the relevant account failure streak without
erasing source/global abuse state. Limits and backoff are configurable within safe
bounds, use a monotonic clock in memory, and do not become ECS state.

### Password policy

Make Argon2 parameters explicit and benchmark them on the deployment class rather
than relying indefinitely on dependency defaults. PHC strings retain per-hash
parameters; successful login can rehash credentials below the current policy. The
proposed single-factor default is a minimum of 15 Unicode code points, a generous
encoded-byte maximum, NFC normalization, and no composition rules. A deployment
claiming the NIST password-verifier profile must compare complete passwords against
known common, expected, or compromised values; this is a real policy operation, not
an optional seam. Choose the remote policy with its deployment.

**Tests.** Cover protected remote success, plaintext remote refusal, redacted
formatting, generic failure text, dummy-verification behavior, reconnect-resistant
limits, account/source/global limit interaction, bounded queue saturation,
password-policy edges, rehash-on-login, and proof that ticks continue while hashes
run. Tests use reduced argon2 costs where latency itself is not under test.

**Completion gate.** WSS is a production-capable password login path. Raw TCP and
plain WebSocket remain non-secret development transports.
