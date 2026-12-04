# Stage E — Simplification closure

**Milestone complete.** The original objectives were to remove repeated build and qualification work, simplify unlock and terminal ownership, and assess standalone Linux distribution while preserving security and independent console recovery. Stage E began on clean `main` at `e5bfd088b2ce84b30eecabed0dbfb8725e27a269`, level with `origin/main`, with no staged, unstaged or untracked files. The macOS terminal and PTY correction was the only commit after Stage D. The locked Linux runs below used Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2`. [Original assessment](12-simplification.md) · [Roadmap](../ROADMAP.md)

## Accepted work and measured outcomes

**A — Build and qualification.** Stage A ended at `264ff9ca722b473a089fef23451c6fcdc5f8531f`. One Linux release build installs two separate outputs. The workspace check runs the Cargo suites once. Filtering Rust, installer and lab sources preserved all 17 measured derivation paths on a README edit. Crane restores immutable compiled dependencies into private build directories, with one archive for release and another shared by workspace tests and Clippy. On a CLI edit all 237 external packages were fresh and only the four workspace crates rebuilt. [Native build and input comparison](13-native-build-and-invalidation.md) · [Compiled dependency receipts](14-compiled-dependency-reuse.md)

| Stage A evidence on x86_64 Linux | Recorded observation |
| --- | --- |
| Cargo compilation including final links, then Clippy analysis | Historical A1 release / tests / Clippy took 238 / 214 / 147 s. With A3 artifacts the edited consumers took 15.07 / 12.32 / 1.48 s inside Cargo. The initial artifact commands took 111 / 96 s. Builder load differed and linker-only time was unavailable. |
| Missing-FIN client regression | A shorter test-only deadline preserved unknown-outcome and no-retry assertions. Five network scenarios fell from 70.12 to 0.82 s, the warm workspace command from 82.94 to 12.88 s. Production still allows 70 s. |
| Quick and comprehensive | Quick passed in 86.28 s wall time, including direct cold boots of encrypted root and swap via remote entry and disconnected console recovery. The following comprehensive command took 43.68 s with reusable outputs. Quick selects ordinary package, workspace and host checks plus smoke on Linux. Comprehensive retains the installed EFI, runtime and pressure checks for material changes, milestones and release. |
| Remaining serial costs | In the 577 s A4.1 gate, the fourteen-boot installed driver took 467 s, runtime unlock 213 s including two real observation expiries, and the separate realistic-KDF reserve 94 s. These branches overlap. Replacing two redundant negative dials with locked-initrd failure evidence reduced those two whole recovery cases from about 68 to 22.667 s combined. The A4.3 gate passed in 488.29 s. |

A1/A2 passed on a 527 s retry with reusable prerequisites. A3 passed without a gate timing. The original “over 30 minutes” had no critical-path breakdown. Cold-gate speedup is unmeasured. The maintainer deferred further fixture splits because they change the installed boot and memory evidence, cost maintenance and have uncertain wall-time benefits. [Test timing](15-qualification-efficiency.md) · [Two-level workflow and smoke](16-quick-qualification.md) · [Comprehensive decision](17-comprehensive-qualification-optimization.md)

**B — Transaction and protocol.** Independently accepted `09f5eccdcd3369e0a6f4ea5206cd191e8e18f6de`. The pre-commit implementation passed all 14 locked x86_64 Linux checks in 548 s. Concurrent network workers serve ping and status during one active remote handoff and observation. Eligible submissions try the mutex and single transaction permit without waiting. The worker sends once and drops the plaintext before observing. There is no application plaintext queue, separate observer task or superseded-observer ID. Completion, timeout or worker destruction releases ownership before response drain. An append to the locked per-boot record spends the publication even if final validation fails, the client disconnects or the daemon restarts. [Stage B acceptance and regressions](18-concurrency-and-protocol.md)

The initial `peerunlock/1` assigns results 0–7 consecutively to ObservedUnlocked, NewRequest, Stale, NoPending, Busy, Unavailable, UnsupportedPassphrase and Unknown. The console-race VM observed the expected mapping open after the console queued the correct answer and the remote client submitted incorrect bytes. Exit 0 reports that observation only. Causality and boot completion need independent evidence. An ambiguous exchange never automatically resends a secret. Unpublished revisions carry no compatibility obligation. Deploy matching client and daemon builds, including the booted initrd, and establish the public compatibility policy at release. [Protocol](../docs/PROTOCOL.md) · [Compatibility policy](../AGENTS.md#pre-release-compatibility)

**C — Terminal and simulator.** Independently accepted `697f7171735a42693c4fac66e6a42c26d79b2e8b`. The pre-commit implementation passed all 14 locked x86_64 Linux checks in 798.24 s. One verified read/write foreground terminal owns the prompt, byte input, termios and restoration. Interactive stderr must match that node, eliminating the second lookup and controlling-terminal alias exception. Immediate cancellation reproduced a disposable passphrase prefix echoed after restoration in 10/64 Linux PTY runs. A checked input flush while echo is off now precedes the flushing restore and mode readback. Removing only that flush failed 4/24 ordered-marker runs. The final code passed 24/24. Input arriving after cleanup, terminal destruction and SIGKILL limit what the guard can guarantee. [Stage C evidence](19-terminal-and-simulator.md)

The test-only simulator now takes a public request ID, counts acceptances and can hold one secret-free observation. It receives no passphrase and needs no publisher model or custom destructor. A two-permit negative control failed the competing-client test. The unused ALPN re-export, payload-limit alias and CLI test feature declaration were removed. Eliminating the offline smoke server's stage-2 DHCP wait cut manual entry through verified boot from 35.050 to 5.536 s. The cause of the longer comprehensive run was unmeasured. Stage C reduced production Rust by eight lines and test Rust by 99. The main simplification was assigning one owner to each interaction. [Stage C implementation and timing](19-terminal-and-simulator.md)

**D — Static Linux distribution.** Independent review accepted `cbd49e18bad916becfa5fea61e9cdf22efc3adbc`. The maintainer's comprehensive gate on the corrected locked x86_64 Linux tree passed in **555.38 s**. The existing Nixpkgs musl toolchain and Crane build now produce the default Linux CLI and daemon as independently installable executables. Permanent post-strip checks verify ELF architecture, reject an interpreter, shared-library dependencies and DWARF, and decode the Cargo-auditable inventory including ring. Nix permits only the output's own store reference. [Package assertions and D6 qualification](20-static-linux-linking.md)

| Native x86_64 candidate measurement, bytes | Dynamic | Static |
| --- | ---: | ---: |
| Standalone CLI / daemon closure | 67,281,488 / 67,147,352 | 18,169,104 / 18,043,592 |
| CLI / daemon executable | 18,029,104 / 17,894,968 | 18,168,616 / 18,043,104 |
| Enabled compressed initrd, shared disabled image | 39,048,240 | 39,105,955 |

Each standalone closure shrank about 73%, each executable grew less than 1%, and the enabled compressed initrd grew **57,715 bytes**. D6 matched both static closure sizes and had zero external runtime store references. Byte-for-byte identity was unverified. A warm edited-source static build passed in **19.03 s**, including 15.82 s in Cargo, with changed help text verified. The initial dynamic build was mostly cached. A comparable cold-build time and a warm dynamic edit were unmeasured. [Stage D measurement conditions](20-static-linux-linking.md#native-x86_64-d1d4-evidence)

## Final implementation inventory

Counts compare tracked files at review 12’s baseline (`91282382b9764406f0b58f84f31d98cc6500a55f`) and the clean Stage E starting revision. Physical lines include blanks and comments. Integration tests, inline test modules, gated declarations and simulator arms count as tests. API docs and their four compile-fail examples count as production. Each fixture file counts once in its host language, including embedded Python and shell in Nix. The checkout grew from 98 files / 19,435 lines to 118 / 22,342, including locks, licenses and documentation. [Original counting boundaries](12-simplification.md#2-current-quantitative-baseline)

| Rust crate | Production, original → final | Tests, original → final |
| --- | ---: | ---: |
| CLI | 1,037 → 1,048 | 1,358 → 1,434 |
| Core | 204 → 202 | 158 → 158 |
| Daemon | 1,202 → 1,200 | 1,586 → 1,682 |
| Protocol | 168 → 163 | 155 → 165 |
| **Total** | **2,611 → 2,613** | **3,257 → 3,439** |

| Other tracked responsibilities | Original → final physical lines |
| --- | ---: |
| Five Cargo manifests | 102 → 102 |
| Root flake (including checks) / Nix packaging and filesets | 163 → 141 / 15 → 139 |
| Shipped NixOS module / Python appender and archive checker | 257 → 257 / 221 → 221 |
| Qualification fixtures under `nix/tests`, including host regressions | 4,120 → 4,819 (final 1,220 Nix, 3,102 Python, 497 shell) |
| Disposable lab configuration and host/guest tools | 754 → 768 (final 186 Nix, 565 Python, 17 nftables) |
| Host qualifier / comparison and ELF inspection helpers | 183 → 222 / 0 → 211 |
| Agent development flake / CI workflow | 49 → 49 / 25 → 25 |
| Markdown at root / in `docs` / in historical `review` | 710 → 820 / 1,174 → 1,202 / 1,519 → 3,005 |

**Dependencies.** Protocol directly uses zeroize. Core adds Iroh, Tokio, rustix and tempfile. The CLI directly uses all five plus clap. The daemon directly uses all except tempfile. Core depends on protocol, and each binary depends on core and protocol. Cargo.lock matches the baseline.

| External packages per executable, distinct name/version pairs | Normal edges | Normal + build edges (review 12) |
| --- | ---: | ---: |
| x86_64 Linux, musl or GNU | 230 | 237 |
| aarch64 Linux, musl | 229 | 236 |
| x86_64 / aarch64 Darwin, CLI | 242 / 241 | 249 / 248 |

Counts use `cargo tree --frozen -p PACKAGE --target TRIPLE -e normal,build --prefix none -f '{p}'` and its `-e normal` counterpart, excluding workspace crates. On x86_64 Linux the normal graph contains 224 indirect-only packages for the CLI and 225 for the daemon. [Dependency baseline](12-simplification.md#9-dependencies-and-static-linking) · [Workspace manifest](../Cargo.toml)

**Outputs.** The flake exports the default CLI and qualifier on x86_64 and aarch64 Linux and Darwin. Both Linux targets also export the static daemon and optional initrd measurement driver. Only x86_64 Linux exports the disposable lab. Darwin builds a native client. The NixOS module is exported separately. [Flake outputs](../flake.nix)

## Remaining justified complexity

- **Authentication and concurrency.** Four crates separate the wire codec, shared identity/transport and process protection, interactive client, and Linux daemon. There are zero first-party trait declarations. Iroh provides authenticated QUIC and untrusted reachability. The daemon grants stream credit after checking the authenticated allowlist. Its accept loop tracks up to 32 workers, one exchange each, and a shutdown watch orders cutoff against acceptance. These bounds apply to application work. Iroh owns additional transport tasks. The CLI fans aggregate status out to four workers and reauthenticates the pinned server after human entry. [Architecture and bounds](../docs/PROTOCOL.md)
- **Secret and local device ownership.** Bounded zeroizing owners, the fixed 282-byte frame, a consuming submission connection and one terminal guard delimit the plaintext lifetime. The concrete unconfigured/systemd backend, synchronous recheck and one permit distinguish admission, delivery and observation. Pinned publisher, socket and device evidence protects the one nonblocking send. Only observed device state supports a positive result. A separate lifetime file lock protects retirement across process death. Unsupported local evidence fails closed and the console stays independent. [Systemd handoff](../docs/SYSTEMD.md) · [Secret handling](../docs/THREAT-MODEL.md#secret-submission)
- **Deployment and qualification.** Identity validation at install and service start, service containment, one static Linux recipe, separate immutable build artifacts and real VM boots each cover a different failure boundary. Quick reuses comprehensive outputs. Installed prior/current generations, pressure, lost-result and real expiry cases establish properties a direct smoke boot cannot show alone. [Qualification contract](../CONTRIBUTING.md#maintainer-qualification)

## Qualification boundary

| Exercised environment | Evidence and limits |
| --- | --- |
| Locked native x86_64 Linux | Real authenticated loopback and two-guest direct VLAN, pin and allowlist rejection, packaged CLI PTYs including immediate cancellation, and actual systemd initrd remote and disconnected console boots. EFI installations verified mounted writable LUKS2 root, active encrypted swap, switch-root and daemon cleanup. SEC-001 includes stock systemd-boot append, failed publication and retained generations. Smoke exercised systemd delivery of a disposable runtime credential. External producers, signed boot and TPM provisioning need their own evidence. [Installed boots](05-encrypted-boot.md) · [Provisioning](08-sec-001-provisioning.md) · [Smoke](16-quick-qualification.md) |
| Retirement and service pressure | Installed interruption and restart preserved the spent request and prevented a second delivery. Both synthetic profiles (2 GiB RAM / 32 MiB Argon2id and 4 GiB / 1 GiB) reached the 64 MiB service ceiling, group OOM and one restart. Console recovery opened root and swap with 56 MiB held in the replacement service and 8 MiB in the control fixture. The sustained reserve and the limiting event were separate observations. [Containment and restart](10-sec-002-containment.md) |
| Public network and ordinary static operation | Earlier installed LAN/cellular runs verified four remote boots and two independent local boots. On both restricted boots, UDP filter counters and journal ordering supported relay-backed submission. Stage D's standalone x86_64 client on Linux Mint 22.3 unlocked unrestricted and relay-only lab installations using aliases without address hints. Both status paths reported relay. A separate disconnected console boot succeeded. Across the three static boots final service cgroup peaks were 3,293,184 / 3,178,496 / 5,029,888 bytes respectively, with zero OOMs or restarts. These are ordinary service measurements. RSS has a different accounting boundary, and the separate dynamic boots cannot isolate allocator effects. [Public-network evidence](06-production-network.md) · [D5 receipts and limits](20-static-linux-linking.md#d5-runtime-evidence) |

D5 did not independently establish the final submission paths, isolate DNS versus HTTPS/Pkarr or address families, or demonstrate direct public NAT traversal. Its manual receipts omit relay-filter counters, exact retirement counts, full guest verification and a builder-to-client or installed-daemon hash comparison. Automated direct and installed checks have their own evidence. [Stage D runtime record](20-static-linux-linking.md#d5-runtime-evidence)

**Intervening macOS remediation.** On Stage D the hosted macOS job passed formatting and Clippy and failed the Cargo test step. Commit `e5bfd088` uses fixed-buffer `F_GETPATH` on Darwin, where an unnamed PTY master can repeatedly return `ERANGE` from `ttyname_r`. The post-open device/inode and foreground checks still apply. The rejection fixture labels each case and makes the slave read-only on Darwin because exclusive mode there can permit reopening. The workflow runs the CLI, core and protocol Cargo checks, excluding the Linux daemon. [Original CI job](https://github.com/peerunlock/peerunlock/actions/runs/46935691833/job/143656645545) · [Remediation commit](https://github.com/peerunlock/peerunlock/commit/e5bfd088b2ce84b30eecabed0dbfb8725e27a269)

The hosted macOS job for `e5bfd088` succeeded on attempt 2 on 2026-12-02. Its required checks covered workspace formatting, all-target Clippy with warnings denied, and locked Cargo tests for the CLI, core and protocol, including the automated PTY regressions. The Ubuntu job also passed. Native Darwin Nix qualification, manual foreground terminal and SSH sessions, and public-network unlocking from macOS remain outstanding. [Successful macOS job](https://github.com/peerunlock/peerunlock/actions/runs/46955768962/job/143743530606)

## Disposition and deferred work

One configured target, explicit human authorization and independent local recovery define the product. Unsupported environments fail closed. Bounded resources, concrete owners, no plaintext queues and truthful outcomes govern the implementation. One Linux packaging strategy uses existing Nixpkgs toolchains, reusable compiled dependencies and two qualification levels. SEC-001, SEC-004 and SEC-005 retain their documented closures. SEC-002 retains the accepted risk of targeted remote denial despite containment and restart. SEC-003 retains the accepted client availability risk from oversized discovery replies. File-based server identities can be copied from boot media. Peer authentication cannot establish boot integrity or physical identity, and application erasure cannot cover transport, kernel or systemd keyring copies. [Threat model](../docs/THREAT-MODEL.md) · [Rejection and terminal dispositions](11-sec-004-005-remediation.md)

At Stage E closure, release still required applicable native macOS and aarch64 Linux qualification, the published stable Nixpkgs baseline and release-time locked run, remaining direct public and controlled relay Ping/Pong coverage, final security/regression review and operator documentation. Physical deployment with independent local recovery remained a separate qualification objective. Distribution of the Stage E binaries required reproducible artifacts, hashes, linked-component and trust-root inventory, applicable third-party licenses/attributions (including musl and ring), and responsibility for rebuilds and redeployment. [Release workflow](../CONTRIBUTING.md#qualify-a-nixpkgs-baseline) · [Distribution obligations](20-static-linux-linking.md#maintenance-and-decision)

Stage E identified no new concrete correctness or security defect or unnecessary production mechanism requiring action. Further build or VM optimization, additional qualification levels, more aggressive stripping, lower daemon memory limits, crate consolidation, terminal redesign, new backend abstractions, dependency replacement, custom Rust toolchains or Fenix, generic Linux initramfs integrations and release automation are deferred pending separate justification and authorization.

At closure the next planned milestone was local discovery and supplemental address hints. The subsequent [listener milestone](22-network-listeners.md) supersedes that plan with explicit direct addressing during outages. Shared client-library extraction and mobile bindings follow the experimental v0.1.0 release. This closure used repository inspection, source counts, frozen dependency trees and existing qualification records. No qualification run was repeated for Stage E. [Roadmap](../ROADMAP.md)
