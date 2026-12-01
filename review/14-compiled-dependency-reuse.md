# A3 compiled Rust dependency reuse

**Recommend adopting A3 on the locked x86_64 Linux baseline.** The root gate passed, and an ordinary CLI edit rebuilt the four workspace packages with all 237 external packages fresh in release, tests and Clippy. Start at `8e07a69726cfa9f3fd18dd0d784c20f995c50df1`. A1/A2 passed the locked x86_64 Linux gate in 527 seconds on the final retry. Earlier attempts populated the store. That result supplies a qualification baseline. The package and check logs from that builder supply the Rust comparison. The maintainer has also qualified A3 on this baseline and reported the focused build timings below. [A1/A2 evidence](13-native-build-and-invalidation.md#maintainer-run-on-2026-12-01)

## What builds

| Consumer | A1 | A3 candidate |
| --- | --- | --- |
| Production | Private release build directory. One Cargo build for both Linux binaries, CLI alone on Darwin | `buildDepsOnly` runs that release selection on a dummy workspace. A single real release build restores the archive and installs the named binaries |
| Workspace tests | Independent ordinary test-profile build and execution | Development artifact runs `cargo test --no-run` on the dummy workspace. Real `cargo test` restores it and owns unit, integration and documentation test execution |
| Clippy | Independent dev-mode check of all applicable targets | The same development artifact also runs Clippy on the dummy targets. The independent real check restores it and analyzes the applicable workspace with `--all-targets -- -D warnings` |
| Formatting | Separate source check | Same `cargo fmt --all -- --check` |

The non-flake input is `ipetkov/crane` at `95e62def851e9d650f0eab63cb4f59a3306e20bd`, NAR hash `sha256-zrweT2tXbcWiJMACOhOr2eYFJKVa6g59ouRaZ3BS5Do=`. Its `default.nix` takes an instantiated `pkgs`. The pin declares Nixpkgs 26.05 as its minimum. The project lock selects `78cc855faf4382e44b781c23bf9f456b924ef0e2` with Rust 1.99.1. Neither Crane's development flake nor another Nixpkgs input enters package construction. [Pin](../flake.lock) · [Crane entry point](https://github.com/ipetkov/crane/blob/95e62def851e9d650f0eab63cb4f59a3306e20bd/default.nix) · [Library and compatibility check](https://github.com/ipetkov/crane/blob/95e62def851e9d650f0eab63cb4f59a3306e20bd/lib/default.nix) · [Pinned Rust](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/development/compilers/rust/1_99.nix)

Both producers and consumers use the selected stdenv, rustc wrapper, the Nixpkgs auditable Cargo wrapper (plain Cargo where Nixpkgs disables it), target triple and Nixpkgs Rust compiler/linker environment. Cargo runs frozen. The existing `importCargoLock` derivation supplies all locked registry sources, including native and proc-macro crates. The current lock uses crates.io exclusively. Crane's directory-source hook accepts this layout directly. A new registry or Git dependency would also require checking its source replacement configuration. [Build definitions](../nix/rust-builds.nix) · [Nixpkgs compiler environment](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/build-support/rust/lib/default.nix) · [Cargo wrapper](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/development/compilers/rust/cargo-auditable-cargo-wrapper.nix)

`buildDepsOnly` replaces the real source with Crane's `mkDummySrc`. It retains the lockfile, Cargo configuration, dependency-relevant manifest fields and target layout, and points every dummy package's build script at a stub in the store. The real manifests remove that dependency, invalidating the dummy first-party units. Producer and consumer share the exact command for each mode, apart from the producer's test execution suppression. The producer installs Crane's normalized `target.tar.zst`, including target libraries, host proc macros, build-script executables, generated outputs and Cargo fingerprints. Each consumer extracts it into its private build directory. No project code rewrites fingerprints. [Dummy workspace](https://github.com/ipetkov/crane/blob/95e62def851e9d650f0eab63cb4f59a3306e20bd/lib/mkDummySrc.nix) · [Producer API](https://github.com/ipetkov/crane/blob/95e62def851e9d650f0eab63cb4f59a3306e20bd/lib/buildDepsOnly.nix) · [Consumer and archive hooks](https://github.com/ipetkov/crane/tree/95e62def851e9d650f0eab63cb4f59a3306e20bd/lib/setupHooks)

Release uses the normal optimized profile and stdenv stripping. Tests retain the ordinary Cargo test profile and dev dependencies. For example, rustix gains `pty` for the CLI harness and Tokio gains `process`. Iroh retains `tls-ring`. Clippy now explicitly selects the same native target as tests. This lets Cargo reuse compatible host-side build scripts and proc macros inside the development producer. Clippy metadata and the tests' linked code remain distinct wherever Cargo requires. Both real checks restore the whole development archive, including units that just one consumes. Measure that extraction cost. Release has its own host units and transport compilation. Crane also uses a small, independently packaged Rust program, `crane-utils`, to write the dummy manifests. Both producers reuse that tool from the selected package set. Each native OS/architecture and incompatible toolchain needs its own artifacts. Darwin selects only the CLI for release and excludes `peerunlockd` from tests and Clippy on both architectures.

### Expected derivation paths

| Isolated change | Compiled artifacts | Real Rust builds | Downstream consequence |
| --- | --- | --- | --- |
| README, docs or review only | Equal | Equal | Installed VM paths and x86 installer environment equal. A revision change can affect the lab launcher/help receipt |
| Ordinary CLI implementation | Equal | Release, tests and Clippy change | Both selected Linux package paths and their consumers change. The daemon's bytes may still match |
| Workspace Cargo feature selection | Change where the build inputs change | Affected consumers change | Changes propagate through selected package paths |
| Cargo.lock | Both change | Both packages and Rust checks using the source change | Vendoring and the dummy workspace depend on the lock |
| Rust toolchain, native target or effective compiler/linker settings | Affected producer changes | Matching consumers change | A new package can invalidate its guests |
| NixOS module only | Equal | Equal | Module/image, installed fixture and lab consumers can change |
| Installed VM fixture only | Equal | Equal | Only fixtures that include the edited input change |

The entire applicable manifest set feeds the dummy workspace. Changes to that set can invalidate both artifacts even when their resolved external features coincide. Cargo still checks individual unit fingerprints. A changed build or test file under `crates/` also changes the real filtered source. The comparison helper probes the README, compiled CLI help, module description, restart fixture, a Clap feature and the lockfile independently. The compiler boundary follows from its store derivation and wrapper inputs. The experiment holds the compiler fixed. [Source filesets](../nix/source.nix)

### Maintainer path results on x86_64 Linux

All six reported probes matched the expected derivation changes across the 13 exported checks, the lab environment, and the three dependency rows. The README edit preserved all 17 paths. The CLI help edit preserved the release, workspace-test and Clippy dependency paths while changing both Linux package entries, workspace tests and Clippy. The two package entries refer to the shared release build.

The module edit changed only `initrd-module`, both installed checks and both lab rows. The restart-fixture edit changed only `encrypted-boot` and `initrd-recovery-reserve`. The Clap feature edit and the lockfile edit each changed every row except `qualify`. The toolchain was held fixed.

### Maintainer build results on x86_64 Linux

The maintainer reported exit 0 from the candidate’s root `nix flake check -L`. This qualifies all 13 applicable locked Linux checks, including offline enrollment, both encrypted-boot profiles and the lab installer environment. The gate’s elapsed time was not recorded here.

| Focused build | Base wall time | After CLI edit |
| --- | ---: | ---: |
| Release dependency artifact | 111 s | Same derivation |
| Workspace dependency artifact | 96 s | Same derivation |
| Combined release package | 19 s | 17 s |
| Workspace tests, including execution | 100 s | 98 s |
| Clippy | 4 s | 5 s |

The table measures complete Nix commands. The activity streams show local builds of all three edited consumers. The release producer took 98 s in Cargo and about 1 s to compress, with prerequisite substitutions and a Crane tool build earlier in its 111 s wall time. The workspace producer spent 62 s building test targets, 28.95 s in Clippy and about 2 s compressing. For the edited builds the interval from starting extraction to the configure phase was about 1 s for release and 2 s each for tests and Clippy, at one-second log resolution.

| Cargo profile completion | Historical A1 | A3 base with artifacts | A3 after CLI edit |
| --- | ---: | ---: | ---: |
| Combined release, including linking | 238 s | 16.55 s | 15.07 s |
| Test compilation, including linking | 214 s | 13.50 s | 12.32 s |
| Clippy analysis | 147 s | 1.42 s | 1.48 s |

A1’s logs show Iroh and its transport dependencies compiling or checking. All three edited A3 logs mark Iroh, iroh-relay, Noq, noq-proto, Tokio, tokio-macros, ring and rustls fresh. The only packages compiled or checked were the four workspace members. The helper executed the edited CLI and verified its changed help text. The test build finished about 16 s into the 98 s command. The five-test CLI network harness alone took 70.08 s. Linker-only times and comparable full-gate wall times are unavailable. The historical A1 logs and the focused A3 builds can differ in concurrent builder load.

| Runtime size (bytes) | A1 | A3 base | A3 after CLI edit |
| --- | ---: | ---: | ---: |
| CLI executable | 17,816,328 | 18,033,368 | 18,033,320 |
| CLI recursive closure | 67,068,712 | 67,285,752 | 67,285,704 |
| Daemon executable | 17,670,968 | 17,887,640 | 17,887,640 |
| Daemon recursive closure | 66,923,352 | 67,140,024 | 67,140,024 |

All six runtime inventories contain the selected output and the same six runtime library paths. Both sibling counts are zero. The increase in each base closure equals the increase in its executable size. Neither closure acquired build tools, sources or archives. The producer logs report 557 MiB compressed to 141 MiB for release and 1.44 GiB to 306 MiB for the workspace. The artifact outputs together occupy 447.4 MiB in NAR size. Their individual recursive closure sizes are 1,064.1 MiB and 841.7 MiB, respectively. Those sizes include shared inputs such as the vendor directory, so adding them would overstate storage. The incremental physical disk cost depends on what the builder already retains.

The saved Nix logs contain ANSI color resets between Cargo status words and package names. The original helper consequently missed the freshness lines. Its final exit status was not captured. Removing the terminal color sequences from the saved logs allowed all three compiler-activity checks to pass. The helper now strips colors when saving logs and retains the original timestamped activity stream.

## Package and installation boundary

Linux exposes one release derivation with `out/bin/peerunlock` and `daemon/bin/peerunlockd`. Darwin installs `out/bin/peerunlock`. The default selects the CLI. Only these named executables are installed, and Crane's archive installation is disabled on all real consumers. Both release outputs receive the vendor and toolchain reference-removal hooks. The common recursive restrictions reject the vendor directory, release artifact, Crane source, Rust compiler and Cargo tools. Linux also retains the per-output sibling exclusions and the check for equal derivation paths and distinct output paths. [Package selection](../nix/package.nix) · [Build and output restrictions](../nix/rust-builds.nix)

The standalone module still calls the package recipe with its importing configuration's `pkgs`, and its `package` option still accepts an override. A standalone package construction reads the Crane revision and content hash from the project lock and uses a fixed-hash source fetch. The flake packages and offline evaluators supply one argument, `craneSrc`, containing the immutable source path. Nixpkgs overrides still select the compiler, linker, libraries and NixOS baseline. The existing module check compares the default with the exported daemon and exercises the package override. [Module](../nix/modules/peerunlock.nix) · [Module check](../nix/tests/initrd-module.nix)

The installed fixture warms the same system expression with the same selected Nixpkgs, Crane and filtered public project paths used during enrollment. That source includes the recipes and lock for provenance. The installer store includes the Crane tree explicitly, the built daemon through the template, and the existing enrollment-dependent inputs. Evaluation uses local path inputs with substitutions disabled. Cargo sources and compiled archives are build inputs on the host. The guest reuses the exact daemon already present. Its driver verifies the installed executable against that output. The lab likewise supplies all three paths to its public enrollment flake and records them in the manifest. Its disconnected installer receives the completed target. Identity generation, private disks and initrd appending retain their installation-time boundary. [Installed fixture](../nix/tests/encrypted-boot.nix) · [Lab resources](../nix/lab/package.nix) · [Lab enrollment](../nix/lab/enrollment.nix)

## Maintainer experiment

Run these Fish commands on one native Linux builder with the locked baseline and the same build cores, jobs, substituters and local/remote builder selection as A1. Use a fresh evidence directory outside the checkout. The helper clones the checkout, replays the tracked patch, retains GC roots for the two dependency archives and both versions of the real builds, and restores each probe before the next. It does not build a VM. The saved activity distinguishes newly built derivations from existing or substituted outputs. [Comparison helper](../tools/compare-qualification-inputs.sh)

```fish
set a3 (mktemp -d)
set a1 8e07a69726cfa9f3fd18dd0d784c20f995c50df1
echo $a3
nix --version > "$a3/nix-version"
nix flake metadata --json --no-write-lock-file . > "$a3/flake.json"
nix config show --json | jq 'with_entries(select(.key | IN("system","cores","max-jobs","system-features","builders","substituters")))' > "$a3/builder.json"
bash tools/compare-qualification-inputs.sh "$a3" $a1 --measure-rust > "$a3/matrix.tsv"
```

Check the helper's exit status before interpreting results. The Rust probe must change both Linux package paths, tests and Clippy, leave both dependency derivations equal, and produce a different executable whose help displays `Display the existing public ID`. The base executable must display `Print the existing public ID`. The helper also requires fresh transport, TLS, async-runtime and proc-macro crates in each edited consumer log and first-party compiler activity. Inspect the matrix and the rest of the Cargo work.

```fish
cat "$a3/matrix.tsv"
for label in release-deps workspace-deps base-cli base-tests base-clippy rust-cli rust-tests rust-clippy
    echo $label (cat "$a3/$label.seconds") seconds
    rg '(Fresh|Compiling|Checking|Dirty) (iroh|iroh-relay|noq|noq-proto|tokio|ring|rustls|tokio-macros|peerunlock[^ ]*) v|decompressing cargo artifacts|Finished .+ profile|test result:' "$a3/$label.log"
end
for label in release-deps workspace-deps peerunlock workspace-tests clippy
    set drv (jq -r --arg label "$label" '.[$label]' "$a3/base.json")
    nix derivation show "$drv" > "$a3/$label.drv.json"
end
```

Use the following comparisons.

- **Cold cost and storage.** Record the producer build intervals, their compression phase, compressed archive byte sizes and NAR sizes. Record source downloads and substitutions separately from local compilation in `*.activity`. Preserve the artifact roots through the edited run. A cached realization's wall time measures lookup or transfer. Its `nix log` describes the original build. If an initial local time is missing, set `drv` from the relevant `release-deps` or `workspace-deps` row. A focused `nix build --rebuild --no-link -L "$drv^out"` of that already-realized producer can measure reconstruction without collecting anything from the store.
- **Restoration and Rust work.** The timestamped activity spans Crane's decompression message to the next configure phase, then the Cargo invocation and each verbose rustc invocation. Compare base and edited warm builds to A1's `before-peerunlock.log`, `before-workspace-tests.log` and `before-clippy.log` profile totals. Require fresh external Iroh, relay, Noq, Tokio, TLS and ring units in the edited consumers, including host proc macros and build scripts where used. Investigate any transport `Compiling`, `Checking`, `Dirty` or compiler invocation. Confirm fresh application compilation and Clippy analysis. Log lines for the two application binaries include code generation and the final link.
- **Link and harness time.** Harness execution starts after Cargo finishes the test build. Harnesses and doctests report their durations, and doctests also invoke rustdoc. Clippy has its own build activity. To measure linker-only elapsed time within the compiler intervals, start the optional trace below in a second terminal on the otherwise idle local builder with `a3` set to the same evidence directory before the helper, then stop it with Ctrl-C. Match native linker process intervals to the activity windows. Overlapping compiler/linker/harness intervals cannot be added as serial wall time. Without a matching trace report compilation plus linking together and leave linker-only time unmeasured.

```fish
sudo bpftrace -q -e 'tracepoint:sched:sched_process_exec /comm == "ld" || comm == "ld.bfd" || comm == "ld.lld" || comm == "rust-lld"/ { @begin[tid] = nsecs; } tracepoint:sched:sched_process_exit /@begin[tid]/ { time("%H:%M:%S "); printf("%s pid=%d link_ms=%llu\n", comm, tid, (nsecs - @begin[tid]) / 1000000); delete(@begin[tid]); }' > "$a3/link-times"
```

On the measured builder compare A1, unchanged candidate and edited candidate sizes independently. Each `*.bytes` contains the executable byte count and its actual path. Each size JSON records the output's NAR size and recursive closure size in bytes. The A1 helper retrieves existing outputs only. If they have been collected, recover the sizes from previous evidence or build just the two A1 package selections in a disposable checkout of the starting revision. The older 63.8 MiB milestone daemon measurement predates A1.

```fish
cat "$a3"/*.bytes
jq 'to_entries[] | [.key,.value.narSize,.value.closureSize]' "$a3"/*.size.json
stat -Lc '%s %n' "$a3"/{release-deps,workspace-deps}/target.tar.zst
set cli (nix eval --raw .#peerunlock.outPath)
set daemon (nix eval --raw .#peerunlockd.outPath)
test "$cli" = (nix eval --raw .#default.outPath); and test "$cli" != "$daemon"
find "$cli" "$daemon" \( -type f -o -type l \) -print
cat "$a3"/base-{peerunlock,peerunlockd}.closure
set vendor (nix eval --raw .#peerunlock.cargoVendorDir.outPath)
nix path-info -r "$vendor" | env LC_ALL=C sort -u > "$a3/vendor.closure"
cat "$a3"/base-{peerunlock,peerunlockd}.closure | env LC_ALL=C sort -u | env LC_ALL=C comm -12 "$a3/vendor.closure" -
grep -Fxc -- "$daemon" "$a3/base-peerunlock.closure"
grep -Fxc -- "$cli" "$a3/base-peerunlockd.closure"
```

Expect one executable per runtime output, an empty intersection with the vendor closure, zero for both sibling counts, and ordinary runtime libraries in each closure. Check the recursive inventories for any crate source, compiler, Cargo tool, archive, test program or cache. Compare the two artifact sizes separately from the shipped closure sizes. Count common closure paths once when estimating *additional* store usage. Retaining the evidence directory's output links keeps measured outputs live.

## Qualification and decision

Keep the release and development artifacts. On this builder their restoration cost was small relative to the repeated compilation avoided. The default module, offline installer, independent runtime outputs and mandatory qualifications passed on the locked baseline. Keep A1/A2 as the fallback if builders with different storage or substitution costs lose the benefit. Native Darwin and published stable baselines require separate runs for their release claims.

The maintainer has completed the authoritative locked gate on the candidate checkout. The qualification command and the two independent package commands are recorded for reproduction and diagnosis.

```fish
nix flake check -L
# Focused package diagnosis if needed
nix build --no-link -L .#peerunlock
nix build --no-link -L .#peerunlockd
```

The root flake retains all 13 x86_64 Linux checks, 12 aarch64 Linux checks and four checks per native Darwin architecture. The Linux qualifier checks its own inventory against the exported names. Both encrypted installations and their OOM, independent console and retirement assertions remain in the Linux gate. The gate also covers offline installation, module provisioning and the x86 lab installer environment. Native Darwin and published stable Nixpkgs still need their own qualification for release claims.

## Local validation

Inspected the source of the locked Nixpkgs hooks, Cargo audit wrapper, and pinned Crane builders and archive hooks. Computed the NAR SHA-256 of the upstream source archive without Nix. The local toolchain reported Cargo 1.99.0 and rustc 1.99.1. Frozen Cargo metadata succeeded, including against a temporary directory with the Nixpkgs vendor layout and Crane's crates.io source replacement. Compared normal/build and dev-inclusive Cargo trees on both GNU Linux and both Darwin triples. The daemon was absent from both Darwin selections.

On x86_64 Linux, workspace formatting, frozen build, all-target Clippy with warnings denied, and the full frozen workspace test suite passed, including the four compile-fail doctests. The lab's 13 offline host tests and the qualifier's 11 mocked tests passed. Bash syntax, ShellCheck, Fish syntax for the measurement blocks, tree-sitter parsing of the edited Nix expressions and `git diff --check` passed. A mock Nix command exercised both comparison-helper modes, including rejection of a recompiled Iroh dependency. The maintainer subsequently supplied the derivation matrix, successful locked x86_64 Linux gate result and builder receipts. The Cargo and Nix timings, per-package status lines and recursive closure inventories above come from those receipts.
