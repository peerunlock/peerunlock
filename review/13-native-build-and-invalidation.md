# Stage A — native packaging and qualification inputs

The starting tree was clean at `4028e905c705de7c454b2f2c83051c7156e80333`, with Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2`. This implements recommendations 1 and 2. The maintainer's locked x86_64 Linux gate passed in 8 min 47 s on the final retry. Measuring savings against the previously reported run of over 30 minutes requires comparable cache and build activity. [Starting assessment](12-simplification.md)

## Cargo work per native gate

| Private Cargo build directory | Before | After |
| --- | --- | --- |
| Linux production | Two release builds of the Iroh tree, each followed by its package's Cargo tests | One release `cargo build --bins -p peerunlock -p peerunlockd`. Install only the named binaries into `out/bin/peerunlock` and `daemon/bin/peerunlockd` |
| Darwin production | CLI release build and package tests | CLI release build with the native install hook |
| Workspace tests | Another release-profile compilation and `cargo test --workspace` | Dedicated single-output `buildRustPackage`, explicit `doCheck = true` and `checkType = "test"`. Only source, version and vendored dependencies come from the package |
| Clippy | Separate dev-profile `--workspace --all-targets` | Same analysis, with its own build directory and Cargo tests disabled |

Linux goes from four compiling directories to three. Darwin keeps three. Formatting is independently executable and needs no Rust compilation. Darwin excludes the daemon from tests and Clippy and permits local networking for the tests. The root still exports the default CLI and both Linux package names. Selecting either Linux output from a cold builder compiles both. The module selects the daemon output using the importing configuration's `pkgs` and accepts the existing override.

The Nix gate checks equal production derivation paths and distinct output paths. The builder rejects the vendor directory in each runtime closure and sibling requisites in both directions on Linux. The two files are installed straight from Cargo's target-specific release directory. Test harnesses and `target/` stay outside the installations. The program name used by `nix run` is attached after output selection because passing different `meta.mainProgram` values to the pinned builder changes its environment. [Recipe](../nix/package.nix) · [Nixpkgs builder](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/stdenv/generic/make-derivation.nix#L904) · [Per-output closure checks](https://nix.dev/manual/nix/stable/language/advanced-attributes.html#adv-attr-outputChecks)

**Feature comparison.** Frozen `cargo tree` with explicit targets, `-e normal,build` and `-f '{p}|{f}'` gave the same 237 external name/version pairs for either Linux x86_64 binary and their union (236 on aarch64). Only `rustix 1.1.6` differs. The combined CLI gains `rand,time`, and the daemon gains `event,termios`. Those four upstream flags expose additional syscall APIs. The programs call the same functions. Iroh/Noq, TLS/ring and Tokio have identical production features.

Including dev edges, the workspace adds rustix `rand,time` versus isolated CLI tests, and rustix `pty` and Tokio `process` versus isolated daemon tests. The CLI harness uses both PTYs and asynchronous subprocesses. The daemon tests still use the CLI library as a dev dependency. On both Darwin targets the applicable workspace and isolated CLI dev trees agree. No first-party test has a required feature or a feature-conditioned assertion. All unit and integration targets and the four compile-fail doctests remain in the applicable workspace selection. Linux drops two duplicate package test invocations and Darwin drops one. [Manifests and test selection](../flake.nix) · [Cargo feature resolution](https://doc.rust-lang.org/cargo/reference/resolver.html#features)

**Test profile.** The old Nix check hook inherited release optimization. The ordinary Cargo test profile matches CI and exercises debug assertions and overflow checks. The tests cover process, terminal, protocol, loopback and filesystem behavior. There is no first-party release-only branch or optimization benchmark. The Linux VM checks still exercise the actual optimized packages. The test build can avoid release code generation at the cost of more debug information, linker I/O and slower CPU-bound execution. Time the compiler, links and harnesses separately before attributing any wall-time change to this choice. [Pinned check hook](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/build-support/rust/hooks/cargo-check-hook.sh) · [Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)

## Installed systems, provenance and tooling

- The offline guest takes the exact selected Nixpkgs tree and an immutable public source containing the workspace inputs, production recipe, module and both provisioning helpers. Its additional fixture files match the selected containment or measurement configuration. Host warming and in-guest enrollment import the same system expression from that source. The installer retains the toplevels, their input derivations, unit inputs and the inputs of the compressed initrd. Only public peer IDs vary during enrollment. The regular fixture also warms the prior generation. [Source selection](../nix/source.nix) · [Installed driver](../nix/tests/encrypted-boot.nix)
- Ordinary pressure evidence records the installed source, daemon output, Nixpkgs revision and lock digest. Associate that reusable result with each checkout in the external gate receipt. The optional measurement reports retain the full flake source path and revision. Server identities, appended images and disks are generated privately during each installation.
- The x86 lab enrolls against a filtered source containing the product, media, guest, installer, rules, environment validator and optional observer inputs. Its manifest retains both Git revisions, immutable enrollment and Nixpkgs paths, launcher and template. The x86-only `lab-installer` check evaluates both media modes, realizes the ordinary environment with the real service PATH, target closure and Bootspec appender, and runs the packaged launcher's help. Revision changes can rebuild the small launcher and help check. The installer environment has its own reusable derivation.
- `qualify` covers host behavior, resource evidence, packaged qualifier help and the native exported-check inventory. Its lab mocks consume the two Python programs. `qualify run` resolves its baseline once and invokes the native gate once. Both package checks participate in that gate. There are 13 checks on x86_64 Linux, 12 on aarch64 Linux and four on native Darwin.
- All five Linux VM checks remain. The 2 GiB / 32 MiB Argon2id installation retains its 14 boots, current and prior generations, rejection before publication, recovery, restart and console assertions. The separate 4 GiB / 1 GiB installation retains its pressure and console boot. The connectivity and two secondary-disk checks retain their separate observations. [Case inventory](12-simplification.md#4-qualification-coverage-and-duplication-inventory)

## Maintainer measurement

Run these Fish blocks from the checkout under test on the native Linux KVM builder. Keep it fixed throughout. The optional comparison helper saves the tracked patch, commit and status, retrieves available old build logs, then evaluates five snapshots in a disposable clone. It applies uncommitted tracked changes, including intent-to-add files. Each probe changes exactly one file. Evaluation may fetch locked source inputs. Import from derivation is disabled for the snapshots. Supply a second argument to select the actual previously timed commit when it differs from the starting revision. A known old `.drv` can also be read directly with `nix log`. [Comparison helper](../tools/compare-qualification-inputs.sh)

```fish
set pu_dir (mktemp -d)
set pu_system (uname -m)-linux
echo $pu_dir
bash tools/compare-qualification-inputs.sh "$pu_dir"
nix flake metadata --no-write-lock-file --json . > "$pu_dir/flake.json"
nix --version > "$pu_dir/nix-version"
nix config show --json | jq 'with_entries(select(.key | IN("system","cores","max-jobs","system-features","substituters")))' > "$pu_dir/builder.json"
free -h > "$pu_dir/memory"
df -h . > "$pu_dir/disk"
```

Read the path matrix against these predictions. The documentation column should match throughout, except that a clean-to-dirty revision can change the small x86 `lab-installer` wrapper. Its `lab-environment` row must match. The Rust help-text edit should change both package entries, all Rust checks, the module/images, all five VMs and the x86 installer environment. The service description should change the module/images, both installed drivers and the x86 installer environment. The restart fixture edit should change just the two installed drivers among the expensive checks. The host `qualify` check should match in every column. For an unexpected difference, compare the relevant saved `.drv` inputs with `nix derivation show --recursive`.

Time evaluation, preview builds and substitutions, then capture the **one otherwise-required** root run. The stream records receipt times, Nix activity IDs and build log lines. Keep the Nix exit status alongside the timing. A nonzero status leaves the qualification incomplete.

```fish
begin
    time nix flake check --no-build --no-write-lock-file --option allow-import-from-derivation false
end > "$pu_dir/evaluation.log" 2>&1
set targets (jq -r --arg p ".#checks.$pu_system." 'del(."lab-environment") | keys[] | $p + .' "$pu_dir/base.json")
nix build --no-link --dry-run $targets > "$pu_dir/plan.log" 2>&1
set started (date +%s)
nix flake check -L --log-format internal-json 2>&1 | awk '{print systime(), $0; fflush()}' > "$pu_dir/gate.activity"
set rc $pipestatus
printf 'nix=%s logger=%s wall_seconds=%s\n' $rc[1] $rc[2] (math (date +%s) - $started) | tee "$pu_dir/result"
```

After a successful gate, inspect both selected outputs and their recursive closures. Expect the default to select the CLI, one executable per output, and zero sibling references. Inspect any other files for test or cache artifacts. Focused package diagnosis, if needed, is `nix build --no-link -L .#peerunlock` or `nix build --no-link -L .#peerunlockd`.

```fish
jq -e '.peerunlock == .peerunlockd' "$pu_dir/base.json"
set cli (nix path-info .#peerunlock)
set daemon (nix path-info .#peerunlockd)
test "$cli" != "$daemon"; and test "$cli" = (nix path-info ".#packages.$pu_system.default")
test -x "$cli/bin/peerunlock"; and test -x "$daemon/bin/peerunlockd"
find "$cli" "$daemon" \( -type f -o -type l \) -print
nix path-info -r "$cli" > "$pu_dir/cli.closure"
nix path-info -r "$daemon" > "$pu_dir/daemon.closure"
test (grep -Fxc -- "$daemon" "$pu_dir/cli.closure") = 0
test (grep -Fxc -- "$cli" "$pu_dir/daemon.closure") = 0
for c in peerunlock workspace-tests clippy initrd-module connectivity unlock unlock-cache encrypted-boot initrd-recovery-reserve
    nix log (jq -r --arg c $c '.[$c]' "$pu_dir/base.json") > "$pu_dir/after-$c.log"
end
```

Use the activity intervals to distinguish substitutions from local builds. Cargo's profile completion and first harness start delimit compilation including links. Each harness reports execution time. The doctest phase also invokes rustdoc. If link time needs finer attribution, instrument the focused Cargo build. Clippy has its own derivation. Separate system/image builders from VM driver activities. The installed logs distinguish the nested offline build, installation and individual boot subtests and give elapsed driver time. Previously cached logs describe their original run. Report observed gate wall time, concurrency and critical path separately from individual durations.

## Next experiment

A Rust edit, including one in workspace tests, still invalidates the shared Cargo source and both production outputs on Linux. The package paths propagate to images and VMs. A lock or toolchain change can also invalidate vendoring or compiled units. Module and fixture changes still reach their actual consumers. Independent build directories currently share vendored source only.

Trial an immutable dependency-only build for the **combined release target** across one ordinary PeerUnlock edit. That is the remaining full optimized Iroh compilation on the path to all Linux guests. Key artifacts on manifests and lock, native target triple, selected packages/features, profile and exact Cargo/rustc. Match the Nixpkgs Cargo audit wrapper where enabled, rustc wrapper, effective `RUSTFLAGS`, linker and native compiler flags (including for ring). Retain host build-script executables, their generated outputs and proc macros as well as target-side rlibs. Workspace tests use dev features and the test profile. Clippy uses its driver, `-D warnings` and mostly check metadata without the hooks' explicit target flag. Measure compatible reuse within each environment before sharing artifacts between them.

Native Nixpkgs supplies vendoring and offline hooks. A native compiled cache would also need a synchronized dummy workspace, fingerprint restoration and reliable rebuilding of every real first-party source. Crane's `buildDepsOnly` and `cargoArtifacts` provide that workflow at the cost of an extra pinned build-time input and artifact storage/transfers. Compare an unchanged lock plus one warm source edit against this native baseline on the same builder. Record which Iroh units were fresh, compiler and link time, artifact size/restore time, critical path and both runtime closures. Use those results to decide on the extra input. [Crane artifact reuse](https://crane.dev/introduction/artifact-reuse.html)

## Local validation

Inspected the pinned Nixpkgs hooks and traced the fixture imports for both installed source sets and lab media. Compared frozen Cargo metadata and normal/build/dev feature trees on both Linux GNU and both Darwin targets. Formatting and the focused protocol test passed (five unit tests and two compile-fail doctests). Host suites passed for the qualifier (11), lab using only the two selected Python inputs (13) and provisioning (14). Resource evidence passed six tests and skipped its local `ss` case. The Linux gate supplies `ss`. A mocked Nix exercised the comparison helper's patch replay, independent edits, report and missing-log path. Bash and Python syntax checks and `git diff --check` passed. ShellCheck and Fish were unavailable in the jail.

## Maintainer run on 2026-12-01

On x86_64 Linux, evaluation passed in 36.63 s wall time. The README edit preserved all 13 check paths and the installer environment. The Rust edit changed every row except `qualify`. The module edit changed the initrd module, both installed drivers and both lab rows. The restart fixture edit changed only the two installed drivers.

The locked gate exited 1 after 727 s. The 2 GiB `encrypted-boot` pressure guest reached stage 2 and verified the root and swap mappings. The kernel reported a group OOM in `/system.slice/peerunlock.service` that killed the allocator, daemon and in-group stop hook. The verifier then failed reading the victim's missing `result` file. Retrieve that run with `nix log /nix/store/y37rhhvvdz99q9kdhmssxll3wiwz3i3b-vm-test-run-peerunlock-encrypted-boot.drv`.

The pressure fixture moved victim observation to its sibling service. For this fault it bind-mounts the verified service leaf on itself so PID 1 cannot remove the empty directory before the fixture reads its final `memory.events.local` and `memory.peak`. The 144 s retry exposed an observer effect in the 4 GiB reserve guest. Its log shows the original group OOM, restart counter 1, another manager OOM notification during the replacement's pre-start, and restart counter 2. Unmounting alone could leave the old leaf and its counters at the service path after PID 1's earlier prune attempt. Retrieve that run with `nix log /nix/store/ssrpy7kaqv8ky785lwc5fvhyy984jq6c-vm-test-run-peerunlock-initrd-recovery-reserve.drv`. [Linux directory removal](https://github.com/torvalds/linux/blob/v6.18/fs/namei.c#L4270) · [Pinned systemd cgroup cleanup](https://github.com/systemd/systemd/blob/v262.2/src/core/cgroup.c#L2589)

After unmounting, the sibling now finishes pruning the original empty leaf during the victim's restart backoff and verifies the replacement's distinct cgroup inode. The verifier requires the victim's main PID, systemd's `oom-kill` result and SIGKILL status, all four local counter increases, exactly one restart after at least five seconds and the replacement's successful stop without new limit events during recovery. Host regressions cover missing or partial hook output, incorrect manager data, a reused inode and new recovery limit events.

The maintainer reported `nix=0 logger=0 wall_seconds=527` for the corrected checkout. The authoritative x86_64 Linux gate passed all 13 checks, including both revised installed pressure profiles. Earlier attempts could supply cached prerequisites.

The maintainer inspected both installed outputs and their recursive closures on the same builder. The default selected the CLI. Each output contained one executable, with no other files or symlinks. Both sibling-reference counts were zero.

| Package | Output path | Installed executable |
| --- | --- | --- |
| `peerunlock` and `default` | `/nix/store/87gnhydjwm6xi8985ncyflk9bnza8aki-peerunlock-0.1.0` | `bin/peerunlock` |
| `peerunlockd` | `/nix/store/pk7x21fdfsrgp3f9kcav8mfxhx0y9g6p-peerunlock-0.1.0-daemon` | `bin/peerunlockd` |
