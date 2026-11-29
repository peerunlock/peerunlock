# Milestone 2.2 implementation review

Base commit `40e06946102bc703a620147aaa85cc9c9497f4e7`. The Linux CLI
can submit an interactive passphrase bound to one observed request. The
production daemon rejects a direct unlock with backend unavailable. Only
the test build has a local state machine capable of accepting an attempt.

## Change inventory

| Files | Change |
| --- | --- |
| `crates/protocol/src/lib.rs` | Borrowed UnlockRequest, public typed result, exact-layout encoding, limits and wire tests. |
| `crates/core/src/network.rs` | Direction-specific limits, zeroizing receive owner, complete-frame validation and backend deadline. |
| `crates/cli/src/{main,lib,network,secret,terminal}.rs` | Single-target command, retained pin, split exchanges, hidden byte input, cancellation and outcome reporting. |
| `crates/daemon/src/{main,network,backend}.rs` | Authorized dispatch, bounded backend completion, single-use IDs and a gated test-only simulator. |
| `crates/cli/tests/{network,unlock}.rs`, `crates/daemon/src/network/tests.rs` | Linux PTY, CLI processes, synthetic peers, independent authorized clients, interrupted exchanges and local lifetimes. |
| `crates/{cli,protocol}/Cargo.toml`, `Cargo.lock` | Direct access to existing libraries and feature selection. No crate version changed. |
| `nix/tests/connectivity.nix`, `CONTRIBUTING.md` | Packaged-client coverage of unavailable status and exit before input. |
| `README.md`, `ROADMAP.md`, `docs/{PROTOCOL,THREAT-MODEL,USER-FLOWS}.md`, this review | Implemented behavior, wire vectors, residual risks, qualification and remaining work. |

## Wire and ownership decisions

UnlockRequest is the definite CBOR array `[4, bstr(16), bstr(256)]`.
The secret field contains a one-byte length followed by the exact passphrase
and zero padding to the end of its 255-byte slot.
UnlockResult is `[5, code]`, where 0–6 mean unlocked, incorrect, stale, no
pending request, busy, unavailable/local failure and unknown. The maximum
payload/frame is 278/282 bytes. The client's result reader retains the
20-byte public payload ceiling. Each direction requires exactly one frame
and FIN. Existing public vectors, ALPN and 1 KiB receive windows still apply.
See [protocol vectors and deadlines](../docs/PROTOCOL.md).

The status connection closes before human input. Both connections use the
same retained address and identity. Tokio signal listeners cover both phases.
A failure during preparation exits 1. A lost or invalid result after writing
may have started exits 5. The submission method consumes the admitted stream
and the passphrase, so its caller cannot invoke the operation twice on those
values. There is no retry loop or background password read.

Rustix termios and direct file-descriptor reads avoid an unbounded password
string and the kernel's canonical-line truncation. A 64-byte zeroizing scratch
buffer feeds a 255-byte preallocated vector. Terminal setup requires a tty
on stdin. Nonblocking raw input allows the same task to cancel the prompt and
restore the terminal with a drop guard. During idle input it yields on a
40 ms timer. Input, editing, cancellation, overflow and exit codes are specified
in [user flows](../docs/USER-FLOWS.md#2-unlocking).

The passphrase wrapper owns the input vector. Encoding makes one copy into
a preallocated zeroizing frame and drops the input vector before network I/O.
QUIC receives the entire 282-byte frame in one application write. The frame
drops on completion, cancellation or timeout, before the result wait. On
receive, one length-checked zeroizing allocation owns the payload, including a
partially received or malformed secret. The decoder copies the public ID
and lends the secret slice to local acceptance. The daemon drops the frame
before awaiting completion. There is no lifetime tied to the transport in the
backend API. Errors carry no input bytes. Zeroization and terminal restoration
depend on ordinary cleanup. Terminal, allocator, transport, OS and crash-dump
copies remain outside this guarantee. See [secret handling](../docs/THREAT-MODEL.md#secret-submission-in-milestone-22).

The simulator's mutex covers request changes, current-ID validation and local
handoff. Its completion handle owns only the state reference, public ID,
modeled outcome and an optional test gate. A busy target rejects immediately.
An incorrect attempt rotates the ID and success removes it. An interrupted
completion invalidates continuity, and a replacement survives a late result.
No synchronous mutex guard crosses an await. The 32-worker cap bounds
partially received secrets. Only one complete attempt can occupy the target.

## Dependencies and advisory review

- The CLI reuses rustix 1.1.6, maintained in the Bytecode Alliance project.
  Its existing std/fs/process selection gains termios and event. PTY support
  is a dev feature. These are safe Rust system-call bindings using the existing
  Linux raw or platform libc backend. They add no terminal C library or native
  build tool. The crate permits MIT, Apache-2.0 or Apache-2.0 with LLVM exception.
  [Upstream rustix](https://github.com/bytecodealliance/rustix)
- The CLI and protocol crates directly use RustCrypto zeroize 1.9.2, already used by core.
  Its default alloc feature covers vectors and spare capacity on drop.
  The workspace already unifies derive through other dependencies. This change
  adds no derive usage or native build. License is Apache-2.0 or MIT.
  [RustCrypto utilities](https://github.com/RustCrypto/utils)
- The existing MIT-licensed Tokio 1.54.1 runtime supplies signal and select
  support in the client. Process and io-util support drives subprocess tests.
  These feature selections introduce no new package or native build dependency.
  [Tokio](https://github.com/tokio-rs/tokio)
- Considered minicbor's slice-oriented codec. All accepted messages now have
  fixed CBOR layouts. The unlock decoder checks the literal byte-string
  header, inner length and canonical zero padding, then borrows the passphrase
  from the frame. There is no general-purpose CBOR parser or object tree.
  [minicbor](https://github.com/twittner/minicbor)

On 2026-11-29, cargo-audit 0.22.2 fetched RustSec revision
`3eebb903ba6c43f60c57dc0e15fa61eef06231d1` (2026-11-28). It scanned 368
locked crates with 1,571 advisories, exited 0 and reported zero vulnerabilities
and one informational unmaintained warning for chrono 0.4.45.
`cargo tree --locked --target all -i chrono` and the Windows target tree show
Iroh 1.5.0 → netwatch 0.20.2 → chrono, and netwatch → wmi 0.18.4 → chrono.
Both edges into this part of netwatch are Windows-specific. The native Linux
inverse tree is empty. Both the baseline and changed lockfile yielded the same
warning. The live scan is separate from Nix qualification.
[RustSec advisory RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)

## Qualification and remaining work

The maintainer reported that `nix flake check` passed for the fixed-size
unlock frame revision. On Linux this gate includes both packaged binaries
and the two-guest connectivity test.

Development checks on x86_64 Linux passed with Rust 1.99.1. Formatting
(`cargo fmt --all -- --check`), Clippy
(`cargo clippy --locked --workspace --all-targets -- -D warnings`), the locked
workspace build (`cargo build --locked --workspace`), all 49 workspace tests
including doctests (`cargo test --locked --workspace`) and `git diff --check`
passed. Tests used disposable credentials and direct loopback endpoints.
The workspace tests cover uniform 282-byte frame sizes at all 255 accepted lengths,
trailing NUL preservation, rejection of malformed padding before local acceptance,
wire-direction and FIN failures, non-Debug secret types, authorized delivery,
two-client contention, withdrawal and replacement, duplicate and post-success
rejection, restart, revocation, timeout, lost result and worker recovery.
Linux PTY tests exercise the built CLI, pin changes during entry, echo and
restoration, byte preservation, cancellation before and after writing, EOF,
overflow, pipe rejection and exit codes.

The original restart fixture failed to rebind its previous UDP port in one
of 80 local runs. Each daemon lifetime now binds an OS-assigned loopback port
using the same server key. The fixture passed 30 sequential runs and 200 runs
across four concurrent processes. The packaged VM test covers a service
restart on a fixed direct address.

Before the fixed-frame revision, a separate disposable process-level run connected the Cargo-built CLI to the
daemon's test-only backend on loopback. The driver typed two different entries
through a PTY. The first returned confirmed incorrect (exit 3). A second
invocation observed the new request ID and received confirmed simulated unlock
(exit 0). The simulator recorded two accepted attempts and no pending request
after completion.

The maintainer owns the package builds and two-guest NixOS test on a native
Linux Nix builder with KVM. Run from the project root.

```sh
nix build .#peerunlock
nix build .#peerunlockd
nix build -L ".#checks.$(uname -m)-linux.connectivity"
nix flake check -L
```

Milestone 2.3 must recognize a particular systemd password request for the
configured target, issue fresh production IDs across same-boot daemon restarts,
revalidate and deliver locally, and verify the device and this attempt's
outcome. It must handle concurrent console completion, multiple candidates
and operations still active after timeout. Unknown attribution must remain
unknown. Qualification of real disk behavior belongs in isolated encrypted
VMs. Neither Nix qualification nor real-device, initrd or public relay
testing was performed for this milestone in the agent environment.
