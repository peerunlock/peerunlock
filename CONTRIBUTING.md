# Contributing

Keep changes small, focused and auditable. Follow [ROADMAP.md](ROADMAP.md) and
the agreed MVP scope; discuss changes to that scope explicitly. Follow the
security requirements in [AGENTS.md](AGENTS.md), the
[threat model](docs/THREAT-MODEL.md) and [protocol](docs/PROTOCOL.md).
Preserve local console recovery when remote unlocking or its dependencies fail.
Never use real unlocking credentials or encrypted root devices in tests.

## Development validation

From the repository root, use the available Rust environment (`nix develop`
where available) and run the checks relevant to the change:

```sh
cargo build --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
git diff --check
```

Agents run these checks inside their available environment. Report the checks
actually executed, their results, unavailable tools and outstanding validation.
Do not claim network, initrd or encrypted-device coverage without exercising it
in the appropriate environment; privileged unlock tests belong in isolated VMs.

For dependency-advisory review, run `cargo audit` against the workspace
`Cargo.lock` with current RustSec data. Inspect target-specific exposure with
`cargo tree --locked --target all -i <crate>` and the native target tree.
Record informational advisories separately from vulnerabilities. A failed
database fetch or missing scanner leaves the audit pending.

## Maintainer qualification

The human maintainer owns authoritative qualification by running
`nix flake check` outside the agent sandbox. It checks package compilation,
workspace tests, formatting and Clippy using the root flake's pinned tools and
locked dependencies. On Linux it also checks the exported initrd module and images and runs the two-machine connectivity, LUKS2 unlock, systemd password-cache and installed encrypted-boot checks.
Cargo checks and CI provide development feedback. The runtime unlock checks use secondary disks. The encrypted-boot check uses a separately installed EFI guest.

On a native Linux Nix builder with KVM available to the build user
(`/dev/kvm` and the `kvm` Nix system feature), run:

```sh
nix build .#peerunlock
nix build .#peerunlockd
nix build -L ".#checks.$(uname -m)-linux.initrd-module"
nix build -L ".#checks.$(uname -m)-linux.connectivity"
nix build -L ".#checks.$(uname -m)-linux.unlock"
nix build -L ".#checks.$(uname -m)-linux.unlock-cache"
nix build -L ".#checks.$(uname -m)-linux.encrypted-boot"
nix flake check -L
```

The initrd-module check evaluates positive and negative configurations, runs the pinned cryptsetup generator on the generated crypttab and inspects a built initrd. It uses only public IDs and a runtime filename. The [integration review](review/04-initrd-integration.md) gives image and package measurement commands. The [installed-boot review](review/05-encrypted-boot.md) describes the separate EFI check, resource requirements, measurements and outstanding gates.

The connectivity check supports x86_64-linux and aarch64-linux. It boots two
QEMU guests on the test VLAN and runs the packaged executables as ordinary
users. The harness exchanges only runtime-generated public IDs. The daemon's
`serve --direct-bind IP:PORT` and the client's `ping`, `status` and `unlock` with `--direct-addr IP:PORT`
use Iroh's Minimal preset for deterministic reachability without public DNS,
discovery or relays. The IP is a routing hint. The expected cryptographic
identity, full handshake, allowlist and protocol limits still apply. Omitting
these options selects the normal N0 preset. The test exercises success by
alias and ID, backend-unavailable status, unlock exiting before input, rejection, selective revocation
after daemon restart and local removal.

Both runtime encrypted-device checks create fresh secondary disks inside isolated guests.
The cache-disabled check covers incorrect input, renewal, stale and revoked clients,
decrypted fixture contents and local-agent recovery. The cache-enabled check requires
one remote interaction to open two shared-passphrase devices through systemd. Record
the systemd version and elapsed submission-to-mapping observations for each path,
including on the slowest supported builder. Qualify the proposed 1-second local
handoff, 60-second observation and 70-second client result budgets.
See the [implementation and qualification record](review/03-local-unlocking.md).

For real-world qualification use the [two-machine procedure](README.md#ping-between-two-machines)
and record the build, network conditions, successful exchange and observed path
in the [milestone review](review/01-authenticated-connectivity.md).

Nix access is intentionally unavailable in the agent jail. Do not bypass that
restriction; report the exact commands the maintainer still needs to run,
including relevant package builds or VM tests. Update `Cargo.lock` when changing
dependencies and change `flake.lock` only intentionally.

Leave commits, pushes and releases to the maintainer unless explicitly authorized.
