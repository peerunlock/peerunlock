# Stage C — Terminal interaction and the network test backend

Stage C is complete. It started on clean `main` at `0deee7d64df523dd3785879c315706a5dd3e17e4`, the documentation closure for accepted Stage B implementation `09f5eccdcd3369e0a6f4ea5206cd191e8e18f6de`. The maintainer qualified the Stage C implementation working tree before commit and accepted Stage C after independent source review of revision `697f7171735a42693c4fac66e6a42c26d79b2e8b`.

## One descriptor for entry

Previously the guard saved modes and read bytes on stdin, reopened the tty for prompt output, and repeated the foreground check, name lookup, open and verification on interactive stderr. That second lookup accepted a controlling-terminal alias on stderr. The guard now owns one read/write file, the saved modes and the restoration flag. Selection performs one tty name lookup and one open even with interactive stderr. Every subsequent terminal operation uses the selected file. This removes the split input/output lifetime and the second path lookup while retaining the bounded editor. The production terminal module went from 186 to 184 physical lines, including the additional flush described below. [Terminal guard](../crates/cli/src/terminal.rs)

Stdin must be readable. Its filesystem device and inode and the caller's foreground process group must match the opened file. The same check applies directly to interactive stderr. A read-only stdin on an ordinary slave works when the node can be reopened read/write. A foreground local terminal or an allocated SSH PTY supplies the expected arrangement. Stdout can be redirected, and stderr can be the same terminal node, a file or a pipe. A different terminal node on interactive stderr, including `2>/dev/tty` with ordinary slave stdin, fails before the identity or prompt. Input from a file, pipe, PTY master, detached or background job, write-only descriptor or a node that cannot be reopened also fails. Terminal setup diagnostics now describe these prerequisites. [User flow](../docs/USER-FLOWS.md#2-unlocking)

An unconditional open of `/dev/tty` would lose the association with stdin. Requiring an existing read/write fd 0 would lose read-only stdin and still require distinguishing a master from a slave. Both Linux and XNU have a controller-side exception to the ordinary foreground-group ioctl. Two tty fds or two matching process-group values are insufficient. The post-open comparison covers pathname substitution. Reopening a PTY multiplexer creates a fresh master without the required group, and XNU also rejects reopening a busy fixed master. Rustix on Linux uses procfs for the name lookup and on macOS calls libc's `ttyname_r`. This is a source assessment for Darwin. The exercised platform was Linux. [Linux job control](https://github.com/gregkh/linux/blob/v6.18.64/drivers/tty/tty_jobctrl.c) · [XNU PTY driver](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/tty_dev.c) · [XNU terminal ioctls](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/tty.c)

The guard verifies hidden noncanonical mode before writing the authenticated status peer ID or prompt. Its zeroizing 64-byte scratch space and preallocated 255-byte input accept non-UTF-8 bytes, erase one byte on Backspace/DEL, cancel on Ctrl-C/Ctrl-D, and drain an oversized entry with echo off. A valid entry reaches the second connection only after checked restoration and a successful closing newline. The client reauthenticates to the retained pin and makes one submission. Setup, prompt failure, rejected input and pre-submission cancellation have no secret-bearing request. No password library or new secret representation was needed. [Client entry](../crates/cli/src/main.rs) · [Secret ownership](../crates/cli/src/secret.rs) · [Authenticated PTY tests](../crates/cli/tests/unlock.rs)

## The intermittent newline assertion

Investigating this assertion during simplification uncovered a passphrase exposure on cancellation. The correction adds SEC-005 hardening by flushing queued input before restoring echo.

The A4.2 assertion compared a nonblocking master snapshot with CRLF after child exit. Its failure log omitted the bytes and the signal case. With the original production code and a more informative assertion, ten new failures showed exactly CRLF **followed by the disposable prefix**. Seven were SIGHUP, two SIGINT and one SIGTERM. The child exited with the cancellation code and the saved terminal settings matched before the output check. The newline was present. The original single A4.2 incident cannot be attributed individually from its log. [A4.2 record](16-quick-qualification.md#validation-boundary)

A completed Linux PTY master write can leave input in the driver's flip buffer, awaiting the line discipline. An immediately delivered signal drops the prompt future and runs its guard. In Linux 6.18.64 the `TCSAFLUSH` termios path flushes the line discipline. Bytes still upstream can reach it after echo returns. This accounts for the observed output and exposes already-written input on cancellation. The guard now calls checked `tcflush(TCIFLUSH)` while echo is still off. The Linux input-flush ioctl flushes the driver buffer before dispatching to the line discipline. The existing flushing restore, mode readback and checked prompt completion follow. Input arriving after cleanup, device destruction and SIGKILL remain outside the guarantee. [PTY write](https://github.com/gregkh/linux/blob/v6.18.64/drivers/tty/pty.c#L118) · [Termios change](https://github.com/gregkh/linux/blob/v6.18.64/drivers/tty/tty_ioctl.c#L497) · [Input flush](https://github.com/gregkh/linux/blob/v6.18.64/drivers/tty/tty_io.c#L2787)

The fixture preserves the ordering that exposed the defect. It writes the prefix at the verified hidden prompt and signals immediately. After child exit and mode readback, a public marker line sent through the master follows all preceding input. The fixture requires the exact prompt newline followed by the marker's echo, reads the marker line back from the slave, and checks for extra output. A split read is allowed. An echoed prefix, residual input, missing newline, incorrect modes or an unexpected submission still fails. The fixture adds no sleep, timeout extension or automatic retry.

| Prebuilt filtered Linux PTY run | Invocations | Concurrency | Failures | Wall seconds |
| --- | ---: | ---: | ---: | ---: |
| Starting executable and original assertion | 24 | 4 | 0 | 4.246 |
| Original production code, diagnostic assertion | 64 | 8 | 10 | 4.713 |
| Checked input flush, intermediate output collection | 64 | 8 | 0 | 5.958 |
| Mutation removing only the explicit flush, echoed marker | 24 | 8 | 4 | 1.842 |
| Final implementation, echoed marker | 24 | 8 | 0 | 1.992 |

Each invocation ran the named test once, with its own session, disposable PTY, CLI children and authenticated loopback server. The harness used eight available CPUs on unprivileged x86_64 Linux 6.18.64. The bounded runs, kernel operations and negative control establish the observed failure mechanism. Passing runs alone cannot establish safety for every possible delivery order or terminal driver.

## Simulator and transaction ownership

The adapter previously mixed systemd dispatch with simulated publisher namespaces, generated IDs, an active ID, a secret comparator, automatic publication transitions, an override result and a custom destructor for unfinished attempts. Network tests now set the visible status and public ID directly. Acceptance checks eligibility and ID, tries one permit without waiting, spends the visible request and increments one counter. An optional one-shot holds the observation and supplies its result. Ungated completion reports `ObservedUnlocked`. The fixture receives no passphrase. Its observation owns only the permit and optional receiver. Moving these into the result future gives normal completion, timeout and task destruction the same release path. There is no destructor that rewrites the publication. The two-second fixture deadline still exercises the worker's actual timeout path. [Test-only simulator](../crates/daemon/src/backend/simulator.rs) · [Adapter](../crates/daemon/src/backend.rs)

The loopback tests still authenticate real peers, enforce admission and FIN, reject malformed frames, and saturate and recover the 32-worker pool. Competing authorized clients race the same ID. With the winner held, ping and status finish, an eligible replacement gets an immediate busy response, and the count stays fixed. Fresh acceptance is checked after release, timeout and during response drain. Shutdown tests exercise cutoff, grace completion and forced termination. A temporary two-permit mutation failed the competing-client test in 0.170 s with `ObservedUnlocked` where the client required `Busy`. The systemd tracker, on-disk retirement and Unix datagram tests exercise actual byte delivery, validation and permit release on worker abort. [Transport interleavings](../crates/daemon/src/network/tests.rs) · [Systemd tests](../crates/daemon/src/systemd/tests.rs)

Production still dispatches to unconfigured or systemd. Stage B retains its non-waiting transaction permit, single handoff, secret-free observation, release before response drain and independent durable retirement. Matching builds still use the eight consecutive results, `peerunlock/1`, canonical encoding and the 282-byte frame. Stage C runtime behavior changes are confined to terminal selection, its diagnostics and input flushing. [Stage B ownership and wire assignments](18-concurrency-and-protocol.md)

Repository-wide reference checks found no consumer of the core ALPN re-export or the protocol's `MAX_PAYLOAD` alias. Callers use the protocol ALPN and directional frame limits. CLI tests use Tokio process APIs and need no direct `io-util` feature declaration. These three unpublished declarations and an unnecessary discard of the unconfigured backend's arguments were removed. Both dependency locks are unchanged.

## Source size

Physical Rust lines include comments and blanks. The split follows Stage B, counting integration tests, test modules and individually gated simulator arms as test code. API documentation counts as production. [Stage B baseline](18-concurrency-and-protocol.md#source-size)

| Crate | Production before → after | Test before → after |
| --- | ---: | ---: |
| CLI | 1,045 → 1,043 | 1,395 → 1,411 |
| Core | 204 → 202 | 158 → 158 |
| Daemon | 1,203 → 1,200 | 1,797 → 1,682 |
| Protocol | 164 → 163 | 165 → 165 |
| **Workspace** | **2,616 → 2,608 (−8)** | **3,515 → 3,416 (−99)** |

The mixed backend adapter went from 203 to 71 lines, plus 63 in the new test-only module. Daemon network tests went from 652 to 603 lines. The CLI integration file went from 630 to 646 lines including ordered PTY collection, read/write stdin and alias rejection.

## Local validation

Wall times use existing development artifacts. The 69 distinct workspace tests count the six private-session PTY tests and one process-hardening test once each.

| Command or fixture | Result | Seconds |
| --- | --- | ---: |
| `cargo fmt --all -- --check` | Pass | 0.264 |
| `cargo build --locked --workspace --all-targets` | Pass | 3.506 |
| `cargo test --locked --workspace` | 69 unit/integration tests and 4 compile-fail doctests passed, 0 failed or ignored | 12.960 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Pass | 0.882 |
| `cargo audit` | 368 locked dependencies, 0 vulnerabilities, 2 allowed warnings | 1.058 |
| Prebuilt CLI `pty::` and daemon `network::tests::` filters | 6 and 16 passed respectively | 5.374 / 6.120 |
| `python3 -B nix/tests/qualify.py -v` | 15 passed, 1 skipped because GNU cpio was unavailable | 5.208 |
| Smoke syntax | Tree-sitter parsed the Nix file. Python compiled the driver and both helpers. Bash parsed both embedded shell bodies with fixture substitutions. | 0.053 |
| `git diff --check` | Pass | |

An intermediate build caught a stale call to the removed simulator generator. An intermediate workspace run caught the old expected pipe-input diagnostic. Both were corrected before the reported passing checks. RustSec revision `8b46c1ad6c00f8bf237b4b12a64652364eb3b2e8` reported the previously reviewed unmaintained `chrono 0.4.45` (RUSTSEC-2026-0543) and yanked `sha2 0.11.2`. [Advisory disposition](10-sec-002-containment.md)

## Smoke fixture and maintainer qualification

The Stage B smoke log recorded stage-2 dhcpcd waiting for carrier on `eth0` at guest time 8.624885 s and timing out at 38.642891 s. The smoke server now sets `networking.useDHCP = false`. Its initrd has its own explicit static VLAN configuration. The driver reaches stage 2 through the test backdoor. The client, production module and installed fixtures retain their networking. The driver still disconnects both server links for the manual boot, waits for the stock hidden console prompt, and verifies switch-root, multi-user.target, the encrypted root and swap, retirement history and daemon cleanup. [Smoke config](../nix/tests/smoke.nix) · [Boot driver](../nix/tests/smoke.py) · [Locked NixOS DHCP selection](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/services/networking/dhcpcd.nix#L19)

The maintainer's authoritative locked x86_64 Linux `nix flake check -L` passed all 14 applicable checks in 798.24 seconds. Stage B's comprehensive run took 548 seconds. The cause of the longer Stage C runtime was unmeasured.

| Smoke driver interval (locked x86_64 Linux) | Stage B | Stage C |
| --- | ---: | ---: |
| Server startup to authenticated pending | 7.533 s | 6.499 s |
| Remote unlock through verified boot | 12.407 s | 7.440 s |
| Offline startup to stock console | 5.237 s | 4.218 s |
| Manual unlock through verified boot | 35.050 s | 5.536 s |
| Whole driver | 85.40 s | Unreported |

Both smoke boots passed the assertions for encrypted root, encrypted swap, `multi-user.target`, daemon and listener cleanup, and retirement. Manual unlock through verified boot took 29.514 seconds less than in Stage B. The final manual verification completed at driver time 48.45 seconds.

Local tests used disposable PTYs, loopback peers and synthetic tracker inputs. Native console and SSH sessions remain untested here. Native macOS and published stable Nixpkgs qualification remain outstanding for release. [Qualification workflow](../CONTRIBUTING.md#maintainer-qualification)
