# Milestone 2.3 local unlocking review

Base commit `fb08f2597fc9c3671cc675687cdb6878735b1d67`. The opt-in Linux backend delivers a single interactive passphrase to one systemd request. The maintainer reported that the Linux `nix flake check` passed after the test-driver restart fix, qualifying runtime LUKS2 decryption and systemd passphrase reuse. Encrypted-root boot is a separate Milestone 3 gate.

## Change inventory

| Files | Responsibility |
| --- | --- |
| `crates/daemon/src/main.rs`, `backend.rs`, `network.rs` | Require a complete local target configuration, retain unavailable and simulated modes, dispatch one serialized handoff, observe results on a bounded deadline. |
| `crates/daemon/src/systemd.rs` | Single target, random ID continuity, per-boot retirement, revalidation, datagram delivery, reconciliation and polling. |
| `crates/daemon/src/systemd/{request,target}.rs` | Verify the publisher, request, socket, device identity and directly backed LUKS2 mapping. |
| `crates/protocol/src/lib.rs`, `crates/core/src/network.rs` | Add three result values and separate submission, observation and client wait budgets. |
| `crates/core/src/lib.rs`, `crates/cli/src/{main,network}.rs` | Fail closed on process hardening failure, wait for and report the new outcomes. |
| `crates/daemon/src/systemd/tests.rs`, `crates/daemon/tests/commands.rs`, `crates/cli/tests/{network,unlock}.rs` | Local handoff fixtures, configuration rejection, PTY outcomes and rejection of unknown result values. |
| `crates/daemon/Cargo.toml`, `Cargo.lock` | Direct use of existing rustix and zeroize versions. |
| `flake.nix`, `nix/tests/{unlock.nix,unlock-fixture.py}` | Two independent Linux-only package checks with disposable LUKS2 volumes, direct routing and PTY interaction. |
| `README.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `docs/{SYSTEMD,PROTOCOL,THREAT-MODEL,USER-FLOWS}.md` | Configuration, scope, protocol, operational limits, cache policy and qualification. |

## Security and implementation decisions

The compatibility baseline is systemd v262.2 in pinned nixpkgs. Its agent needs a root datagram sender for the system-wide cryptsetup process. It publishes a completed regular file by rename, keeps it open across its receive loop, accepts the first usable reply and withdraws the file. The password reader accepts NUL-separated strings. Its positive-reply path can populate the kernel's password cache before checking correctness. The five nixpkgs patches listed in the pinned derivation concern mounts, zoneinfo, search paths and usr layout. Its post-fixup also wraps the public cryptsetup executable. The VM launches the public wrapper and pins the underlying executable inode, with an independent procfs assertion. Source references and the precise supported attach invocation are in the [backend document](../docs/SYSTEMD.md).

`--luks-uuid UUID --mapping NAME --systemd-cryptsetup PATH` selects a single target. Startup checks the by-UUID block node and primary LUKS2 header. Discovery matches the whole request ID and validates monotonic expiry, trusted directory, file and socket, process credentials, executable, argv, PID/start ticks and descriptor ownership. Procfs supplies different identities for the socket's directory entry and kernel socket. Both are checked. A second full scan and final link, change-time and expiration checks precede the send. Kernel-pinned file descriptors avoid another pathname resolution at send time. Ordinary scans suffice for one human-driven target and also run during local result observation. File, directory, process, table and time bounds apply.

Random 16-byte IDs are scoped to the recognized publication and daemon lifetime. The target mutex covers validation, retirement and the local handoff. Contending workers use a nonblocking lock. On a successful handoff the observer owns only an Arc and a public ID. A new request can supersede a previous observer. A lost waiter cannot reopen the slot. A per-boot 28-byte record holds the consumed request and socket numbers plus requester PID and start ticks. Its exclusive lock survives for the daemon's lifetime. The guarded file survives process exit. A short record or write error fails closed. Local recovery is preferable to guessing after an ambiguous handoff.

There is one zeroizing allocation for the local response (at most 257 bytes). NUL input is rejected before this allocation. The borrowed passphrase is copied verbatim between the positive marker and the single string terminator. The response drops on return from the one nonblocking send. The network frame drops before waiting. The backend never handles a second volume's passphrase or retries a submission. Cache configuration stays with systemd. A configured cache may temporarily expose the password to other permitted keyring users and unlock other volumes.

On Linux both binaries lower both core limits to zero and disable dumpability before loading the private identity. The resource limit alone does not protect against a piped Linux core handler. Other supported Unix clients use the resource limit only. Neither ordinary drop cleanup nor these controls erase copies outside PeerUnlock.

Wire codes 7, 8 and 9 mean observed target unlocked, new eligible request, and unsupported passphrase respectively. CLI exits are 6, 7 and 4. The 282-byte secret frame, previous discriminants, allowlist, stream admission and independent authenticated connections are preserved. A posted datagram, disappearing file or failed service cannot establish which passphrase opened the volume. Systemd never generates attributed success or confirmed incorrect via this backend. Ambiguous completion times out as unknown. See [wire vectors and deadlines](../docs/PROTOCOL.md).

## Dependencies and advisories

No crate or version was added to the lockfile. Rustix 1.1.6 supplies safe descriptor operations, Linux nonblocking getrandom, CLOCK_MONOTONIC and process hardening, using the existing fs/process features and the rand/time features. This Bytecode Alliance crate supports Apache-2.0, Apache-2.0 with LLVM exception, or MIT licensing. RustCrypto zeroize 1.9.2 uses its existing alloc support and Apache-2.0 or MIT license. The standard library supplies connected Unix datagrams and file locking. No new native build tool, cryptsetup binding or systemd binding is needed. The machine-test guest helper uses the pinned nixpkgs Python pexpect package to drive the packaged CLI and local tty agent. [rustix](https://github.com/bytecodealliance/rustix) · [zeroize](https://github.com/RustCrypto/utils/tree/master/zeroize)

cargo-audit 0.22.2 exited 0 after scanning 368 locked crates against 1,586 RustSec advisories at revision `cbbe53a6d754094041295d302326c25d162960e6` dated 2026-11-28. It reported no vulnerabilities and one informational unmaintained warning for chrono 0.4.45. The all-target inverse tree includes Iroh → netwatch → chrono and netwatch → wmi → chrono. The native Linux inverse tree is empty. No advisory was suppressed. This live scan is separate from reproducible Nix qualification. [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)

## Development evidence

The unprivileged suite exercises actual temporary Unix datagrams, a real Linux socket-table row, synthetic procfs and sysfs, temporary request files, fixed wire vectors, two-client contention and revocation on authenticated loopback, PTY cancellation, byte handling and a child process's core settings. The local fixtures test absence, ambiguity, expiry, malformed data, permissions, socket rebinding, requester replacement, independent ID lifetimes, consumed records after restart, renewal, unknown observations and late device state. They model local state transitions independently of a network waiter. The sysfs evidence and primary-header tests use ordinary fixture files.

On x86_64 Linux with Rust 1.99.1 the following passed:

- `cargo fmt --all -- --check`
- `cargo clippy --locked --workspace --all-targets -- -D warnings`
- `cargo build --locked --workspace`
- `cargo test --locked --workspace` (60 tests including doctests)
- `git diff --check`

The guest Python helper and both driver branches also passed Python syntax parsing with placeholder Nix interpolations. During development the extended result enum caught an obsolete “unknown code 7” test vector. It now uses code 10 and still checks that an unsupported response or missing FIN yields an unknown outcome without retransmission. The pinned publisher's double slash before the socket basename is covered by the temporary datagram fixture and the kernel-row test.

No Nix command, privileged guest, real decryption, root filesystem unlocking, initrd, TPM or public-network test was run by the agent.

The maintainer's first cache-enabled VM run reached both pending prompts, confirmed the requester's executable inode and logged the daemon's bound endpoint. The last outstanding driver command was `systemctl restart peerunlock-test`. On a controlling tty, systemctl 262.2 can launch a password agent while system-wide disk prompts are live. The fixture now queues noninteractive restarts and gives the replacement invocation 30 seconds to bind. Disk-service activation after a response has a separate 90-second wait. That run supplied no submission or decryption result.

## Maintainer qualification

On a native Linux Nix builder with KVM, from the repository root:

```sh
nix build .#peerunlock
nix build .#peerunlockd
nix build -L ".#checks.$(uname -m)-linux.connectivity"
nix build -L ".#checks.$(uname -m)-linux.unlock"
nix build -L ".#checks.$(uname -m)-linux.unlock-cache"
nix flake check -L
```

Both unlock checks boot an isolated client and server. The server initializes two blank secondary virtio disks in the VM, independently of its root filesystem, installs distinct plaintext markers inside the two mappings and closes them. Fixture passphrases are derived in guest memory from public disposable setup data. The fixture probes both the expected dm/slave relationship and readable marker after decryption. The cache-disabled check covers denial, revocation between observations and submission, cancellation, bad input, renewal, rejection of a held stale request, correct input, independent local tty-agent recovery and a held remote interaction overtaken by local completion. The cache-enabled check starts both prompts, uses one shared disposable passphrase and requires both volumes to decrypt after exactly one remote interaction for the configured target. It sends nothing to the second prompt. Both tests close all mappings.

Both VM checks passed with systemd 262.2. With caching disabled, the unrelated volume stayed locked until the local agent answered. With caching enabled, one remote submission sufficed for both mappings to yield their expected plaintext. The passing run exercised the 1/60/70-second handoff, observation and client wait budgets. Individual timings and margin for slower LUKS settings remain unrecorded. Forced observation timeout and cryptsetup service failure were still open at Milestone 2.3. The maintainer subsequently qualified both in the runtime VM and completed installed encrypted boot, including shared-passphrase root and swap and local recovery. [Milestone 3.2 qualification](05-encrypted-boot.md)
