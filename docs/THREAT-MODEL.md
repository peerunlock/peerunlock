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
