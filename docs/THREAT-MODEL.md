# Threat model (draft)

Only unlock when you expect the server to be waiting. A copied server
identity can solicit your passphrase, even over an authenticated connection.
Protect every boot copy. [Rotate exposed credentials](guides/MANAGING-IDENTITIES.md#revoke-or-replace-an-identity)
and keep independent local recovery available. If delivery is uncertain,
[inspect the server before retrying](guides/TROUBLESHOOTING.md).

## Assets and trust

Disk secrets, enrolled client identities, boot integrity and the authorized device list are security-sensitive. The network, address discovery and relays are untrusted for confidentiality and integrity. They may deny service or observe connection metadata. Pin the remote endpoint identity before sending any secret and check the client identity against the server allowlist before handling requests.

The qualified production-network workflow depends on public Iroh discovery and relay availability. A relay carries traffic encrypted end to end between authenticated peers. A discovery or relay outage can prevent remote unlock even when both identities and the local password request are valid. The maintainer verified independent console recovery on both installed lab configurations. [Production-network qualification](../review/06-production-network.md)

An observer can record an encrypted unlock today and attempt to recover the
passphrase later. PeerUnlock requires hybrid `X25519MLKEM768` key establishment
end to end, including through a relay that negotiates a classical group on its
outer TLS connection. Under the assumptions of TLS and the hybrid construction,
recorded sessions remain protected against future passive decryption if at least
one of X25519 and ML-KEM-768 continues to protect the shared secret. Endpoint
authentication still relies on classical Ed25519 signatures. An active attacker
able to forge them could impersonate a pinned peer. [Transport contract](PROTOCOL.md#transport-and-trust) · [Security analysis](../review/26-hybrid-key-establishment.md#security-objective)

The unencrypted boot environment may expose the server's private identity to physical attackers. Possession of this identity is sufficient to impersonate the server and potentially obtain disk-unlocking secrets from an enrolled client.

Public peer discovery may make impersonation easier to exploit than address-based remote unlocking. An attacker possessing the server's private identity may be able to advertise a replacement endpoint without separately redirecting the client's network connection.

Secure Boot authenticates components covered by the configured trust chain. On the qualified NixOS 26.11 host with Limine Secure Boot, systemd encrypted the server seed and supplicant configuration with TPM2 + PCR 7. A copy of the resulting boot media alone yields only ciphertext for those credentials. Encrypting a previously exposed secret cannot revoke a plaintext copy. Rotate any exposed server seed and re-enroll its verified replacement on clients. Replace an exposed Wi-Fi credential and revoke the old one on the network. [Qualified deployment](../review/38-tpm-runtime-credentials.md#maintainer-confirmed-deployment)

PCR 7 measures Secure Boot policy and signing authorities. Different signed kernels, initrds and older generations can share its value. Privileged software with access to the original TPM and blob can recover the plaintext whenever that value matches, including after switch-root. The service credential directory limits the lifetime of systemd’s plaintext copy. Exact-image binding and initrd-only TPM release would require additional policy. The LUKS passphrase remains under operator control. [Policy analysis](../review/38-tpm-runtime-credentials.md#which-boot-does-the-tpm-authorize)

Peer authentication does not prove physical location, boot integrity or possession of the original hardware. Do not approve unexpected unlocks. Remote attestation is out of scope for the MVP.

## Client devices

Protect the [desktop identity and enrollment files](IDENTITIES.md). A copied
client identity can authenticate to servers that still allow it. Opening a
locked volume also requires a valid disk secret. The CLI takes interactive
input and keeps no persistent passphrase cache.

The [Android app](https://github.com/peerunlock/peerunlock-android#security)
encrypts the client identity using Android Keystore. On eligible devices,
users can also save an encrypted disk passphrase protected by a hardware-backed
key. Saving and each biometric unlock require authentication. Any eligible
biometric enrolled on the device can authorize use. Ciphertext length can
reveal approximate passphrase length. A hostile keyboard, compromised app
or operating system can expose plaintext. Keep independent recovery credentials
even if biometric unlocking works. Losing the phone or its keys can prevent
access to the saved passphrase.

## Listener exposure

A predictable UDP port makes a reachable initrd easier to locate and target. The client still authenticates its expected server, and the daemon checks the authenticated client against its allowlist before granting application stream credit. SEC-002's transport resource-exhaustion risk and the 64 MiB containment and restart policy still apply.

Binding a specific local IP selects a destination address for incoming UDP. An OS can deliver packets addressed to that IP through another NIC. Physical-interface binding, filtering ingress with OS firewall rules and selecting outbound routes are separate controls. Administrators manage those controls. Restricting direct listeners leaves DNS, HTTPS and relay TCP connections subject to the host's routing policy.

In the default mode, the signed public record associates the endpoint identity with relay URLs. The publisher's default filter omits direct IP candidates. Providers can observe source addresses, identifiers and timing. Transport peers can receive direct connection candidates. With `directOnly = true`, peers with a reachable UDP route can still exchange QUIC packets and path probes across a LAN, VPN or the public internet and observe addressing metadata. Egress filtering, interface restrictions and anonymity require separate controls. [Pinned transport findings](../review/22-network-listeners.md)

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
- Require explicit approval for each unlock. Never supply passphrases in
  arguments or environment variables or log them. Keep persistent passphrase
  storage out of the CLI, shared native client and daemon. The Android app
  owns its optional biometric storage separately.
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

Plaintext server identities on unencrypted boot media remain vulnerable to physical extraction.
Hardware-backed identity protection is recommended for deployments where
physical access and identity cloning are concerns. Secure Boot and measured
boot policies are complementary protections.

PeerUnlock must not represent successful peer authentication as proof of
hardware authenticity, boot integrity or physical location.

## Resource availability

Iroh 1.7.0 uses keyed hashing for endpoint maps. Address translations influenced
by reachable peers can still outlive their connections. The NixOS
initrd module requests a 64 MiB service memory ceiling, zero service swap,
cgroup OOM group killing and rate-limited abnormal-failure restart. The
maintainer's Stage B gate verified enforcement at 64 MiB in the service cgroup
on both installed profiles. After the OOM and restart, independent console
recovery succeeded with about 56 MiB of synthetic charges in the active
daemon's cgroup and another 8 MiB in the control fixture. Four ordinary
production-network boots stayed below the ceiling through service stop.
An adversary able to reach the endpoint can still deny remote unlocking through
repeated service failures. The maintainer accepted this residual SEC-002 risk
for experimental v0.1.0. CPU, bandwidth, shared kernel resources and
infrastructure outages can also deny service. [Stage B qualification](../review/10-sec-002-containment.md)

For SEC-003, an accepted HTTPS provider or its redirect destination can return
an oversized discovery response. The client buffers it before signed-packet
validation, in a process outside the daemon's cgroup. The maintainer
accepts this client availability risk for experimental v0.1.0. Both DNS and
HTTPS/Pkarr discovery remain enabled, with correction deferred upstream.
Reassess on dependency or lookup-role changes. [Discovery disposition](../review/10-sec-002-containment.md#upstream-and-sec-003)

## Non-goals

Protection against compromised running hosts, sophisticated physical attacks, denial of service, stolen client credentials or malicious firmware is not guaranteed. No custom cryptography or general-purpose remote management.

## Secret submission

The client retains the out-of-band pin across two independently authenticated
connections. It closes the status connection before accepting input. Revoking
the client between exchanges denies stream credit on submission. A request ID
is public to authorized peers and confers no authority. One accepted attempt
consumes the ID regardless of the eventual outcome. The server requires
the entire bounded frame and FIN before passing bytes to its local backend.

The CLI requires readable stdin on its foreground controlling terminal.
It reopens stdin's terminal name once for reading and writing without acquiring
a controlling terminal. It checks the filesystem device, inode and foreground
group on both descriptors. Interactive stderr must also match the verified
node and group. Files and pipes can capture diagnostics. The Linux rustix
lookup requires procfs. The one reopened descriptor owns termios, the
target line and prompt, byte input, restoration and the final newline.
The CLI verifies echo suppression before displaying the locally validated
alias or abbreviated authenticated ID and prompting for input.
Noncanonical input avoids canonical line truncation. A direct descriptor
read fills a 64-byte zeroizing scratch buffer. The input loop builds a
preallocated 255-byte zeroizing vector, preserves bytes, rejects overflow and
discards the rest of an overlong entry through Enter. The terminal API does
not allocate a line or a password string. Before restoring echo the guard
explicitly flushes pending driver input, then restores and checks the saved
modes. On Linux, restoring with `TCSAFLUSH` alone can leave previously
written PTY input queued for processing after echo returns. Dropping the guard runs the same
cleanup when SIGINT, SIGTERM or SIGHUP cancels entry. A setup, output
or restoration error aborts submission. Restoration requires a live terminal
and a process that can run cleanup. SIGKILL or terminal failure can prevent it.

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
erasure and terminal restoration. The application does not lock pages.
A malicious or compromised endpoint can retain a secret.

Both executables set the soft and hard core size limits to zero before loading
their identities. On Linux they also select PR_SET_DUMPABLE=0. Linux can pipe a
core to a handler regardless of the size limit. Failure of either protection
aborts startup. Other supported Unix clients set the resource limits only.
The initrd service also sets LimitCORE=0. Abrupt process death can
still bypass application cleanup.

Installation-time provisioning trusts the installation root, kernel, mounts and administrator. The appender validates one pinned regular file before writing identity bytes to boot media. The administrator must keep trusted writers from modifying the source concurrently and verify the public ID out of band. Retained historical appenders require migration before any bootloader update. A server seed appended outside the store remains extractable from a plaintext initrd. Older boot entries can expose a previous seed or authorize revoked clients. Signed boot workflows need an external stage-1 credential source compatible with their trust policy. [Initrd provisioning and revocation](NIXOS.md)

## Local systemd handoff

The daemon trusts root, the kernel, udev, the configured systemd-cryptsetup
binary and administrator-controlled path ancestry and namespaces. It checks
ownership, file type, modes, exact request identity, process incarnation,
attach arguments and the requester's open request and response socket.
Holding pinned descriptors prevents path replacement from redirecting a send.
Systemd and the console remain independent. Neither the final scan nor the
observed dm mapping is an atomic transaction with those processes. A local
agent can win, a process can exit or a device can close just after observation.
The protocol reports only verified state and preserves a per-boot consumed
request history across disconnection and daemon restart. A bounded append-only file in trusted /run prevents torn overwrites or revival of an earlier handoff. Local actors can deny
service by exhausting scan limits. See [backend assumptions and bounds](SYSTEMD.md).

One authorized submission can occupy the transaction from retirement through observation,
including after a disconnect, for the bounded local handoff and observation budgets.
Other peers share the 32-worker admission limit and can still ping and query status.
A competing eligible submission fails immediately without retirement or queued plaintext.
An abort releases the permit. The durable per-boot history still excludes the publication.

The validated network frame lends a slice to local acceptance. NUL-containing
input fails before local encoding. For a supported passphrase, one bounded
zeroizing allocation holds the positive prefix, exact bytes and NUL terminator through a single
nonblocking send. The response buffer and receive owner drop before result
observation, including on error. No plaintext enters the marker, diagnostics
or a daemon cache. Systemd may temporarily cache an agent-supplied
passphrase in its kernel keyring according to local password-cache policy.
That extends exposure and can let other locally configured volumes reuse it.
PeerUnlock cannot erase copies in systemd, cryptsetup, transport or kernel
memory. [Systemd cache behavior](SYSTEMD.md#cache-policy)
