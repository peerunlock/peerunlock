# PeerUnlock protocol

Ping/Pong and status queries are implemented. Unlock submission and presence remain proposals.
See [USER-FLOWS.md](USER-FLOWS.md), [THREAT-MODEL.md](THREAT-MODEL.md) and
[ROADMAP.md](../ROADMAP.md) for the user experience, security requirements and
implementation scope.

## Transport and trust

- The transport uses Iroh authenticated QUIC streams with ALPN
  `peerunlock/1`.
- Pairing is an explicit out-of-band exchange of public endpoint identities.
  The client pins the server identity and the server maintains an explicit
  allowlist of client identities. No trust on first use or remote enrollment.
- Discovery supplies reachability, never authority. Direct and relay-backed
  connections have the same authentication and confidentiality requirements.
- The client must authenticate the pinned server identity before sending
  application requests or prompting for a passphrase. The daemon must check the
  authenticated client identity against its allowlist before processing any
  application request, including status and ping.
- Use fully established, authenticated connections for application messages;
  do not process unlock requests as replayable early data (0-RTT).
- Fail closed on identity verification or authorization failure. Never silently
  accept a changed peer identity or substitute a different server.

A valid endpoint identity does not prove hardware authenticity, boot integrity
or physical location. An attacker who copies a server's private identity may
impersonate it, including through public discovery. Server identity protection
and its limitations are described in the threat model. Externally managed
identity credentials are part of the MVP; TPM-specific provisioning and remote
attestation are not protocol requirements for the MVP.

## Implemented frames

One authenticated connection carries one request and its matching response on
one client-initiated bidirectional stream. Each direction contains a four-byte
unsigned big-endian payload length, exactly that many CBOR bytes, then QUIC FIN.
The largest payload is 20 bytes (24 bytes including the prefix). Readers reject
zero and lengths above 20 before reading a payload. They use a fixed buffer.

The following table specifies every accepted encoding. Integers in the schema
column are literal unsigned CBOR integers. Brackets denote a definite-length
CBOR array with fields in the specified order. The example ID has bytes 00
through 0f. All hex vectors include the length prefix.

| Message | Direction | CBOR schema | Complete frame (hex) |
| --- | --- | --- | --- |
| Ping | Client → server | `0` | `00 00 00 01 00` |
| Pong | Server → client | `1` | `00 00 00 01 01` |
| StatusRequest | Client → server | `2` | `00 00 00 01 02` |
| StatusResponse, unavailable | Server → client | `[3, 0]` | `00 00 00 03 82 03 00` |
| StatusResponse, not awaiting | Server → client | `[3, 1]` | `00 00 00 03 82 03 01` |
| StatusResponse, awaiting | Server → client | `[3, 2, id]` | `00 00 00 14 83 03 02 50 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f` |

All fields are required. The only variable field is a definite byte string of
exactly 16 bytes, required only for awaiting. Only the shortest encoding of
each integer and length is accepted. Arrays have at most three fields and a
depth of one. Maps (including duplicate keys), repeated or extra fields, null
placeholders, tags, indefinite lengths, nested arrays and unknown values all
fail decoding. The codec matches the fixed layouts directly and treats ID
bytes as opaque.

Dispatch requires both a valid request and its FIN. Likewise the client accepts
only the matching response followed by FIN. A reset, truncated header or
payload, trailing byte or missing FIN fails the exchange. A second request
requires a fresh connection. A Ping-only daemon can close an admitted stream
on StatusRequest. The client reports the failed exchange without a disk-state
inference or fallback to Ping.

## Admission and deadlines

The CLI supplies the expected server ID for each dial. Both sides await the
authenticated handshake. The server advertises zero incoming stream credit
during the handshake and grants one bidirectional stream after checking the
connection's remote ID against its startup allowlist. Denial closes the
connection with code 1 and an empty reason before granting stream credit.
An invalid or expired admitted exchange closes with code 2 and an empty reason.
Neither closure carries a status frame. Unidirectional streams and
incoming application datagrams are disabled. Connection and stream receive
windows are 1 KiB, sufficient for the largest 24-byte frame. The daemon admits up to 32 handshake or request workers in
total and refuses excess incoming connections. A sustained flood can still
occupy those slots and deny service to authorized peers. Binding and connection
establishment each have a 20-second deadline. Each side has a single
5-second exchange deadline, including stream establishment and FIN. The
daemon waits within this budget for the client to close after receiving its response. SIGINT or
SIGTERM stops admission, cancels workers and closes the endpoint.

A valid Pong confirms that the authenticated server processed the Ping. It
conveys no disk or boot state. Direct and relay paths use the same wire format
and trust checks. Incompatible wire changes require a new ALPN.

## Status and local request lifetime

A response is a snapshot for the single configured local unlock target. An
available source reports either one pending request with an ID, or no pending
request. An unconfigured or failed source reports unavailable and omits the ID.
The normal daemon always reports unavailable in this milestone. None of these
snapshots establishes that a device unlocked or boot completed.

The server assigns an opaque ID when a request becomes current. All authorized
clients see the same ID across connections for that request's lifetime. Status
reads do not generate IDs. Replacement, completion and withdrawal invalidate
the old ID immediately. If the source loses track of continuity, it reports
unavailable and assigns a fresh ID before reporting a pending request again.
Clients must treat all 16 bytes as opaque and scope comparisons to the pinned
server. An ID grants no authority.

Only the test backend currently issues IDs. Fixtures assign a distinct
eight-byte namespace to each simulated daemon lifetime and append an
eight-byte big-endian generation, advancing once per new request. State stays
in memory. Before connecting a real backend, define how it identifies one
specific local request across rescans and concurrent console activity, how it
handles multiple candidates and how it issues fresh IDs across restarts.
Before accepting a submission, revalidate the live request and serialize the
check and handoff against replacement. An earlier status response alone
cannot authorize or validate a later attempt.

The CLI distinguishes a valid unavailable response from a failure to obtain
any response. It reports unauthorized on an authenticated empty-reason denial
while opening the stream. After admission it treats an interrupted stream as
ambiguous, including a legacy daemon closing with code 1. Locally identified
TLS pin-verification failures, unreachable peers, timeouts and invalid or
unsupported responses have separate diagnostics. Other handshake failures
use a generic authenticated-connection diagnostic. No failure establishes
machine or device state.

## Proposed unlock protocol

The remaining sections describe future work. The proposed protocol supports
one configured local LUKS target. The client cannot supply device paths or
commands. Payload limits and CBOR schemas for these operations are undecided.

| Message | Direction | Purpose |
| --- | --- | --- |
| `UnlockRequest` | Client to server | Submit a passphrase for a specific pending request. |
| `UnlockResult` | Server to client | Report the verified outcome of that attempt. |

These are logical message types, not final CBOR field names or discriminants.
A future implementation must specify how submission follows the status exchange
and revalidates the observed ID on an authenticated connection.

## Unlock flow

1. Establish an authenticated connection to the enrolled server and enforce the
   server-side client allowlist.
2. Query the current status. Do not prompt for a passphrase unless the server
   reports an active unlock request for its configured target.
3. Prompt interactively with hidden input, then submit the passphrase associated
   with that pending request over the authenticated connection.
4. The daemon validates that the request is still current, serializes unlock
   attempts and delivers the secret to the local unlocking mechanism.
5. Verify the actual outcome of the local unlock attempt before reporting success.
   The daemon terminates before switching root; the normal local console unlock
   path remains available throughout.

Pending requests need opaque identifiers scoped to the current server boot and
local unlock request. Reject stale or unknown identifiers, duplicate submissions
and requests that are no longer pending. Invalidate request state when the
underlying local request changes or completes. Bind an attempt to the authorized
client and its authenticated connection; a reconnect requires a fresh status
check. The concrete request lifecycle and concurrency mechanism must be defined
alongside the systemd password-agent integration.

Successful delivery to a password agent, disappearance of its request or a
closed connection is not evidence of successful decryption. Verify the actual
configured mapped-device state. If another local or remote attempt unlocks the
device concurrently, do not attribute that success to the submitted passphrase
without evidence. Report the observed state and attempt outcome separately when
necessary. Disk unlock success does not prove that the system finished booting.

## Status, results and failure handling

Distinguish these semantic outcomes when defining the wire schema and client
errors:

- A pending unlock request or no pending request (neither proves boot completion).
- Confirmed successful unlocking or confirmed incorrect passphrase.
- Stale request, competing attempt, invalid request or local integration failure.
- Unauthorized client or server authentication failure, when distinguishable.
- Timeout, unreachable server or unknown outcome after secret submission.

Not all outcomes are server messages: transport failures and unknown results may
be determined locally by the client. Error responses must not expose secrets or
unnecessary local details. Unauthorized peers must not receive unlock status.

Bound connections, concurrent work, frame sizes, request lifetimes, attempts and
network waits. Limits must preserve local recovery; remote traffic must not
permanently lock out local console unlocking.

A confirmed incorrect passphrase may permit a fresh interactive attempt subject
to limits. Never automatically retransmit a passphrase after a timeout,
disconnect or ambiguous response. Cancellation before submission must not
initiate an unlock; cancellation after submission cannot guarantee that the
server stops an in-progress attempt. If the outcome cannot be verified, report
it as unknown.

## Secret handling

Read passphrases interactively, without echo. Define an explicit byte encoding
that preserves the supported passphrase input without silent normalization or
truncation. Do not pass secrets through arguments or environment variables,
persist them, or include them in logs, traces, error messages or debug output.
Minimize secret copies and lifetime, and use established secret-handling
libraries where appropriate. Memory clearing is best-effort, not a guarantee
that all copies are erased.

Do not embed disk secrets or client private keys in the initrd or Nix store.
Server private identity credentials must be provisioned separately from the
Nix store. If the configured identity cannot be loaded, disable remote unlocking
rather than generating a replacement or falling back to an unprotected identity.

## Optional presence (future)

A post-boot presence service is not part of the MVP. A future protocol may
express an authenticated online state without exposing any unlock capability.
Do not infer that an unreachable peer is offline or already unlocked. The
presence identity-sharing design must be reviewed before implementing it.

## Specification and testing before stabilization

Define concrete message schemas, framing, limits, timeouts, request identifiers,
retry rules and error semantics before implementing their corresponding features.
Publish wire-format test vectors before declaring the protocol stable.

Test authenticated ping/pong, unauthorized peers, wrong server identities,
direct and relay connectivity, malformed and oversized frames, stale and
duplicate requests, incorrect passphrases, cancellation, disconnects and local
unlock races. Verify successful and unsuccessful disk unlocking in an encrypted
NixOS VM. Use synthetic credentials and disposable test volumes only.
