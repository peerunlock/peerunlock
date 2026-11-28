# Threat model (draft)

## Assets and trust

Disk secrets, enrolled client identities, boot integrity and the authorized device list are security-sensitive. The network, address discovery and relays are untrusted for confidentiality and integrity. They may deny service or observe connection metadata. Pin the remote endpoint identity before sending any secret and check the client identity against the server allowlist before handling requests.

The unencrypted initramfs may expose the server identity to physical attackers. Secure Boot verifies only the components covered by the configured trust chain; it does not encrypt them. A copied or stolen server can still impersonate its identity. Peer authentication does not prove physical location, integrity or possession of the original machine. Do not approve unexpected unlocks. Remote attestation is out of scope for the MVP.

## Requirements

- Never place a disk secret or client private key in the initramfs or Nix store.
- Interactive secret input only; no arguments, environment variables, logging or persistent caching.
- Minimize secret copies and lifetime; use audited secret-handling libraries when implementing.
- Reject unauthorized peers before reading application requests; bound connections, message sizes and attempts.
- No arbitrary commands or user-selected device paths; use a configured local unlock target.
- Confirm actual unlock success, not merely password-agent delivery; distinguish disconnects from success.
- Preserve local console unlock; stop the daemon after unlock and before switching root.
- Protect client identities with restrictive permissions and document revocation and rotation.

## Non-goals

Protection against compromised running hosts, sophisticated physical attacks, denial of service, stolen client credentials or malicious firmware is not guaranteed. No custom cryptography or general-purpose remote management.
