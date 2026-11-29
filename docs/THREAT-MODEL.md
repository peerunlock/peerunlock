# Threat model (draft)

## Assets and trust

Disk secrets, enrolled client identities, boot integrity and the authorized device list are security-sensitive. The network, address discovery and relays are untrusted for confidentiality and integrity. They may deny service or observe connection metadata. Pin the remote endpoint identity before sending any secret and check the client identity against the server allowlist before handling requests.

The unencrypted boot environment may expose the server's private identity to physical attackers. Possession of this identity is sufficient to impersonate the server and potentially obtain disk-unlocking secrets from an enrolled client.

Public peer discovery may make impersonation easier to exploit than address-based remote unlocking. An attacker possessing the server's private identity may be able to advertise a replacement endpoint without separately redirecting the client's network connection.

Secure Boot verifies only the components covered by the configured trust chain; it does not provide confidentiality. Production deployments should protect server identities using hardware-backed credential storage and an appropriate measured boot policy.

Peer authentication does not prove physical location, boot integrity or possession of the original hardware. Do not approve unexpected unlocks. Remote attestation is out of scope for the MVP.

## Requirements

- Never place a disk secret or client private key in the initramfs or Nix store.
- Use a dedicated server identity for PeerUnlock. Do not reuse private keys
  belonging to other services.
- Never place plaintext server private identities in the Nix store.
- Support externally managed server identity credentials, allowing
  hardware-backed protection without requiring automatic disk decryption.
- Fail closed if the configured server identity cannot be loaded. Never silently
  generate a replacement identity or fall back to an unprotected identity.
- Clearly document the impersonation risks of unprotected file-based server
  identities. Hardware-backed credential provisioning and remote attestation
  are not MVP requirements.
- Interactive secret input only; no arguments, environment variables, logging or persistent caching.
- Minimize secret copies and lifetime; use audited secret-handling libraries when implementing.
- Reject unauthorized peers before reading application requests; bound connections, message sizes and attempts.
- No arbitrary commands or user-selected device paths; use a configured local unlock target.
- Confirm actual unlock success, not merely password-agent delivery; distinguish disconnects from success.
- Preserve local console unlock; stop the daemon after unlock and before switching root.
- Protect client identities with restrictive permissions and document revocation and rotation.

## Security baseline

The initial implementation targets security properties comparable to conventional
public-key-authenticated SSH-based initramfs unlocking, with a dedicated,
narrowly scoped application protocol and no remote shell.

This is a design objective, not a claim of equivalent implementation maturity
or independently verified security.

File-based server identities remain vulnerable to physical extraction.
Hardware-backed identity protection is recommended for deployments where
physical access and identity cloning are concerns. Secure Boot and measured
boot policies are complementary protections.

PeerUnlock must not represent successful peer authentication as proof of
hardware authenticity, boot integrity or physical location.

## Non-goals

Protection against compromised running hosts, sophisticated physical attacks, denial of service, stolen client credentials or malicious firmware is not guaranteed. No custom cryptography or general-purpose remote management.

## Secret submission in Milestone 2.2

The client retains the out-of-band pin across two independently authenticated
connections. It closes the status connection before accepting input. Revoking
the client between exchanges denies stream credit on submission. A request ID
is public to authorized peers and confers no authority. One accepted attempt
consumes the ID, even on a confirmed incorrect passphrase. The server requires
the entire bounded frame and FIN before passing bytes to its local backend.

The CLI uses rustix termios on stdin. A file or pipe fails terminal setup.
Noncanonical input avoids canonical line truncation. Echo and input
transformations are disabled before the prompt appears. A direct descriptor
read fills a 64-byte zeroizing scratch buffer. The input loop builds a
preallocated 255-byte zeroizing vector, preserves bytes, rejects overflow and
discards the rest of an overlong entry through Enter. The terminal API does
not allocate a line or a password string. The guard restores saved settings
and flushes queued input on normal exit or cancellation. Its destructor also
runs when an input future is dropped. A restoration error aborts submission.

The encoder copies the passphrase once into a preallocated 282-byte zeroizing
frame and fills the unused slot with zeros. The client drops the input vector
as soon as encoding finishes. It passes the whole frame to QUIC in one
application write and drops the frame before waiting for a response. This
makes the application write size independent of the secret length. QUIC
encrypts the inner length byte, passphrase and padding together. Packet
sizes, timing and other transport metadata may still be observable.

The server checks the outer length before allocating, reads the payload into
one zeroizing allocation and verifies the inner length and all padding. It
lends only the declared secret bytes to local acceptance and drops the frame
before waiting for completion. Malformed frames, rejected submissions, errors and
cancelled futures release their application buffers through the same owners.
The passphrase owner, outgoing frame, received payload and borrowed request
omit Debug, Clone and Copy. Diagnostics use fixed messages. Neither production executable contains a simulated disk.

Zeroization covers the managed buffers and vector capacity on ordinary drop.
Terminal hardware, line disciplines, allocators, compiler temporaries, registers,
QUIC/TLS send, retransmission and receive buffers, kernel memory, swap and crash
dumps can retain data outside this guarantee. Abrupt termination can skip both
erasure and terminal restoration. The application does not lock pages or disable
core dumps. An authenticated malicious or compromised endpoint can retain any
secret it receives. A local console actor can race the future systemd backend.
Milestone 2.3 must verify the live request, mapped device and attempt outcome.
