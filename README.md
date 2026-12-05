# PeerUnlock

Peer-to-peer remote disk unlocking without SSH, VPNs, port forwarding, or dedicated key servers.

**New to PeerUnlock?** Follow [Your first remote unlock](docs/guides/QUICKSTART.md) to set up a NixOS server and a Linux or Apple Silicon laptop. The [user guides](docs/guides/README.md) cover installation, identity management and recovery for experimental v0.1.0.

**Development status.** In Milestone 4.1 the maintainer qualified encrypted boot through production Iroh discovery and public relays from an independent client on the lab LAN and a cellular connection. Two independently installed QEMU/KVM guests used stock EFI systemd-boot, an installation-time initrd identity and separate LUKS2 root and swap sharing a passphrase. All four remote boots reached the normal system with encrypted swap active, and local console recovery succeeded on both guests. Both relay-only boots enforced a block on external peer UDP. A later physical deployment demonstrated a direct status connection over cellular and verified disconnected console recovery. [VM qualification](review/06-production-network.md) · [Physical qualification](review/23-physical-deployment.md)

PeerUnlock is experimental. Stage B qualified the 64 MiB initrd service limit, abnormal restart and independent console recovery. SEC-002 is mitigated for experimental v0.1.0. The maintainer accepted the residual risk that a reachable adversary can still deny remote unlocking. [SEC-002 qualification](review/10-sec-002-containment.md)

SEC-001 is closed for the corrected installation-time identity provisioning path with stock systemd-boot. The x86_64 Linux smoke test also booted with a disposable runtime identity delivered by systemd. An actual deployment's external credential producer still needs independent qualification. [SEC-001 qualification](review/08-sec-001-provisioning.md) · [NixOS guide](docs/NIXOS.md#provision-and-enroll) · [Release roadmap](ROADMAP.md#4-first-experimental-release)

PeerUnlock aims to let an administrator manually unlock a LUKS-encrypted Linux server from a laptop or phone. Experimental v0.1.0 requires hybrid `X25519MLKEM768` key establishment on every end-to-end Iroh QUIC/TLS 1.3 connection between client and daemon. This also applies through a public relay, whose outer TLS connection may use a classical group. Endpoint identities use Ed25519. The qualified production-network workflow depends on public discovery and relay availability. [Transport contract](docs/PROTOCOL.md#transport-and-trust) · [Hybrid deployment evidence](review/26-hybrid-key-establishment.md)

The daemon listens on UDP **61212** by default. For a server enrolled as `homeserver`, use `peerunlock unlock homeserver` for internet operation. On a functioning LAN without internet access, use the same server and run `peerunlock unlock homeserver --direct-addr 192.0.2.10:61212`, substituting its stage-1 address. The alias still pins the expected server. Administrators can select the listening addresses and port independently of direct-only mode. [Listener configuration and routed-network examples](docs/NIXOS.md#configure-udp-listeners)

## Goals

- Explicit human authorization; no unattended release of disk secrets.
- Pinned peer identities and an administrator-controlled allowlist.
- No shell, forwarding, or arbitrary command execution in early boot.
- CLI first; additional client platforms later.
- NixOS with systemd initrd first; other Linux distributions later.
- Optional discovery mechanisms and self-hosted relays in the future.

For initrd configuration, private identity provisioning, local recovery and bootloader limitations, see the [NixOS integration guide](docs/NIXOS.md).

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
identity. Use `id` to display it again later. Verify public IDs through a trusted channel before using them.

Use `--help` for command options, or see [identity storage and provisioning](docs/IDENTITIES.md)
for default paths, custom identity files and security details.

## Enroll a server

Independently verify the server's public endpoint ID through a trusted
out-of-band channel, such as its local console. Pin it under a local name:

```sh
read -r server_id  # Paste the verified server public ID
peerunlock pair homeserver "$server_id"
peerunlock list
peerunlock ping homeserver
```

`pair`, `list` and `unpair` work offline without a client private key.
The server independently authorizes your client ID at startup. To change a
pin, verify the new ID, run `peerunlock unpair homeserver`, then pair again.
Pairing the same name and ID twice succeeds. Removing a local pin leaves the
server allowlist intact.

Aliases start with a lowercase ASCII letter and contain up to 32 lowercase
letters, digits or hyphens. `ping`, `status` and `unlock` accept an explicit Iroh ID
(hex or base32) without reading the store. For an alias, these commands look up
the pinned ID locally. Unknown names fail before network setup. `list` prints tab-separated name and public ID in name order.

Pins live in `$XDG_CONFIG_HOME/peerunlock/enrollment/servers.tsv`, falling
back to `$HOME/.config/peerunlock/enrollment/servers.tsv`. Use
`--enrollment-dir DIR` to select an independent store. `--identity-file`
selects only the private key. Multiple client identities use the same pins
unless you explicitly select another store. See the [storage details](docs/IDENTITIES.md#server-enrollment).

## Check unlock status

```sh
peerunlock status homeserver
peerunlock status "$server_id"
peerunlock status
```

The first two commands query one pinned alias or explicitly trusted endpoint ID.
With no target, the client queries every enrollment in alias order, keeping up
to four queries in flight. It prints tab-separated target, status and current
path (`direct`, `relay` or `-` when unavailable). Each dial has a 20-second
deadline and each exchange has a 5-second deadline. With `--direct-addr IP:PORT`, the client uses direct UDP and supplies the same numeric address to each target.

`awaiting unlock` means the authenticated daemon observed a pending local
request. `not awaiting unlock` means its backend observed no submittable request. An unconfigured daemon reports `status unavailable`. Connection failures leave the machine's state unknown.
Status leaves enrollment records untouched and never prompts.

Exit code **0** means every query received a valid status (including
unavailable), or the store was empty. **1** means local setup failed or all
queries failed. **2** indicates command-line syntax rejected by the argument
parser. **3** means some queries received a valid status and others failed.

## Submit an unlock attempt

`peerunlock unlock homeserver` accepts one enrolled name or explicit verified ID
and the optional direct-only route `--direct-addr IP:PORT`. The optional [systemd backend](docs/SYSTEMD.md) requires an explicitly configured local LUKS2 target. Without one the client exits before prompting.

For a pending request the client closes the status connection, prompts on a
terminal with echo disabled, then reauthenticates to the same ID. It sends the
observed request ID and 1–255 passphrase bytes once in a fixed 282-byte frame. A lost result is reported
as unknown. Systemd can report a verified open mapping or a fresh prompt. It cannot identify which agent supplied the winning password. See [input controls and exit codes](docs/USER-FLOWS.md#2-unlocking).

Use a client and daemon from the same revision, including the daemon in the booted initrd. Pre-adoption Ring-based builds cannot establish an accepted application connection with hybrid builds, even though both advertise `peerunlock/1`. Historical development binaries can also interpret the same result bytes differently. [Boot generation compatibility](docs/NIXOS.md)

## Ping between two machines

Run these commands as ordinary users with the binaries on PATH. On the client
and server respectively, create disposable identities and exchange **only the
printed public IDs** through a trusted channel. Keep each shell open.

Client:

```sh
client_dir=$(mktemp -d)
peerunlock --identity-file "$client_dir/key" init
```

Server:

```sh
server_dir=$(mktemp -d)
peerunlockd --identity-file "$server_dir/key" init
read -r client_id   # Paste the verified client public ID
peerunlockd --identity-file "$server_dir/key" serve --authorized-peer "$client_id"
```

Repeat `--authorized-peer CLIENT_ID` for each additional client. Restart the
daemon with the revised list to revoke access. “Local endpoint bound” reports
local readiness. Discovery publication and relay registration can take longer.

Back on the client:

```sh
read -r server_id   # Paste the verified server public ID
peerunlock --enrollment-dir "$client_dir/enrollment" pair homeserver "$server_id"
peerunlock --enrollment-dir "$client_dir/enrollment" list
peerunlock --identity-file "$client_dir/key" --enrollment-dir "$client_dir/enrollment" ping homeserver
peerunlock --identity-file "$client_dir/key" ping "$server_id"
```

For direct-path qualification use separate networks that permit peer UDP.
For relay qualification repeat the same ping from a test network that blocks
peer UDP (IPv4 and IPv6) while permitting DNS and outbound HTTPS to Iroh's
public services. Record the authenticated ID, Pong and reported current path.
The path is Iroh's selection at the instant after the exchange and may change.
Only count a path when its label is observed. Stop the daemon with Ctrl-C.

Iroh's public discovery and relay services can observe metadata or deny
service. Possession of the verified key authenticates the peer. A copied key
can impersonate its owner. See the [protocol](docs/PROTOCOL.md) for limits.

## Development

On Linux, use Rust 1.91 or newer (edition 2024) or the Nix development shell.

```sh
nix develop
cargo build --locked --workspace
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
git diff --check
```

On macOS, add `--exclude peerunlockd` after `--workspace` in the build, test and Clippy commands. Formatting covers the whole workspace on both platforms.

Run `nix run .#qualify -- quick` for routine acceptance. Linux uses KVM to
boot an encrypted root and swap through remote unlock and independent offline
console recovery. Native macOS runs the client package, workspace tests,
formatting and Clippy. Run the comprehensive `nix flake check -L` at milestones,
before release and after material security or integration changes. Linux also checks
the initrd module and image, connectivity, secondary-device unlocking and systemd cache reuse. Two installed
EFI checks exercise encrypted boot and containment on a 2 GiB guest and focused
recovery under pressure on a 4 GiB guest with 1 GiB Argon2id keyslots. The
committed `flake.lock` pins the Nix tools and dependencies.
By default, this checks the current system. The flake targets x86_64 Linux,
aarch64 Linux and Apple Silicon macOS, with the daemon packaged only on Linux. Windows CI is disabled because identity
permissions, safe file opening and daemon signal handling use Unix APIs.

`nix build .#peerunlock` selects the CLI, also the default package.
On x86_64-linux and aarch64-linux, one musl release build produces two
self-contained static executables. `nix build .#peerunlockd` selects the daemon
output. The CLI can be copied to a matching Linux system without its Nix store.
Both Linux binaries embed Iroh and Noq. A transport security update requires
redeploying the rebuilt client and booting a matching rebuilt initrd.
The maintainer used the x86_64 CLI on Linux Mint 22.3 for interactive remote
unlocking. Server deployment still requires a compatible systemd initrd,
cryptsetup and identity provisioning. The first-party NixOS module ships in this repository. The maintainer confirmed comprehensive qualification on published NixOS 26.11. [Baseline record](review/05-encrypted-boot.md#nixpkgs-baselines)
All five experimental executables passed hosted native build and standalone execution checks. A standalone Apple Silicon CLI also unlocked the physical hybrid-enabled server. ARM64 Linux encrypted boot and physical server operation remain unqualified. [Platform qualification matrix](review/28-qualification-closure.md#platform-qualification-matrix) · [Static packaging decision and evidence](review/20-static-linux-linking.md)

ARM64 Linux guests reporting a Neoverse V1, V2 or V3 CPU must expose its SHA3 instructions. Guests that mask SHA3 are outside the supported CPU profile. The bundled AWS-LC can select those instructions during hybrid key establishment and terminate the process. [Upstream dispatch correction](https://github.com/aws/aws-lc/pull/3720)

The root gate runs Cargo tests in its dedicated
`workspace-tests` check.
The [qualification instructions](CONTRIBUTING.md#maintainer-qualification) cover the individual VM checks and KVM requirements. The [milestone review](review/01-authenticated-connectivity.md) records observed paths and outstanding tests.

## Layout

- `crates/protocol`: shared wire protocol definitions.
- `crates/core`: shared identity storage, endpoint setup and stream framing.
- `crates/cli`: `peerunlock` CLI, authenticated dialing, queries and interactive submission.
- `crates/daemon`: `peerunlockd` CLI, connection admission, client authorization and one remote transaction through outcome observation.

The MVP target is a manually authorized unlock of an encrypted NixOS VM from a client on another network. See [threat model](docs/THREAT-MODEL.md) and [protocol](docs/PROTOCOL.md).

## Roadmap

See [ROADMAP.md](ROADMAP.md) for the project's direction,
MVP scope, and development plan.

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE), at your option.

Unless explicitly stated otherwise, contributions intentionally submitted for inclusion are dual licensed under these same terms, without additional terms or conditions.
