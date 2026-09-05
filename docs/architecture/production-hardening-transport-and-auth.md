# Production Hardening: Transport and Password Authentication

> Status: typed local-browser credentials and resource bounds are worthwhile now.
> Protected remote login and its abuse controls are deferred until an authenticated
> non-loopback deployment needs them. See [production-hardening.md](production-hardening.md).

## Current work

Inventory secret inputs and logs, then build typed browser requests, redacted
formatting, typed replies, and private input controls as one slice. This improves
loopback use without requiring TLS. Choose username/password byte limits and bound
queued account work before expensive hashing. Active argon2 work is already serial.

Listener binding is atomic and failures propagate before the sim starts. Network
shutdown drains output, cancels pending handshakes, and closes connections with a
five-second drain deadline. These lifecycle guarantees are built.

Choose an explicit non-loopback plaintext policy, raw TCP line limits, handshake
timeout, bounded outbound mailboxes,
slow-consumer overflow/write-stall behavior, bounded sim admission with tick
fairness, and a browser Origin policy. Preserve lifecycle delivery under pressure.
Tungstenite already bounds frames and messages; tune those bounds as part of the
application budget rather than adding a second framing defense. A first-message
timeout depends on deciding whether idle clients are allowed after handshake.

The contracts below describe the conditional remote slice. Resource controls and
typed credentials can land independently.

## Remote deployment: trust and threat contracts

**Outcome.** The engine has one explicit definition of a connection allowed to
carry secrets, and the risks being defended are written as executable boundaries.

**Work.** Introduce connection security metadata separately from `Capabilities`;
carry it through `Connection`, `spawn_serve`, `Input::Connected`, dispatch, and
`Sessions::connect`; centralize `may_carry_secrets` and loopback-bootstrap policy;
inventory every secret-bearing input and every log site. Record the initial threat
model:

- an unauthenticated remote client controls all bytes and WebSocket headers it
  sends and may reconnect or parallelize requests;
- a browser page from an unapproved origin may try to open the WebSocket;
- a passive or active network attacker exists on plaintext links;
- the database and normal diagnostics must not contain reusable plaintext
  credentials or session tokens;
- process memory and a fully compromised host remain outside this deployment's
  protection boundary.

**Tests.** Every transport reports its fixed security state; client input cannot
change it; plaintext non-loopback connections remain unable to submit secret
operations; protected remote connections are recognized but remote password auth
is not enabled until the remote verifier controls are built; encrypted remote
connections still cannot use the passwordless operator bootstrap.

Keep the current remote-auth denial until protection and verifier controls ship.

## Remote deployment: protected WebSocket ingress

**Decision.** Build native WSS first. It gives `musce_net` direct, trustworthy
knowledge that the TLS handshake succeeded and avoids treating deployment headers
as security assertions. A reverse proxy may terminate TLS later, but only through
a separately configured trusted-ingress adapter with an explicit peer trust rule;
ordinary WebSocket headers will never promote a connection to `Protected`.

**Work.** Add a rustls-backed WebSocket listener with certificate-chain and private
key configuration. Keep plaintext WebSocket and raw TCP as loopback development
listeners by default. Refactor the flat optional addresses into transport listener
configuration; this will make `Config` non-`Copy`, which is acceptable. Fail boot
on an invalid certificate, key, origin policy, or unsafe listener combination
rather than silently starting a weaker subset.

The ingress also establishes resource boundaries before remote credentials are
enabled:

- retain bounded WebSocket frames/messages and add raw TCP line bounds;
- handshake timeout, plus a first-message timeout only if idle-client policy needs it;
- bounded per-connection outbound mailboxes and a documented slow-consumer policy;
- a bounded net-to-sim inbox or per-connection admission budget so one client
  cannot monopolize a tick;
- a configured WebSocket `Origin` allowlist for browser deployments. Origin is a
  browser cross-site defense, not proof of client identity, because non-browser
  clients can forge it.

**Tests.** Use an ephemeral test CA/certificate to prove a valid WSS handshake,
server-name validation, rejection of invalid certificates from the client side,
correct `Protected` metadata, origin acceptance/rejection, oversized-frame and
oversized-line closure, timeout behavior, and continued loopback development use.
Tests bind port zero and never depend on a machine certificate store.

**Completion gate.** A remote WebSocket can be confidential and authenticated,
but password auth remains disabled until the verifier controls cover hostile load.

## Remote deployment: password authentication

**Outcome.** The protected WebSocket path can authenticate accounts without using
generic command text as a secret channel or exposing an unbounded verifier.

### Typed secret boundary

Add explicit authentication/account-security request types to the in-process and
WebSocket vocabularies. Secret fields use a wrapper whose `Debug` and diagnostics
redact the value. The web client submits login and password operations through
these shapes, not `Input::Line`. Replies are typed success/failure results and
never echo a secret. When protocol types change, regenerate the TypeScript bindings
in the same change.

Inline forms such as `@login <username> <password>` are migration scaffolding, not
the final remote API. A terminal transport eventually turns a no-echo credential
prompt into the same typed request. The last transport that needs inline secrets
blocks their removal. Remove them once every supported client has a typed private
input path. They remain loopback-only until then and must never be accepted
remotely.

### Verifier defenses

Put admission ahead of `spawn_blocking`, not merely around the session parser:

- bound the authentication queue; preserve the existing one-job active bound;
- rate-limit by account key and source address, with a bounded global pressure
  limit and bounded-memory eviction;
- apply increasing delay after failures without sleeping the sim thread;
- use one generic response for failures before credential proof;
- perform a dummy password verification for an unknown account so the cheap miss
  does not reveal account existence by timing;
- reveal disabled-account or app-veto detail only after proving the supplied
  credential, and do not let the app veto bypass engine throttling;
- cap username and password input sizes before copying or hashing them;
- retain the built malformed-hash operational error and generic public refusal.

Successful authentication clears the relevant account failure streak without
erasing source/global abuse state. Limits and backoff are configurable within safe
bounds, use a monotonic clock in memory, and do not become ECS state.

### Password policy

Make argon2 parameters explicit and benchmark them on the deployment class rather
than relying indefinitely on dependency defaults. PHC strings retain per-hash
parameters; successful login can rehash credentials below the current policy. The
proposed single-factor default is a minimum of 15 characters, a generous encoded-
byte maximum and an optional compromised-password blocklist seam. The existing
absence of composition rules is retained. Choose the remote policy with its
deployment; choose the byte limits with the current resource-bound work.

**Tests.** Cover protected remote success, plaintext remote refusal, redacted
formatting, generic failure text, dummy-verification behavior, reconnect-resistant
limits, account/source/global limit interaction, bounded queue saturation,
password-policy edges, rehash-on-login, and proof that ticks continue while hashes
run. Tests use reduced argon2 costs where latency itself is not under test.

**Completion gate.** WSS is a production-capable password login path. Raw TCP and
plain WebSocket remain non-secret development transports.
