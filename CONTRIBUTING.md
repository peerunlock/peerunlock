# Contributing

Keep changes small, focused and auditable. Follow [ROADMAP.md](ROADMAP.md) and
the agreed MVP scope; discuss changes to that scope explicitly. Follow the
security requirements in [AGENTS.md](AGENTS.md), the
[threat model](docs/THREAT-MODEL.md) and [protocol](docs/PROTOCOL.md).
Preserve local console recovery when remote unlocking or its dependencies fail.
Never use real unlocking credentials or encrypted root devices in tests.

## Development validation

From the repository root, use the available Rust environment (`nix develop`
where available). Linux checks the full workspace.

```sh
cargo build --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
git diff --check
```

On macOS, add `--exclude peerunlockd` after `--workspace` for build, Clippy and tests. This qualifies the CLI, core and protocol crates. Run the same workspace-wide formatting check on both platforms.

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

### Qualify a Nixpkgs baseline

Use the same PeerUnlock checkout and the same suite for each baseline, on a native Linux builder with KVM available to the build user. The installed EFI test requires the `kvm` and `nixos-test` system features. Resolve the source once per run so every command uses the same revision. The override applies for that invocation and leaves the primary `flake.lock` intact.

In Bash, select one revision from the repository root:

```bash
set -euo pipefail
baseline=locked-unstable  # or release-26.11, stable-26.11, current-unstable
case "$baseline" in
  locked-unstable)
    rev=$(jq -er '.nodes as $n | $n[$n[.root].inputs.nixpkgs].locked.rev' flake.lock) ;;
  release-26.11)
    rev=$(nix flake metadata --refresh --json github:NixOS/nixpkgs/release-26.11 | jq -er .revision) ;;
  current-unstable)
    rev=$(curl -fsSL https://channels.nixos.org/nixos-unstable/git-revision) ;;
  stable-26.11)
    # Use after the official release. Keep the immutable release URL with the result.
    release_url=$(curl -fsSL -o /dev/null -w '%{url_effective}' https://channels.nixos.org/nixos-26.11/git-revision)
    printf '%s\n' "$release_url"
    [[ "$release_url" == https://releases.nixos.org/nixos/26.11/nixos-26.11.[0-9]*/git-revision ]]
    rev=$(curl -fsSL "$release_url") ;;
  *) exit 1 ;;
esac
[[ "$rev" =~ ^[0-9a-f]{40}$ ]]
printf '%s %s\n' "$baseline" "$rev"
input=(--no-write-lock-file --override-input nixpkgs "github:NixOS/nixpkgs/$rev")
```

A `release-26.11` run qualifies that branch snapshot. The numbered channel can also publish beta artifacts before release. For published-stable qualification, confirm the official 26.11 release and use its numbered channel's release artifact. Record a separate result even if a candidate and the published channel select the same SHA. Changing the primary input requires both published-stable qualification and explicit maintainer approval. [NixOS releases](https://releases.nixos.org/nixos/26.11/) · [Nix flake input overrides](https://nix.dev/manual/nix/stable/command-ref/new-cli/nix3-flake-check#opt-override-input)

In the same Bash session, run the packages and the complete flake check. On Linux the latter includes formatting, Clippy, workspace tests, `initrd-module`, `connectivity`, `unlock`, `unlock-cache` and `encrypted-boot`.

```bash
nix build "${input[@]}" --no-link -L .#peerunlock .#peerunlockd
nix flake check "${input[@]}" -L
```

To isolate a check or recover guest version output from an already built test, use the same override. For example:

```bash
boot_check=".#checks.$(uname -m)-linux.encrypted-boot"
nix build "${input[@]}" --no-link -L "$boot_check"
nix log "${input[@]}" "$boot_check"
```

For every baseline tested, enter the full Nixpkgs SHA, observed guest NixOS, systemd and systemd-boot versions, and package and flake-check outcomes in the [baseline record](review/05-encrypted-boot.md#nixpkgs-baselines). Include the date, PeerUnlock revision and any local changes, builder architecture, and log or derivation reference. The installed fixture prints `nixos-version`, the running manager's `Version` and the EFI loader product. For a failed or partial run, name the failing check and mark unavailable guest observations as unmeasured. Keep the source revision even when the guest version ends in `-git`.

### What the Linux checks cover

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
