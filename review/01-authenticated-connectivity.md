# Authenticated connectivity review

Milestone 1.3 builds on `cca9952ac6175a9c44e910cd27d85543be49c0c6`.
The maintainer reported that `nix flake check` passed after the enrollment
directory ownership fix and subsequently confirmed that the extended
two-guest connectivity check passed with selective revocation.

## Scope and findings

- Enrollment is an offline client operation. Independently verified public
  IDs can be pinned under bounded names, listed, removed and resolved before
  dialing. Identity-file selection and enrollment storage are independent.
- Pin integrity matters because changing a pin redirects authentication.
  The CLI checks directory ancestry, ownership, modes and the full bounded
  table. Writers lock the directory inode across read, validation, file sync,
  atomic replacement and directory sync. Locking the replaced file would
  allow concurrent writers to lock different inodes. Pin changes require
  explicit removal and re-enrollment. The account owner, root and the
  administrator supplying the process root are trusted. A namespace may
  display a different owner for `/`. A regression test covers this case,
  writable roots and foreign-owned descendants.
- A numeric address supplies reachability for the VM fixture. Both modes
  authenticate the expected ID, complete the handshake and authorize the
  client before granting stream credit. The startup allowlist, ALPN, wire
  vectors, timeouts and 32-worker limit apply in both modes.
- Daemon startup reports local binding. The client's path label samples
  Iroh's selected path after a valid Pong. Neither output certifies public
  reachability or the path of earlier frames. Authentication establishes
  possession of the key. Hardware identity and boot state remain unverified.

## Qualification

| Environment | Evidence | Result |
| --- | --- | --- |
| Local Cargo | Formatting, Clippy with warnings denied, locked workspace build and tests, diff whitespace check | Passed in agent environment |
| Local filesystem | Separate CLI processes, offline CRUD, conflicting and concurrent updates, bad records, unsafe modes, symlinks and FIFO | Passed |
| Direct loopback | Authorized alias and ID Ping, rejected unauthorized client and wrong pin at correct socket, daemon restart, reconnect and unpair with disposable identities | Passed using the Cargo-built binaries |
| Selective revocation on loopback | Two independent clients received Pong and a third was denied. After restarting the same server identity with only the first client allowed, the first received Pong and the second was denied | Passed using the Cargo-built binaries |
| Loopback admission | Fill all daemon worker slots with authorized connections, observe QUIC refusal for the excess dial, release slots and obtain a fresh Pong | Passed |
| LAN | Maintainer reported successful Ping/Pong on the baseline commit | Observed by maintainer. Path label unrecorded |
| Cellular network | On the baseline commit the maintainer repeatedly pinged from a client on a cellular connection and observed `Current path: relay` after successful authenticated exchanges | Real-world relay connectivity observed by maintainer |
| Nix client package | Five enrollment tests initially rejected the build sandbox's `/` during ancestor validation | Passed in the maintainer's flake check after the ownership fix |
| Packaged client and daemon on separate NixOS guests | The [VM test](../nix/tests/connectivity.nix) covers alias and explicit-ID Ping, wrong-pin rejection and unpairing. Two authorized clients received Pong and a third was denied. After restart with only the first client authorized, the first received Pong and the removed client was denied | Maintainer reported the extended check passed |
| Cross-network direct path | Successful exchange and observed direct path on separate networks | Pending |

At this milestone a controlled relay fixture remained a separate follow-up. The compatible upstream
`iroh-relay` binary requires its server feature and additional dependencies,
including TLS certificate management. A fixture also needs local relay
configuration on both endpoints and a way to prohibit direct paths. Qualify it
with peer UDP disabled and a verified relay path after Pong.

Subsequently the maintainer sampled a direct authenticated status exchange over cellular, and an agent-run controlled relay fixture returned an authenticated Pong with direct sockets disabled. The direct cellular sample was for status. [Physical direct exchange](23-physical-deployment.md#delayed-unlock-from-an-independent-cellular-connection) · [Controlled relay fixture](25-sec-006-007-transport-remediation.md#local-evidence)

The [maintainer commands](../CONTRIBUTING.md#maintainer-qualification) cover
the package builds, standalone VM check and full flake gate. The [manual procedure](../CONTRIBUTING.md#ping-between-two-machines)
covers direct and relay observations. Disk secrets, encrypted devices and
early boot are outside this milestone.
