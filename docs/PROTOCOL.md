# PeerUnlock protocol

Ping/Pong, status and request-bound unlock submission are implemented. On Linux the daemon can answer one configured systemd password request. An unconfigured daemon reports unavailable.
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

Relay-backed operation is expected in production. The manual lab qualified production discovery and encrypted boot with external peer UDP blocked. The status path describes the sampled connection. During `unlock` the client closes its status connection before prompting and authenticates a fresh connection for submission. The two paths can differ. Direct production NAT traversal remains unverified. [Production-network qualification](../review/06-production-network.md)

## Implemented frames

One authenticated connection carries one request and its matching response on
one client-initiated bidirectional stream. Each direction contains a four-byte
unsigned big-endian payload length, exactly that many CBOR bytes, then QUIC FIN.
The server accepts payload lengths 1 and 278. The client accepts response
payload lengths 1, 3 and 20. An UnlockRequest is exactly 282 bytes with its
prefix. Both peers check the declared length before allocating or reading
the payload.

The following table specifies every accepted encoding. Integers in the schema
column are literal unsigned CBOR integers. Brackets denote a definite-length
CBOR array with fields in the specified order. The example ID has bytes 00
through 0f. All hex vectors include the length prefix. In the unlock vector,
`00 × 251` denotes exactly 251 consecutive zero bytes.

| Message | Direction | CBOR schema | Complete frame (hex) |
| --- | --- | --- | --- |
| Ping | Client → server | `0` | `00 00 00 01 00` |
| Pong | Server → client | `1` | `00 00 00 01 01` |
| StatusRequest | Client → server | `2` | `00 00 00 01 02` |
| StatusResponse, unavailable | Server → client | `[3, 0]` | `00 00 00 03 82 03 00` |
| StatusResponse, not awaiting | Server → client | `[3, 1]` | `00 00 00 03 82 03 01` |
| StatusResponse, awaiting | Server → client | `[3, 2, id]` | `00 00 00 14 83 03 02 50 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f` |
| UnlockRequest | Client → server | `[4, id, secret_field]` | `00 00 01 16 83 04 50 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 59 01 00 04 64 65 6d 6f` followed by `00 × 251` |
| UnlockResult | Server → client | `[5, code]` | `00 00 00 03 82 05 00` (simulated success) |

The ID is a definite 16-byte string. The secret field is a definite 256-byte
string with the canonical CBOR header `59 01 00`. Its first byte gives the
passphrase length N (1–255). The next N bytes are the exact passphrase,
including any embedded or trailing NUL. The remaining 255 − N bytes must all
be zero. The vector encodes the four disposable bytes of `demo`. A zero
inner length, a nonzero padding byte or any other field size fails validation
before backend acceptance. The earlier, unreleased variable-size submission
encoding is rejected. The public messages from Milestone 2.1 retain their
`peerunlock/1` encodings.

Every field is required in the specified order. Only definite arrays, byte
strings and shortest integer and length encodings are accepted. IDs are present
only in awaiting status and submission. Results contain exactly one code.
Unknown discriminants or codes, wrong direction, noncanonical lengths, maps,
duplicate or extra fields, text strings, tags, nulls and nested values fail.
The decoder recognizes exact schemas and lends only the declared passphrase
bytes to the backend.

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
windows are 1 KiB, sufficient for the largest 282-byte frame. The daemon admits
up to 32 handshake or request workers in total and refuses excess connections.
At most 32 bounded request frames can be in flight. A peer that occupies these
workers can deny service. Local acceptance has one slot and no secret queue.

Endpoint binding and each dial/handshake have 20-second deadlines. Ping and
status retain one 5-second exchange budget. The daemon allows 5 seconds from
stream admission through request FIN. After accepting a submission it allows
a 1-second local scan/submission budget (a single nonblocking send), up to
60 seconds to observe the local result, then 5 seconds to send the result and observe
client closure. On the client the submission stream has 5 seconds to open,
5 seconds to write through FIN and 70 seconds to receive the complete result.
The simulator retains its 2-second deadline. A production observation timeout
produces unknown if a reply can still be sent. Disconnect and timeout have no
cancellation effect on cryptsetup. Both runtime VM checks passed within these deadlines. Timing margin for slower LUKS settings remains unmeasured. SIGINT or
SIGTERM stops daemon admission, cancels workers and closes the endpoint.

A valid Pong confirms that the authenticated server processed the Ping. It
conveys no disk or boot state. Direct and relay paths use the same wire format
and trust checks. Incompatible wire changes require a new ALPN.

## Status and local request lifetime

A response is a snapshot for the single configured local unlock target. An
available source reports either one request eligible for remote submission with
an ID, or no eligible request. An unconfigured or failed source reports
unavailable and omits the ID. A status query also reports unavailable when
it cannot acquire the systemd backend lock for its snapshot.
None of these snapshots establishes that a device unlocked or boot completed.

The server assigns an opaque ID when a request becomes current. All authorized
clients see the same ID across connections for that request's lifetime. Status
rescans reuse the ID while the same local publication remains current. Replacement, completion and
withdrawal invalidate
the old ID immediately. If the source loses track of continuity, it reports
unavailable and assigns a fresh ID before reporting a pending request again.
Clients must treat all 16 bytes as opaque and scope comparisons to the pinned
server. An ID grants no authority.

## Interactive submission

1. Resolve one alias or explicit endpoint ID. Retain this address and the client
   identity for the operation. Authenticate and request status on connection one.
2. Validate the response and FIN, then close connection one. Only an awaiting
   status leads to a prompt. The CLI displays the authenticated peer ID and
   passphrase prompt on the verified input terminal after disabling and checking
   echo. Human entry has no network deadline.
3. Dial the retained ID on connection two. Complete a fresh authenticated
   handshake and obtain separately authorized stream credit. Write the complete
   282-byte padded frame in one application write, then send FIN. There is
   no alias lookup, fallback, reconnect or application-level resend.
4. Accept only an UnlockResult and FIN on this stream. The one request and
   matching response bind the result to the attempt without a result-side ID.

An authorized client may submit directly if it knows the current ID. Status
observation grants neither a reservation nor authorization. A legacy peer may
close on an unsupported message. Once writing starts, an unexpected response,
reset, timeout or lost result leaves the outcome unknown.

## Acceptance, duplicates and results

The simulator validates the ID, consumes its right to submit and marks the
target active under one mutex shared with request lifecycle events. It models
the local handoff there. No secret is held during the subsequent completion
wait. While active, status reports no submittable request and any submission
receives busy. After completion, the consumed ID can never be accepted again.
Neither an additional attempt identifier nor a replay database is needed.

| Code | Meaning | Effect on request |
| --- | --- | --- |
| 0 | Confirmed unlock attributable to this attempt | Complete and remove request. Boot completion is separate. |
| 1 | Backend confirmed incorrect passphrase | Retire the ID. A still-pending request gets a fresh ID for a fresh interactive attempt. |
| 2 | The ID differs from the current eligible request | Leave the current request intact. |
| 3 | No eligible remote unlock request | Reject without local delivery. This includes an already mapped target and a still-visible retired publication. |
| 4 | Local backend temporarily busy | Reject immediately. A status check or outcome observation can hold the same lock as acceptance. |
| 5 | Backend unavailable or a known local operation failure | No success or incorrect-passphrase inference. The simulator invalidates continuity on local failure. |
| 6 | Backend cannot verify this attempt's outcome | Invalidate uncertain state. Preserve a separately observed replacement or withdrawal. |
| 7 | Configured target observed unlocked, cause unverified | Point-in-time mapping observation. CLI exit 0 with unknown cause (previously exit 6). Complete frame `00 00 00 03 82 05 07`. |
| 8 | A fresh, independently validated password request exists | A fresh interaction may submit. Complete frame `00 00 00 03 82 05 08`. |
| 9 | Passphrase representation unsupported by backend | No local handoff or retirement. Complete frame `00 00 00 03 82 05 09`. |

The systemd backend issues a fresh 128-bit ID using Linux getrandom for each newly recognized request and after daemon restart. Randomness failure prevents submission. Its continuity check covers publisher PID/start ticks, request and socket names and inodes, request change time and expiry. Loss of observed continuity invalidates the pending ID. Production codes 7 and 8 report local observations. Systemd cannot establish the causal evidence required for codes 0 and 1. Older decoders reject the new codes as unknown outcomes after submission. The 282-byte secret-bearing frame and every earlier encoding are unchanged.

An interrupted client before writing reports that the passphrase was not
submitted. After writing may have begun, cancellation stops waiting. It cannot
recall bytes or stop a local operation. An explicit code 6 and an interrupted
exchange have distinct diagnostics and both exit unknown. Never automatically
retry. For a new attempt the operator starts a new command, observes current
status and enters a passphrase again. See [CLI exit codes](USER-FLOWS.md#2-unlocking).

One target mutex serializes discovery, ID validation, retirement and the nonblocking datagram send. No synchronous guard or plaintext crosses an observation wait. The backend appends the consumed local request to a bounded, exclusively locked per-boot history before rechecking the exact publication and sending once. Later status, submission and result polls reconcile that marker with independently verified local evidence. During initrd shutdown admission closes first. Accepted work gets a one-second grace period. A dropped result worker relinquishes only its observation. Neither withdrawal nor timeout authorizes another submission to the same local request, even following daemon restart. See the [systemd backend](SYSTEMD.md) for the evidence, recovery conditions and external-process races.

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
