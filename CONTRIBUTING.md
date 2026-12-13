# Contributing

Keep changes small, focused and auditable. Follow the [design principles](docs/PRINCIPLES.md) and
the scope in [ROADMAP.md](ROADMAP.md). Discuss changes to that scope explicitly. Follow the
security requirements in [AGENTS.md](AGENTS.md), the
[threat model](docs/THREAT-MODEL.md) and [protocol](docs/PROTOCOL.md).
Preserve local console recovery when remote unlocking or its dependencies fail.
Never use real unlocking credentials or encrypted root devices in tests.

## Build from source

For published packages, use the [user guides](docs/guides/README.md).
For development, build both peers from **the same application commit**.
A version string or shared ALPN alone cannot establish compatibility.

From a checkout, `nix shell .#peerunlock` provides the development CLI.
For a development server flake, replace `REVISION` in
`inputs.peerunlock.url = "github:peerunlock/peerunlock/REVISION";` with the
full application commit used for the client. Import
`peerunlock.nixosModules.default`. This module builds the daemon with the
host package set by default. To select the application's locked package on
x86_64 Linux, set `boot.initrd.services.peerunlock.package = peerunlock.packages.x86_64-linux.peerunlockd;`.
The host still supplies the [boot environment](docs/SYSTEMD.md#host-compatibility).

[CLI behavior](docs/USER-FLOWS.md) · [Unprivileged connectivity test](#ping-between-two-machines) · [Android native archive](review/40-mobile-client-library.md#build-and-consume-the-archive) · [Release workflow](docs/RELEASING.md) · [Engineering records](review/)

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

On macOS, add `--exclude peerunlockd` after `--workspace` for build, Clippy and tests. These development commands exercise the CLI, core and protocol crates. Run the same workspace-wide formatting check on both platforms.

For qualification script changes, run `bash -n nix/tools/qualify.sh`,
`shellcheck -s bash nix/tools/qualify.sh` (when available), and
`python3 nix/tests/qualify.py`. The Python tests mock Nix, channel responses
and host capability probes in a disposable Git checkout. GNU cpio enables the
smoke enrollment archive test and is supplied by the Linux flake check.

For lab changes, run `python3 -B nix/tests/lab.py`. These offline tests exercise
the lifecycle with temporary files, mocked builds and a local QMP stand-in.
The Linux `qualify` check includes them. On x86_64 Linux the separate
`lab-installer` check evaluates both installer modes from the packaged enrollment
source, runs the packaged lab's help, and checks the ordinary installer's
evaluated service PATH and installed system closure. Each lab ISO build runs
that same tool check against its own enrollment before the ISO can boot.

When updating the lab's Nixpkgs baseline, trace `nixos-install --system` through
`nix-env`, `nixos-enter` and the target's `switch-to-configuration boot`. The
chroot shell inherits PATH for `mount`, `umount` and `rmdir`. The systemd-boot
builder uses target store paths for `findmnt`, `bootctl`, `nix-env` and the
initrd secret appender. The PeerUnlock appender uses the target's absolute Python interpreter and standard library. The lab environment check executes its help through the actual Bootspec path. The stock appender supplies its archive tools and compressor for unrelated secrets.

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

Compare the cumulative changes since the last successful result that covers
the behavior in question. Apply this rule at milestone closure and release
preparation as well as during development. Both qualification levels use the
actual primary input in `flake.lock`. A comprehensive pass satisfies its quick
subset on the same platform and inputs.

| Cumulative change | Qualification |
| --- | --- |
| Documentation, release notes or historical reports | Check facts, commands, links and `git diff --check`. Exercise a newly claimed configuration before extending the support claim. |
| Version only | Compare the parsed Cargo manifest and lock against the previous qualified version. Verify that only the workspace version and local package versions changed. Review the changed licensing input hashes. Tagged CI verifies the new release identity, notices and archive bytes. |
| Release or publication tooling | Exercise the affected mocked preflight, archive or publication tests and workflow checks. Use the successful tag attempt for live publication and public download evidence. |
| Archive layout, licensing or notices only | Review affected grants, target inventories and complete notice texts. Exercise the generator, rejection fixtures, affected native archives and fresh-runner checks. Reuse boot evidence when the installed daemon, host and fixtures retain their behavior. |
| Ordinary production implementation | Run **quick** with `nix run .#qualify -- quick` on the affected native platform. Linux quick covers both packages, formatting, Clippy, workspace and host tests, and two encrypted-root/swap boots for remote unlock and offline console recovery. Darwin quick covers the client, formatting, Clippy and workspace tests. |
| Security-sensitive behavior or integration | Run **comprehensive** with `nix flake check -L` on the locked primary. Triggers include protocol/authentication, secret entry or delivery, daemon admission, transactions and duplicate delivery, retirement, containment/restart, identity provisioning and material changes to comprehensive fixtures. |
| Dependencies, build or runtime | Review the affected graphs, features, suppliers, advisories and notices. A test- or publication-only dependency follows its consumer. A primary Nixpkgs refresh or a material production transport, crypto, runtime, target, compiler, linker, hardening or packaging change requires comprehensive qualification on the affected native platforms within their existing scope. |
| Kernel, systemd/cryptsetup, initrd, bootloader or recovery | Run comprehensive on the native x86_64 KVM host. Include real recipient recognition, both password-cache modes, encrypted root/swap, direct connectivity, ambiguous outcomes, installed generations, restart/pressure and independent console recovery. Qualify published 26.11 separately when its host interfaces, configuration or deployment claim are affected. Exercise installed direct/relay or physical paths when a change calls their evidence into question. |

Where several rows apply, cover all affected behavior. Reuse a recorded pass
for an identical derivation. If bytes differ only through version or source
identity, explain briefly which earlier behavior still applies and use new CI
evidence for the new artifacts. Resolve a gap with the applicable check or
gate. A passing hosted check counts for the work it performs. Linux quick requires KVM for smoke. The six Linux VM checks in the
comprehensive gate run on the native KVM qualification host. [Gate inventory](flake.nix) · [Hosted native selections](tools/ci/build.sh)

For full Linux qualification, use a native x86_64-linux or aarch64-linux builder
with KVM accessible to the Nix build user, the `kvm` and `nixos-test` system
features enabled, and QEMU EFI support for that architecture.

On Linux the shared Crane recipe selects Nixpkgs' static musl target for both
release binaries, workspace tests and Clippy. Build scripts, proc macros and
inspection tools run on the build machine. One Cargo release invocation installs
the CLI and daemon into separate outputs. Each output admits only its own store
reference. The build checks both stripped ELF files for target architecture,
absence of an interpreter and shared libraries, and decodable Cargo audit
metadata. Before stripping, the build requires native AWS-LC definitions and
rejects Ring definitions in each executable. The embedded inventory must include
runtime `aws-lc-rs` and `aws-lc-sys` and exclude runtime `aws-lc-fips-sys`.
Cargo metadata can also record rustls-webpki's inactive optional Ring dependency.
Preserve the inventory as generated. [Provider inspection evidence](review/26-hybrid-key-establishment.md#dependency-packaging-and-advisory-review)

Ordinary symbol tables are permitted. The release build restores one
immutable compiled dependency archive. Workspace tests and Clippy share a
separate development archive. The Linux and Apple Silicon terminal regressions run the installed
release CLI. Direct Cargo commands use the developer's toolchain.

After fixes to musl, the Rust standard library, linked C or assembly, Cargo
dependencies or embedded trust roots, rebuild and redistribute affected Linux
executables and redeploy affected initrds. Track the Nixpkgs and Cargo inputs
alongside the decoded audit inventory. [Package inspection and D6 acceptance](review/20-static-linux-linking.md#d6-maintainer-qualification)

On every supported platform, `workspace-tests` owns Cargo unit, integration
and documentation tests and uses the ordinary test profile. Formatting and Clippy remain separate checks.
The Linux gate also checks the initrd module and images, two-machine connectivity,
LUKS2 unlocking and systemd password caching on secondary disks, and encrypted
boot on both reference RAM and KDF profiles. Its `qualify` check runs the
packaged app's help, compares its list with the exported Linux checks and runs
the offline behavioral tests using mocked Nix commands and channel requests.
Cargo checks and CI provide development feedback.

Include every mandatory deterministic functional, integration or security
regression in the root gate. When adding a named check, make it available in
`qualify` for the applicable baselines so contributors can run it individually
and retrieve its log. Requiring another command outside the gate needs explicit
maintainer approval. [Build and qualification policy](AGENTS.md#validation)

### Hosted native candidates

After the workflow is committed and pushed to the default branch, select **Actions → CI → Run workflow** on the candidate branch, or run the following for `main`.

```sh
gh workflow run ci.yml --ref main
gh run list --workflow ci.yml --event workflow_dispatch --limit 1
```

Follow the run in Actions and confirm the head SHA. The optional CLI equivalent is `gh run watch RUN_ID --exit-status`. PRs and main pushes build x86_64 Linux and Apple Silicon. A dispatch or matching version tag also builds aarch64 Linux, runs the applicable host-side initrd/installer checks and verifies the downloads on three fresh native runners.

On the **successful attempt** of the Actions run, select the archive for the program and host. A branch dispatch uses the unique source prefix from `git rev-parse --short=12 HEAD`. A tag uses its complete name and must equal `v` plus the package version, including any version suffix. Maintainers use `nix run .#release` from the reviewed checkout. Only a new, authorized upstream annotated tag for the exact regular workspace version allows CI to publish the verified draft as the regular latest release. [Maintainer release procedure](docs/RELEASING.md)

The Cargo package version comes from the root workspace manifest. Both executables report that bare version for the verified release build. Clean development builds append `-dev+g` and the first 12 commit hex digits. Dirty builds append `.dirty`. Missing revision metadata gives `-dev+unknown` (or `-dev+unknown.dirty` when dirtiness is known). Ordinary Cargo samples the workspace's Git checkout. Nix supplies its source revision and tracked-source dirty state at evaluation. A plain source archive lacks that history. A branch candidate or dispatch on a tag uses development identification. Keep the full source SHA and checksum receipts alongside the short display string.

| Program | Direct downloads |
| --- | --- |
| CLI | `peerunlock-<identifier>-x86_64-linux-musl.tar.gz`, `peerunlock-<identifier>-aarch64-linux-musl.tar.gz`, `peerunlock-<identifier>-aarch64-darwin.zip` |
| Daemon | `peerunlockd-<identifier>-x86_64-linux-musl.tar.gz`, `peerunlockd-<identifier>-aarch64-linux-musl.tar.gz` |
| Android library | `peerunlock-mobile-<identifier>-android.tar.gz` (arm64-v8a and x86_64) |

Download `SHA256SUMS` beside the archives. With all six in one directory, run `sha256sum -c SHA256SUMS` on Linux or `shasum -a 256 -c SHA256SUMS` on macOS. For a single download, compare its SHA-256 with the row bearing its exact filename. Unpack once with `tar -xzf FILE.tar.gz` or `unzip FILE.zip`. Each desktop or daemon archive contains its executable and a self-contained `LICENSES.txt` at the root. The Android archive contains both ABI libraries, matching Kotlin, `build.json`, `LICENSES.txt` and the NDK notice files. Keep the applicable notices when redistributing.

Each `evidence-<system>-<run>-<attempt>` bundle contains the corresponding build and inspection records. If a candidate job fails, select **Re-run all jobs** or start a new dispatch. A partial rerun that would reuse an earlier producer or verification receipt fails. Direct filenames are stable across attempts, so take the manifest only from a successful checksum job in the matching attempt. [Handoff and qualification limits](review/27-native-nix-ci.md#candidate-handoff-and-remaining-qualification)

For package diagnosis, use `nix build -L .#peerunlock .#peerunlockd` on Linux or `nix build -L .#peerunlock` on Apple Silicon. Run `nix build -L .#candidate-archive` on the matching host for the Nix-assembled bytes under `result/dist/` and the package evidence under `result/evidence/`. For the Android archive run `nix build -L ./mobile` on x86_64 Linux. CI applies the distribution filenames when copying the archives. The Linux `qualify` check includes the offline fixture suite, also runnable with `python3 -B nix/tests/candidate.py`. The maintainer's comprehensive root command is `nix flake check -L`.

### Qualify a Nixpkgs baseline

The root lock pins `nixos-unstable` by revision and content hash. It supplies
Rust, Cargo, native compilers, packaging tools and NixOS integration fixtures.
Deliberate lock updates can adopt a newer Rust toolchain using the existing
package set. Channel movement alone leaves a locked build reproducible.
`Cargo.lock` pins Rust application dependencies independently. The distributed
executables incorporate Rust's standard library and applicable compiler
runtimes. The static Linux executables also incorporate musl.

Published NixOS 26.11 is a separate deployment compatibility baseline.
The build and deployment systems may differ. The module can build the daemon
with the importing host's packages or select an explicitly packaged daemon.
In both cases the host supplies its kernel, systemd password agent infrastructure,
systemd-cryptsetup and libcryptsetup. Qualify the host interfaces and specific
configuration used for early boot. [Server contract](docs/SYSTEMD.md#host-compatibility) · [Module and package selection](docs/guides/NIXOS.md#import-the-module)

Track the cryptsetup 2.8.9 LUKS2 corrections or equivalent backports through
publication on both unstable and 26.11. For deployment and qualification of a
corrected boot, check the initrd helper and its linked libcryptsetup at the
selected host revision. A deliberate project lock refresh and an operator's
host OS upgrade are independent maintenance decisions. [Channel and backport evidence](review/35-nixpkgs-baseline-assessment.md#2-security-and-compatibility-implications)

The `qualify` app also supports selecting another
baseline, reproducing an exact revision, isolating a check or retrieving its log.
Run it from the checkout under test on the native builder. These
commands work in Fish and Bash.

```sh
nix build --no-write-lock-file --no-link -L .#qualify
nix run .#qualify -- --help
nix run .#qualify -- list
nix run .#qualify -- run release-26.11
nix run .#qualify -- run stable-26.11 --confirm-release
```

`qualify run` invokes the full local `nix flake check -L`, including the applicable production
package checks, with one resolved Nixpkgs SHA and `--no-write-lock-file`. Both
installed checks run through that gate for `locked-unstable` and for a verified
published release selected with `stable-26.11 --confirm-release`.
Keep the checkout fixed during qualification. Git flakes include tracked files
and their local edits.

| Baseline argument | Source |
| --- | --- |
| `locked-unstable` | The current checkout’s `flake.lock` |
| `release-26.11` | A fresh snapshot of the candidate branch |
| `current-unstable` | The current `nixos-unstable` channel revision |
| `stable-26.11 --confirm-release` | The numbered channel’s validated release artifact |
| Full 40-character lowercase Git SHA | The exact Nixpkgs revision from a previous run |

The numbered channel can serve beta artifacts. Verify the official NixOS 26.11
release announcement before using `--confirm-release`. Retain the artifact URL
and record candidate and published stable runs separately even if their SHAs match.
For a primary lock refresh, run comprehensive on the new locked input. Select
the secondary gate when the cumulative changes affect its host interfaces or
compatibility claims. [NixOS 26.11 release announcement](https://nixos.org/blog/announcements/2026/nixos-2611/)

To reproduce a run, restore its PeerUnlock commit and local edits, then use
the recorded Nixpkgs SHA. `check` isolates one check and `log` retrieves its
existing log. For the recorded locked baseline:

```sh
nix run .#qualify -- check encrypted-boot 78cc855faf4382e44b781c23bf9f456b924ef0e2
nix run .#qualify -- log encrypted-boot 78cc855faf4382e44b781c23bf9f456b924ef0e2
nix run .#qualify -- run 78cc855faf4382e44b781c23bf9f456b924ef0e2
```

For a checkout predating the app, run `nix build .#qualify` in a newer
checkout, then invoke its `result/bin/qualify` by absolute path from the older one.

For a new host compatibility result, record the PeerUnlock and Nixpkgs
revisions, tested architecture and boot configuration, and the outcome. Record
the observed guest kernel, systemd, systemd-boot and initrd libcryptsetup
version or backport when relevant. Identify local edits or incomplete coverage
where they affect interpretation. An existing log, derivation or CI attempt
can supply the details. [Baseline record](review/05-encrypted-boot.md#nixpkgs-baselines)

### What the Linux checks cover

Run `python3 -B nix/tests/provisioning.py` for the unprivileged single-file and archive regression tests. The Linux `initrd-module` check includes them. The `encrypted-boot` check exercises root-owned source validation, actual installation, publication failures and recovery across two retained generations. [SEC-001 qualification](review/08-sec-001-provisioning.md)

The initrd-module check evaluates positive and negative configurations, runs the pinned cryptsetup generator on the generated crypttab and inspects a built initrd. The image fixtures use public IDs and filenames. The unprivileged helper tests generate disposable data during the check. The [integration review](review/04-initrd-integration.md) gives image and package measurement commands. The [installed-boot review](review/05-encrypted-boot.md) describes the separate EFI check, resource requirements, measurements and outstanding gates.

The connectivity check supports x86_64-linux and aarch64-linux. It boots two
QEMU guests on the test VLAN and runs the packaged executables as ordinary
users. The harness exchanges only runtime-generated public IDs. The server uses N0 and the
default UDP port with IPv6 sockets disabled for its service, first with a specific address and
then with the default wildcard configuration. The client's `--direct-addr IP:PORT`
uses Minimal and authenticates its expected ID over the isolated VLAN.
The smoke uses an N0 initrd on that LAN for remote unlock and a separate
disconnected boot for console recovery. Installed and runtime encrypted-device
fixtures explicitly select direct-only service. The test exercises success by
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

For real-world qualification use the [two-machine procedure](#ping-between-two-machines)
and record the build, network conditions, successful exchange and observed path
in the [milestone review](review/01-authenticated-connectivity.md).

Record hardware, public-network and cellular qualification separately when it
requires an operator. When requalifying these paths, run the applicable LAN,
cellular or relay-backed encrypted-boot procedure on a KVM qualification host and retain the client result and
independent console evidence. [Encrypted maintainer lab](docs/LAB.md)

Nix access is intentionally unavailable in the agent jail. Respect that
restriction and report the exact commands the maintainer still needs to run.
Identify individual package builds or VM checks for diagnosis. Update
`Cargo.lock` when changing dependencies and change `flake.lock` only intentionally.

Leave commits, pushes and releases to the maintainer unless explicitly authorized.

### Ping between two machines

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

### Collect initrd resource evidence

Two Linux check outputs contain the installed-boot evidence. `encrypted-boot` shares its
2 GiB installation across actual daemon cgroup OOM, abnormal restart, start-rate
limiting, console recovery and pending-restart cutoff checks. It uses 32 MiB
Argon2id keyslots. `initrd-recovery-reserve` uses the same fixture for one focused
4 GiB pressure boot with 1 GiB Argon2id on both volumes. In each pressure boot
the sibling fixture records the victim's cgroup counters and systemd main-process
exit status. The restarted daemon's own stop hook supplies its final counters.
Use `nix path-info` to locate both outputs after the gate succeeds. [Evidence paths and diagnostic commands](review/10-sec-002-containment.md#validation-and-maintainer-handoff)

For optional repeated measurements, run `nix run .#qualify -- measure locked-unstable`
on a native Linux KVM host with a short, disk-backed `TMPDIR` and KVM access for
the invoking user. The driver executes fresh installed boots and prints a unique
evidence directory. For local cgroup-reader and enforcement-evidence regressions,
run `python3 -B nix/tests/resource-evidence.py`.

### Maintaining the archive notices

The archive derivation resolves the frozen production Cargo tree for its target. Both Linux programs share the same third-party selections on their respective architectures. The package catalog includes the normal proc-macro branch to cover generated implementations. Identified host-only manifest parsers and name-conversion tools contribute no target implementation. A second tree without proc macros checks those exclusions. Build-only tools, test fixtures, the optional Ring provider and host-supplied system libraries are outside that catalog. Native and standard-library sources have a separate inventory. [Crate selections](nix/licenses/crates.txt) · [Runtime selections](nix/licenses/runtime.txt) · [Supplemental source pins](nix/licenses/sources.json)

Both generators read [local supplemental inputs](nix/licenses/supplemental) and verify
every SHA-256 in their catalogs, including the [mobile additions](mobile/licenses/sources.json)
for Android. Only fetch upstream files when adding or refreshing them. Store the
original bytes under the manifest key, or set `file` to an existing identical
input. Keep each URL and digest even when sharing bytes. The five GCC source
files are verbatim notice inputs under GPLv3 or later with the GCC Runtime
Library Exception 3.1. Keep `gcc-gpl` and `gcc-exception` alongside them.
These sources are never compiled by the notice generator.

When a pin, feature, release recipe or incorporated source changes, compare each program’s target tree, enabled features and installed inventory with Review 31. Review native build lists, generated data and runtime inputs separately. Select the grants and actual notices for each new or changed component. Record missing crate texts from immutable upstream revisions with SHA-256. A source range in the runtime catalog is inclusive and must contain the applicable notice and conditions. Update the reviewed input hashes after that inspection. [Review 31](review/31-final-security-dependency-licensing.md)

To inspect proposed text on a native release builder before accepting its digest, use the locked flake inputs from the checkout:

```sh
nix build --impure --out-link proposed-licenses --expr '
  let
    project = builtins.getFlake (toString ./.);
    system = builtins.currentSystem;
  in import ./nix/licenses {
    inherit system;
    pkgs = project.inputs.nixpkgs.legacyPackages.${system};
    reviewOutput = true;
  }'
```

Compare the complete proposed text with the last reviewed document, including component associations, notices and exceptions. Enter the approved SHA-256 under the matching system in `nix/licenses/reviewed.json`. Candidate builds always enforce that digest. The fresh runner checks it from the source checkout again after unpacking. Generated notices belong in software archives. Component inventories, native inspection and release receipts stay in the evidence download.
