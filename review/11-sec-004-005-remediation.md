# SEC-004 and SEC-005 remediation

**SEC-004 and SEC-005 are closed.** The maintainer completed source review of `a8782f5802d4560fbac4c8065b7b8849fa6a76bf` and accepted both corrections.

The worktree started clean on `main` at `050230b374d336909fd24c9413d8ff7eb6a6c9dd`. SEC-001 remains closed, SEC-002 mitigated and qualified, and the SEC-003 residual risk accepted for experimental v0.1.0. [Original findings](07-security-review.md)

## SEC-004 — Unlock rejections

`Tracker::accept` inferred active work from any retirement entry when a scan found no eligible publication on an unmapped target. Retirement precedes final validation and delivery. An entry can therefore survive a failed handoff, requester exit or daemon restart. Production acceptance also treated every mutex error as contention. The test simulator has an explicit active attempt and still returns `Busy` for it.

| Systemd submission evidence | Result | CLI exit |
| --- | --- | --- |
| Eligible publication, matching ID and supported bytes | Retire, revalidate and send once, then observe | Depends on observation |
| Eligible publication, different ID | `Stale` (2) | 4 |
| No eligible publication, including one already consumed or a target already mapped | `NoPending` (3) | 4 |
| Acceptance mutex would block, including during status or outcome observation | `Busy` (4) | 4 |
| Poisoned mutex, validation error or failed local operation | `Unavailable` (5) | 4 |

The same mutex serializes acceptance. NUL rejection precedes retirement, and the final requester and socket checks still precede the single datagram. A post-handoff mapping observation reports 7 (exit 0, cause unknown), a newly validated request reports 8 (exit 7), and an inconclusive or lost outcome exits 5. At status, no eligible request exits 1 before prompting. The wire discriminants, framing, ALPN and CLI exit codes retain their existing values. An older daemon can still send code 4 for retirement, and an older client still uses its original text for that code. [Daemon acceptance](../crates/daemon/src/systemd.rs) · [Protocol and results](../docs/PROTOCOL.md#acceptance-duplicates-and-results)

The new withdrawal regression failed against the original daemon with `Busy` where it expected `NoPending`. The fixture now checks the failed final recheck, a later withdrawal with unrelated history, and restart after requester exit. Real Unix datagram queues and the on-disk record verify zero additional deliveries and byte-for-byte history preservation. Related cases cover empty history, a still-visible consumed publication, a fresh ID and a mapped target. A held mutex with no submission and a poisoned mutex exercise both lock errors. [Tracker regressions](../crates/daemon/src/systemd/tests.rs) · [Lock regression](../crates/daemon/src/systemd/target.rs)

The existing runtime and installed VM fixtures now expect the corrected rejection after retirement. The last-try case releases a held CLI prompt after the failed requester exits. Renewal, queued delivery, lost-result exit 5, restart history and independent console recovery retain their existing checks. [Runtime scenarios](../nix/tests/unlock.nix) · [Installed restart](../nix/tests/restart-boot.py) · [Guest CLI assertions](../nix/tests/unlock-fixture.py)

## SEC-005 — Passphrase terminal

The CLI previously wrote the authenticated ID and prompt to stderr while hiding echo and reading on stdin. It now passes the status connection's authenticated peer ID to the terminal guard after closing that connection. The guard requires readable foreground stdin, reopens its terminal for output, and checks the filesystem device and inode plus the foreground process group on both descriptors. It applies the same association check to interactive stderr. A PTY master can report its slave's group, which is why verifying the reopened node matters. [Client status](../crates/cli/src/network.rs) · [Unlock command](../crates/cli/src/main.rs) · [Terminal guard](../crates/cli/src/terminal.rs) · [Linux job control](https://github.com/torvalds/linux/blob/v6.18/drivers/tty/tty_jobctrl.c) · [Darwin PTY driver](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/tty_dev.c)

Foreground local and allocated SSH terminals support a matching interactive stderr or diagnostics captured in a pipe or file. The guard verifies echo is off before displaying either the ID or prompt, restores and checks the saved modes after entry, and finishes with a newline on the prompt terminal. Dropping the input future also runs cleanup. Setup, prompt output and restoration errors abort submission. A hangup can prevent cleanup and SIGKILL can bypass it. [Supported arrangements](../docs/USER-FLOWS.md#2-unlocking) · [Secret handling](../docs/THREAT-MODEL.md#secret-submission)

The two-PTY regression failed against the original interaction when the second PTY received the authenticated identity. With the correction it receives only the rejection, both terminals retain their settings, and the authenticated fixture sees only the status connection. The same harness checks redirected diagnostics and numerical exits, the controlling-terminal alias, background and detached processes, unavailable output, echo at the visible prompt, exact input bytes, overflow, cancellation, all three handled signals and hangup. The 255-byte zeroizing input bound, single submission and explicit fresh entry for any retry still apply. The retained pin governs the fresh submission connection even after an enrollment change. [Authenticated CLI and PTY regressions](../crates/cli/tests/unlock.rs)

The simplification pass will investigate whether the CLI can preserve these guarantees with less first-party terminal-management code. [Roadmap follow-up](../ROADMAP.md#4-first-experimental-release)

## Qualification

On x86_64 Linux, `cargo fmt --all -- --check`, `cargo build --locked --workspace --all-targets`, `cargo test --locked --workspace`, `cargo clippy --locked --workspace --all-targets -- -D warnings` and `git diff --check` passed. The suite passed 65 distinct unit/integration tests and four compile-fail doctests, with zero failures or ignored tests. Six PTY tests and the core-hardening test each re-execute in an isolated child. These runs exercised authenticated loopback and synthetic local fixtures.

`cargo audit` exited 0 against RustSec database `de4a3c7e9234de943aab02d2def9a317873c6dc4`. It reported zero vulnerabilities and the two previously investigated warnings for unmaintained `chrono 0.4.45` (RUSTSEC-2026-0543) and yanked `sha2 0.11.2`. The locked dependency trees show `chrono` only in the all-target daemon tree and `sha2` via `ed25519-dalek` on Linux. The dependency lock is identical to the starting revision. [Prior advisory disposition](10-sec-002-containment.md)

The maintainer reported that the authoritative root `nix flake check` passed for the remediation. That run satisfies the locked-baseline automated qualification requirement. The shared checkout still held the fixes as a working-tree diff when the result was recorded. The existing package and workspace checks include the Cargo regressions, and the Linux VM checks cover the guest expectations. For package diagnosis use `nix build --no-write-lock-file --no-link -L .#peerunlock .#peerunlockd`.

Native macOS remains unqualified. The agent's local run also excluded Nix, privileged VMs, encrypted devices and SSH. The changes leave the basis for the recorded Stage A and Stage B measurements intact. [Qualification workflow](../CONTRIBUTING.md#maintainer-qualification)
