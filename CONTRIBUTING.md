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
locked dependencies. On Linux it also runs the two-machine connectivity check.
Cargo checks and CI provide development feedback. Nix checks do not establish remote-unlock or boot behavior.

On a native Linux Nix builder with KVM available to the build user
(`/dev/kvm` and the `kvm` Nix system feature), run:

```sh
nix build .#peerunlock
nix build .#peerunlockd
nix build -L ".#checks.$(uname -m)-linux.connectivity"
nix flake check -L
```

The standalone check supports x86_64-linux and aarch64-linux. It boots two
QEMU guests on the test VLAN and runs the packaged executables as ordinary
users. The harness exchanges only runtime-generated public IDs. The daemon's
`serve --direct-bind IP:PORT` and the client's `ping`, `status` and `unlock` with `--direct-addr IP:PORT`
use Iroh's Minimal preset for deterministic reachability without public DNS,
discovery or relays. The IP is a routing hint. The expected cryptographic
identity, full handshake, allowlist and protocol limits still apply. Omitting
these options selects the normal N0 preset. The test exercises success by
alias and ID, backend-unavailable status, unlock exiting before input, rejection, selective revocation
after daemon restart and local removal.

For real-world qualification use the [two-machine procedure](README.md#ping-between-two-machines)
and record the build, network conditions, successful exchange and observed path
in the [milestone review](review/01-authenticated-connectivity.md).

Nix access is intentionally unavailable in the agent jail. Do not bypass that
restriction; report the exact commands the maintainer still needs to run,
including relevant package builds or VM tests. Update `Cargo.lock` when changing
dependencies and change `flake.lock` only intentionally.

Leave commits, pushes and releases to the maintainer unless explicitly authorized.
