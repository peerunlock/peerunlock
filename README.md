# PeerUnlock

Peer-to-peer remote disk unlocking without SSH, VPNs, port forwarding, or dedicated key servers.

**Status: persistent identities only. No networking or remote unlocking is implemented. Do not deploy in an initramfs yet.**

PeerUnlock aims to let an administrator manually unlock a LUKS-encrypted Linux server from a laptop or phone. The initial transport will be Iroh, using authenticated encrypted connections with direct connectivity or relay fallback. Public discovery and relay services are availability dependencies, not key custodians.

## Goals

- Explicit human authorization; no unattended release of disk secrets.
- Pinned peer identities and an administrator-controlled allowlist.
- No shell, forwarding, or arbitrary command execution in early boot.
- CLI first; additional client platforms later.
- NixOS with systemd initrd first; other Linux distributions later.
- Optional discovery mechanisms and self-hosted relays in the future.

## Persistent identities

Create a client identity on your laptop:

```sh
peerunlock init
peerunlock id
```

Create a separate daemon identity on the server:

```sh
sudo peerunlockd init
sudo peerunlockd id
```

`init` prints the public identity for copying and never replaces an existing
identity. Use `id` to display it again later. Pairing, connections and unlocking
are not available yet.

Use `--help` for command options, or see [identity storage and provisioning](docs/IDENTITIES.md)
for default paths, custom identity files and security details.

## Development

With Rust 1.91 or newer (edition 2024) or Nix:

```sh
nix develop
cargo build --locked --workspace
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
git diff --check
```

The human maintainer runs `nix flake check` outside the agent sandbox for
authoritative qualification of package compilation, workspace tests, formatting
and Clippy. The committed `flake.lock` pins the Nix tools and dependencies.
By default, this checks the current system; the flake supports Linux and macOS,
with the daemon included only on Linux.

`nix build .#peerunlock` builds the CLI; on Linux,
`nix build .#peerunlockd` builds the daemon.
See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution and validation policy.

## Layout

- `crates/protocol`: shared wire protocol definitions.
- `crates/core`: shared identity management and command handling; future transport logic.
- `crates/cli`: `peerunlock` command-line client.
- `crates/daemon`: `peerunlockd` early-boot daemon.

The first milestone is a manually authorized unlock of an encrypted NixOS VM from a client on another network. See [threat model](docs/THREAT-MODEL.md) and [protocol proposal](docs/PROTOCOL.md).

## Roadmap

See [ROADMAP.md](ROADMAP.md) for the project's direction,
MVP scope, and development plan.

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE), at your option.

Unless explicitly stated otherwise, contributions intentionally submitted for inclusion are dual licensed under these same terms, without additional terms or conditions.
