# Stage D — Static Linux packaging

**Decision A.** The maintainer approved static musl executables as the Linux defaults after D1–D5 passed on native x86_64 Linux. The copied CLI completed interactive public-network unlocks on Linux Mint 22.3. Each standalone package saves about 49 MB of runtime closure, and the enabled NixOS initrd grew by 57,715 compressed bytes. One shared build serves both distribution paths.

D6 began on `main` at `f6e326d083e425895f9bf5495fa2313c5309de57`, level with `origin/main`. The working tree contained the D1–D5 experiment. Eight tracked files had unstaged changes (the CLI unlock integration test, flake, three lab files, Rust builds, initrd-module and lab tests). This report and the ELF helper were registered intent-to-add. The starting diff covered ten files, 456 insertions and 39 deletions, with no staged contents. The maintainer qualified the corrected D6 working tree on native x86_64 Linux. Independent review of the committed source remains pending. [Stage C baseline](19-terminal-and-simulator.md) · [Original assessment](12-simplification.md#9-dependencies-and-static-linking)

## Build selection

The normal CLI (also the default package) and daemon are separate outputs of a single release derivation. The shared Rust recipe selects the importing Nixpkgs' `pkgsStatic` on Linux, including standalone and offline enrollment imports. An already-static package set passes through directly. The two flake targets are `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`. Darwin uses the native client recipe. The guest OS, systemd, cryptsetup and build host retain their own package sets. [Flake](../flake.nix) · [Build definitions](../nix/rust-builds.nix) · [Output selection](../nix/package.nix)

- Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2` implements Linux `pkgsStatic` as a musl cross package set for the same CPU, with `isStatic = true`. Its Rust 1.99.1 fast-cross build reuses the build machine's compiler, builds the target standard library against the selected musl 1.2.6 root and makes the native standard library available for build scripts and proc macros. Its wrapper supplies the cross sysroot and disables the musl static CRT default only for dynamic musl targets. Local `rustc --print cfg --target` reported `crt-static` for both candidate triples. [Static package set](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/top-level/stage.nix) · [Pinned musl](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/by-name/mu/musl/package.nix) · [Cross std build](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/development/compilers/rust/rustc.nix) · [Rust wrapper](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/build-support/rust/rustc-wrapper/default.nix)
- Cargo, Cargo-auditable and Clippy must execute on the build machine. The explicit wrapper path and Clippy now use `buildPackages`. Crane supplies the spliced native inputs, host/target C compilers, archivers and Cargo linkers. Nixpkgs supplies the per-platform Rust environment. Every real and dummy invocation explicitly selects the target. The C compiler driver links the target with its musl startup objects and libraries. Native procedural macros must remain loadable into the build machine's rustc. A global static flag would affect the wrong compilations. Check the verbose build log for these separate units. [Crane cross environment](https://github.com/ipetkov/crane/blob/95e62def851e9d650f0eab63cb4f59a3306e20bd/lib/mkCrossToolchainEnv.nix) · [Compiler settings](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/build-support/rust/lib/default.nix) · [Auditable wrapper and fallback](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/development/compilers/rust/cargo-auditable-cargo-wrapper.nix)
- Crane `95e62def851e9d650f0eab63cb4f59a3306e20bd` uses the existing manifest-derived dummy source and immutable release and development archives. A target change requires different archives. The vendored source directory is target-independent and uses the build machine's package set. Each real build restores into a private target directory. Documentation stays outside the filtered Rust source. The existing toolchain/vendor reference hooks and recursive build-input and sibling-output restrictions apply to both variants. Standalone module imports still resolve Crane from the root lock. The offline installer still receives its immutable sources and prebuilt enrollment inputs. [Stage A reuse evidence](14-compiled-dependency-reuse.md) · [Filesets](../nix/source.nix) · [Offline fixture](../nix/tests/encrypted-boot.nix)

The package check inspects both installed ELFs after stripping and decodes the audit payload on the build machine. Nix restricts each output's runtime references to itself. The check helper is included in the public source used for offline enrollment. [Inspection helper](../tools/inspect-linux-linking.sh) · [Offline source](../nix/source.nix)

## Dependencies and runtime

Frozen Cargo metadata resolved 244 workspace nodes on x86_64 GNU and musl and 243 on aarch64 musl. Across the two production roots the deduplicated `cargo tree -e normal,build -f '{p} {f}'` rows matched on x86_64. Aarch64 dropped the x86 curve25519-dalek-derive proc macro. These observations establish dependency selection. Native execution has been confirmed for x86_64 only.

| Area | Source finding and runtime test |
|---|---|
| Native code | ring 0.17.14 builds target C and packaged pregenerated assembly with cc-rs. Its non-x86_64 musl sysroot workaround is conditional on Clang. BLAKE3 1.8.8 selects x86 SIMD assembly or little-endian aarch64 NEON code. Retain the Nixpkgs compiler, assembler and archiver defaults. Verify optimized links and run authentication on each CPU claimed. |
| DNS | Iroh 1.5.0's native N0 preset installs a Pkarr publisher, HTTPS resolver and DNS TXT resolver. The endpoint builds iroh-dns with system defaults and passes it into the Pkarr Reqwest adapter. n0-dns-resolver 0.1.1 reads Unix resolver settings and hosts entries, queries nameservers itself and has a deferred public fallback tier. Normal operation needs usable routes and DNS, including the initrd's resolved link at `/etc/resolv.conf`. Validate `/etc/hosts` and the selected resolver in the non-Nix environment. Libc lookups have different NSS/search behavior on musl wherever a caller actually uses getaddrinfo. |
| TLS and authentication | The endpoint's default external rustls configuration uses ring and embedded WebPKI roots. Pkarr's native Reqwest builder gets that preconfigured TLS client and endpoint resolver. Relay TLS and the endpoint resolver's encrypted DNS transports receive the endpoint TLS config too. Reqwest 0.13.5's ordinary rustls path can use rustls-platform-verifier, which loads native certs on Linux. Its presence in the tree alone gives no evidence of system CA loading on the Pkarr path. Check correct time, external certificate validation, authenticated endpoint pin and allowlist independently. |
| Interfaces and scheduling | netwatch 0.20.2 uses Linux route netlink and an IPv4 `/proc/net/route` fast path. Test available IPv4 and IPv6 addresses/routes and direct UDP versus relay TLS/TCP. Kernel entropy (including getrandom and applicable device fallbacks), clocks, epoll, threads, signals and timeouts remain runtime inputs. Musl allocator/thread-stack differences can affect Tokio workloads and memory peaks. |
| Privileged and terminal paths | rustix 1.1.6 selects its Linux raw syscall backend on these architectures with the selected features. Exercise RLIMIT_CORE, dumpability, descriptor validation, filesystem locks, Unix datagram handoff, foreground PTY binding, signals and input flushing. The Stage C test writes a disposable prefix, immediately signals, verifies the saved modes, exact ordered echo and absence of submission. The Linux workspace check builds for musl and runs the unlock/PTY harness against the selected **installed release CLI** via a test-only compile-time path. |

[Iroh preset](https://github.com/n0-computer/iroh/blob/v1.5.0/iroh/src/endpoint/presets.rs) · [Pkarr client](https://github.com/n0-computer/iroh/blob/v1.5.0/iroh/src/address_lookup/pkarr.rs) · [Native Reqwest adapter](https://github.com/n0-computer/iroh/blob/v1.5.0/iroh/src/util.rs) · [Relay roots](https://github.com/n0-computer/iroh/blob/v1.5.0/iroh-relay/src/tls.rs) · [Resolver configuration](https://docs.rs/crate/n0-dns-resolver/0.1.1/source/src/system_config.rs) · [Musl resolver behavior](https://wiki.musl-libc.org/functional-differences-from-glibc.html#Name_Resolver/DNS) · [Terminal regression](../crates/cli/tests/unlock.rs)

The module puts the selected daemon and systemd requester in `boot.initrd.systemd.storePaths`. The initrd check compares the archived daemon byte-for-byte with the installed output, verifies its service path and checks the requester, launcher, resolver and networkd. The default daemon must have neither `PT_INTERP` nor `DT_NEEDED`. Static PIE can contain a dynamic section for relocations. For a supplied dynamic daemon the check requires the interpreter and loader-resolved libraries and their symlink targets in the image. [Module](../nix/modules/peerunlock.nix) · [Image assertions](../nix/tests/initrd-module.nix)

SEC-001 provisioning, SEC-002 containment/restart, SEC-003 discovery availability, SEC-004 rejection/retirement and SEC-005 terminal handling retain their accepted boundaries. The smoke and connectivity fixtures exercise both real endpoints, the systemd password request, remote and console outcomes. The workspace suite covers the transaction permit and durable tracker. Boot-fault and pressure tests remain in comprehensive acceptance. The daemon still depends on compatible systemd/cryptsetup, procfs, sysfs, device mapper, network and runtime directories, a dedicated provisioned identity and independent console recovery. Generic distro initramfs integration is separate work. [Threat model](../docs/THREAT-MODEL.md) · [Protocol](../docs/PROTOCOL.md)

## Native x86_64 D1–D4 evidence

The maintainer measured both builds on native x86_64 Linux using the locked Stage D experimental checkout. Both static executables were x86-64 static PIE with no `PT_INTERP` or `DT_NEEDED` entries. All four executables retained `.symtab`, `.strtab` and the `.dep-v0` audit section. Inspection reported no DWARF debug sections. The corrected four-executable inspection passed, including audit decoding, with pipeline statuses 0 and 0.

| Measurement | Dynamic | Static |
|---|---:|---:|
| CLI executable bytes | 18,029,104 | 18,168,616 |
| Daemon executable bytes | 17,894,968 | 18,043,104 |
| CLI recursive Nix closure bytes | 67,281,488 | 18,169,104 |
| Daemon recursive Nix closure bytes | 67,147,352 | 18,043,592 |
| External runtime store references per output | 2 | 0 |
| `DT_NEEDED` entries per executable | 4 | 0 |
| Disabled compressed initrd bytes | 32,674,891 | 32,674,891 |
| Enabled compressed initrd bytes | 39,048,240 | 39,105,955 |
| Incremental compressed initrd bytes (enabled minus disabled) | 6,373,349 | 6,431,064 |
| Initial observed build wall time | 18.33 s, mostly cached | 126.72 s |
| Warm edited-source build wall time | Unmeasured | 19.03 s |
| Warm Cargo compile/link time | Unmeasured | 15.82 s |

Each static runtime closure was about 49.1 MB smaller. The disabled-image output path comparison returned exit 0, confirming a shared baseline. Switching the daemon to static increased the enabled compressed initrd by **57,715 bytes**, approximately **0.148%** of the complete dynamic image.

The warm static build restored the compiled dependency archive, reused Tokio 1.54.1, ring 0.17.14 and Iroh 1.5.0, and rebuilt all four first-party crates. The maintainer verified the edited help text in the resulting executable. Initial dependency-only compilation and archive restoration were not timed separately. The mostly cached dynamic run also precludes a cold-build comparison. The static compressed release dependency archive measured **146,924,346 bytes**. Its recursive artifact closure measured **1,111,150,128 bytes**. These are build-time inputs.

The static workspace, connectivity and two-boot encrypted-root smoke checks passed together in **155.91 s**.

## D5 runtime evidence

On Linux Mint 22.3 the maintainer ran the standalone x86_64 CLI, initialized a disposable identity and enrolled independently supplied server IDs. The transcript shows an actionable diagnostic for a missing default identity and cancellation of passphrase entry before submission. The subsequent unrestricted remote unlock succeeded. On the relay-only lab, the first query reported the peer unreachable while the VM was booting. Once the daemon was available, public discovery, authentication and interactive unlock succeeded. Both successful submissions used aliases without direct-address hints and reported `ObservedUnlocked`. Both status queries reported relay. The maintainer confirmed successful unlocking on both remote boots and a separate disconnected local console boot.

| Measurement | Unrestricted | Relay-only | Offline local |
|---|---:|---:|---:|
| Final service cgroup peak bytes | 3,293,184 | 3,178,496 | 5,029,888 |
| Sampled peak process RSS KiB | 12,796 | 12,812 | 11,808 |
| Peak threads | 5 | 4 | 5 |
| Peak file descriptors | 22 | 26 | 16 |
| Resource samples | 1,959 | 243 | 245 |
| Restarts | 0 | 0 | 0 |
| OOM events | 0 | 0 | 0 |

All three policy summaries passed with successful daemon termination, an effective 67,108,864-byte ceiling, zero allowed service swap and no observer evidence gaps. The historical dynamic unrestricted and relay-only cgroup peaks were 6,258,688 and 5,726,208 bytes respectively. The corresponding static peaks were about 47% and 45% lower. These separate runs cannot isolate allocator effects. The existing containment and restart policy remains in force. [Stage B measurements](10-sec-002-containment.md#manual-production-network-boots)

The observations establish authenticated public discovery with the combined configuration. The individual DNS and HTTPS/Pkarr mechanisms, address families, direct public connectivity and final submission transport remain unverified. The supplied manual evidence omits relay filter counters, exact retirement counts, the installed daemon hash comparison and full guest verification receipts. The client SHA-256 was recorded. Its comparison with the builder's digest was not supplied. The automated static connectivity and two-boot smoke checks supply separate evidence for direct protocol operation, remote and console unlocking, verified root and swap, retirement history and cleanup. [Connectivity fixture](../nix/tests/connectivity.nix) · [Smoke fixture](../nix/tests/smoke.py)

## Maintenance and decision

The publisher of the standalone binaries is responsible for tracking musl, Rust std, linked C/assembly, Rust crates and embedded trust roots, rebuilding and redistributing affected artifacts and getting clients and initrds redeployed. A host libc update cannot patch an old embedded copy. Keep the decoded Cargo inventory, lockfiles, selected musl/compiler derivations, source revision, build settings and release hashes. Cargo metadata covers only part of this inventory. Preserve PeerUnlock's MIT/Apache-2.0 license choices and include applicable component licenses, attributions and notices for redistributed code, including musl and ring's bundled sources. Check each pinned component at distribution time. [Project licenses](../LICENSE-MIT) · [Apache-2.0](../LICENSE-APACHE) · [ring license](https://docs.rs/crate/ring/0.17.14/source/LICENSE)

Record build IDs and retain matching symbols or a reproducible unstripped diagnostic build for crash analysis. Keep process protection in force. Test each advertised architecture, oldest supported kernel/CPU and required Nixpkgs baseline. A target triple supplies no tested product kernel floor. The smoke establishes daemon behavior on one systemd initrd. Non-Nix CLI networking and PTY tests establish client portability on the named environment. Deployment on another distribution needs separate initramfs integration and qualification.

## D6 maintainer qualification

The maintainer confirmed that the authoritative `nix flake check -L` passed on native x86_64 Linux with the static musl defaults in **555.38 seconds**.

| Default Linux package | Final recursive closure bytes | Only member of the recursive closure |
|---|---:|---|
| `peerunlock` (CLI) | 18,169,104 | CLI package output |
| `peerunlockd` (daemon) | 18,043,592 | Daemon package output |

Both final closure sizes exactly match their respective D1–D4 static candidates. Byte-for-byte equivalence of the executables would require a separate content comparison.

The first run stopped during evaluation of `checks.x86_64-linux.clippy`. Inside the recursive output set, the exported `clippy` derivation shadowed the outer Cargo command of the same name. Evaluating `buildPhaseCargoCommand = clippy` therefore forced the derivation to evaluate itself. The only implementation change during qualification was in `nix/rust-builds.nix`. It moved `production` into the enclosing `let`, exported it with `inherit production` from a non-recursive set, and named the Cargo command `clippyCommand` in both the development dependency build and the Clippy check. [Corrected build definition](../nix/rust-builds.nix)

The Fish commands below document the package inspection and comprehensive gate for this configuration.

```fish
nix build -L --no-link .#peerunlock .#peerunlockd
set cli (nix eval --raw .#peerunlock.outPath)
set daemon (nix eval --raw .#peerunlockd.outPath)
nix shell --inputs-from . nixpkgs#file nixpkgs#binutils nixpkgs#rust-audit-info nixpkgs#jq \
    -c bash tools/inspect-linux-linking.sh (uname -m) "$cli/bin/peerunlock" "$daemon/bin/peerunlockd"
for output in "$cli" "$daemon"
    nix-store -q --references "$output"
    nix path-info -r --closure-size "$output"
end
nix flake check -L
```

Linux workspace tests and Clippy target musl, and the PTY regression invokes the installed release CLI. Connectivity, smoke and both runtime unlock checks use the default outputs. Both installed EFI profiles select the same CLI for the client and the same daemon for the offline installer and enrolled system, including retirement, independent recovery, abnormal restart and the 2 GiB and 4 GiB pressure tests. The lab constructs its daemon through the same package recipe. Baseline overrides flow through the selected Nixpkgs input. Routine development continues to use `nix run .#qualify -- quick`. Native aarch64 Linux, macOS, published stable Nixpkgs and physical-system release qualification remained outstanding at Stage D acceptance. [Contributor workflow](../CONTRIBUTING.md#maintainer-qualification)

## Local validation

### Original candidate

Locked metadata and production feature trees were inspected offline for the three triples above. The available x86_64 GNU/Linux toolchain is rustc 1.99.1 and Cargo 1.99.0 on Linux 6.18.64. Its sysroot has neither musl std library. The dynamic workspace passed formatting, all-target build, all-target Clippy with warnings denied, and the full Cargo tests, including authenticated loopback, synthetic datagrams, PTYs and compile-fail doctests. A separate optimized GNU CLI passed all seven unlock integration tests via the new executable override, including immediate cancellation on a real PTY. The unprivileged provisioning suite passed 14 tests. Tree-sitter parsed all three edited Nix files. Both generated initrd-check branches passed Bash and Python syntax checks. Their ELF predicates accepted and rejected the expected combinations of a GNU CLI, a tiny static EXEC and a static PIE with a dynamic section. ShellCheck and Bash parsed the inspection helper, Fish parsed all seven command blocks, and `git diff --check` passed.

### D5 preparation

All 14 unprivileged lab tests passed with Nix and QEMU mocked, including static enrollment with both measurement options and a disconnected boot followed by a normal networked start. On four local ELF fixtures the inspection predicates rejected plain and compressed DWARF and accepted both a debug-stripped executable retaining its symbol table and a fully stripped executable. The three changed lab/flake Nix expressions parsed with tree-sitter. Python syntax checks, Bash syntax checks, ShellCheck, Fish parsing of the report commands and `git diff --check` passed.

D1–D5 native measurements and functional results above were supplied by the maintainer.

### D6 consolidation

Locally, all 18 Nix expressions parsed, as did the Python files, the generated initrd check's Bash and Python for both package cases, and the Fish handoff. Bash syntax and ShellCheck passed for the inspection helper. With the pinned decoder version (rust-audit-info 0.5.4), it accepted audited static EXEC and static PIE fixtures, including a fully stripped copy. It rejected mismatched architecture, interpreter-only and dependency-only binaries, plain and compressed DWARF, and missing, corrupt or incomplete audit metadata. These were synthetic ELF fixtures.

All 14 lab, 16 qualification, 14 provisioning and eight resource-evidence host tests passed. The GNU/Linux development toolchain passed formatting, frozen all-target workspace build, Clippy with warnings denied and the workspace tests. The obsolete-interface search and `git diff --check` passed. No Nix commands or privileged tests ran in the jail.
