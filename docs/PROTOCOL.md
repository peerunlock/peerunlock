# Protocol proposal (not implemented)

This document defines the intended protocol behavior, not a stable wire format.
See [USER-FLOWS.md](USER-FLOWS.md), [THREAT-MODEL.md](THREAT-MODEL.md) and
[ROADMAP.md](../ROADMAP.md) for the user experience, security requirements and
implementation scope.

## Transport and trust

- Initial transport: Iroh authenticated QUIC streams. Proposed ALPN:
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

## Scope and framing

Version 1 supports one explicitly configured local LUKS unlock target. The
client cannot choose arbitrary devices, paths or commands. There is no remote
shell, forwarding, file transfer or persistent storage of unlocking secrets.

Use length-prefixed CBOR with strict frame and field limits. The exact prefix
representation, message schema, numeric limits and encoding rules must be
specified before implementing the corresponding messages. Reject oversized
frames before allocating their payload buffers. Reject malformed or unsupported
messages safely; never interpret them as unlock requests.

The ALPN identifies the protocol version. Incompatible wire changes require a
new version rather than silent reinterpretation or downgrade. The first
experimental version is not yet a compatibility guarantee.

## Proposed messages

| Message | Direction | Purpose |
| --- | --- | --- |
| `Ping` | Client to server | Test authenticated connectivity without disk access. |
| `Pong` | Server to client | Confirm that an authorized peer can exchange messages. |
| `StatusRequest` | Client to server | Query current unlock state. |
| `StatusResponse` | Server to client | Report whether an unlock is pending and, if so, identify that request. |
| `UnlockRequest` | Client to server | Submit a passphrase for a specific pending request. |
| `UnlockResult` | Server to client | Report the verified outcome of that attempt. |

These are logical message types, not final CBOR field names or discriminants.
The first networking milestone needs only authenticated ping/pong. It must not
accept passphrases or require root privileges.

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
