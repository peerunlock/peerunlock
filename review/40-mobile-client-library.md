# Review 40 — Shared PeerUnlock client library

The CLI and the mobile UniFFI binding both use the `peerunlock-client` Rust library for authenticated client transactions. The Android handoff is a native archive for `arm64-v8a` and `x86_64` with generated Kotlin and notices. Both release libraries cross-linked on Linux and the Kotlin interface ran on a host JVM. The maintainer subsequently confirmed the mobile Nix build, root flake checks and physical Android lab qualification. [Review 42 handoff](42-release-preparation.md)

## Rust crate boundaries

`peerunlock-client` owns dialing, response validation, the session and cancellation lifecycle, and single-use passphrase submission. It consumes `peerunlock-core` for shared endpoint configuration, handshake verification, framing and deadlines, and `peerunlock-protocol` for the wire types. The daemon uses core and protocol directly. The two executables retain their own entry points and package outputs. [Client manifest](../crates/client/Cargo.toml) · [Daemon manifest](../crates/daemon/Cargo.toml)

The session and submission regressions live with the client crate. The daemon's loopback tests exercise its private backend and admission logic with a wire peer built from Iroh and the protocol codec. The CLI batch-status regression exercises fan-out against two loopback responders. This keeps the daemon's test graph independent of the CLI, client library and binding. [Client tests](../crates/client/tests/network.rs) · [Daemon tests](../crates/daemon/src/network/tests.rs) · [CLI tests](../crates/cli/tests/network.rs)

## Official client interface

The lifecycle guidance here includes [Review 50B](50B-native-client-retirement.md)
for development builds. The released v0.1.2 binding predates joinable shutdown
and its typed failure. Keep a single protected owner on that release.

The API is internal to official PeerUnlock clients. Use the libraries and Kotlin from one archive, and use a matching daemon release or source revision. The calling application owns identity protection, enrollment, out-of-band pin verification, UI and preferences. The CLI retains its existing file creation, ownership, permission and length checks. [Binding](../mobile/src/lib.rs) · [CLI identities](../docs/IDENTITIES.md)

| Kotlin operation | Contract |
| --- | --- |
| `generatePrivateKey(output)` | Explicitly generate an Ed25519 private seed into a caller-owned, writable direct `ByteBuffer` with exactly 32 bytes remaining. |
| `publicId(privateKey)` | Derive the public endpoint ID offline from exactly 32 remaining bytes in a direct buffer. Every 32-byte seed is valid. |
| `openSession(privateKey, directOnly, dnsServers)` | Suspend while binding an endpoint with the supplied seed `ByteArray`. A session may serve one interaction or many pins. |
| `session.ping(server)` | Authenticate the pin, send Ping, validate Pong and FIN, then close the connection. |
| `session.status(server)` | Return `Unavailable`, `NotAwaiting`, or `Awaiting(requestId)`. The ID is an opaque 16-byte array scoped to this server. |
| `session.unlock(server, requestId, passphrase)` | Submit once on a fresh authenticated connection. Supply the retained target, exact request ID and a 1–255-byte `ByteArray`. All byte values are preserved. |
| `session.cancelPending()` | Signal current subscribers on this session. Future calls can still use a Ready session. |
| `session.shutdown()` | First native poll permanently closes admission and signals cancellation. All waiters join the same cleanup. Success permits wrapper disposal with `session.close()`. |

`Server(serverId, directAddress)` holds the verified public ID and optional numeric socket address. The session selects the Iroh transport preset at bind time. A discovery session uses N0 discovery and relays and takes servers with an absent address. A direct-only session uses Minimal and takes a numeric IP and port for each server. Either session can dial distinct pins. The Android app supplies active-network DNS server IPs from `LinkProperties` at session creation, using its network-state permission. The explicit Iroh resolver uses those servers with its ordinary public fallback tier. Open a fresh session to apply a changed DNS snapshot.

## Unlock and cancellation

Retain the same immutable `Server` throughout an interaction. Call Status, prompt only on `Awaiting`, keep that request ID, and pass it back to Unlock after the user's decision. The status connection closes before the prompt. The ID describes the daemon's current publication. The daemon checks eligibility and rejects stale, consumed or otherwise ineligible requests. Status creates no reservation. [Protocol contract](../docs/PROTOCOL.md#interactive-submission)

The shared code checks the expected server identity and the negotiated `X25519MLKEM768` group on **each** connection before opening its application stream. The second connection must also obtain authorized stream credit. The Rust submission object owns that stream and is consumed by one write of the existing padded frame followed by FIN. Only an UnlockResult followed by FIN completes it. The CLI supplies its existing signal future to the same submission function used by the session. Dropping a verified connection closes it even when a caller cancels mid-exchange. [Client](../crates/client/src/lib.rs) · [Submission](../crates/client/src/submission.rs)

Endpoint binding and dialing each have a 20-second budget. Ping and Status have a 5-second exchange budget. Unlock has 5 seconds for admission, 5 seconds to write through FIN and 70 seconds for the complete result. Human entry remains outside network deadlines.

- `ObservedUnlocked` reports an observed open target mapping. Boot completion requires independent observation.
- `NewRequest`, `Stale`, `NoPending`, `Busy`, `Unavailable` and `UnsupportedPassphrase` preserve the daemon's result codes. In particular, the systemd backend can reject NUL-containing bytes.
- `Unknown` is an explicit daemon reply. `DeliveryUnconfirmed` means writing may have started and a valid result was lost, interrupted or cancelled. Both require independent inspection. The library never automatically resends a passphrase.
- Local validation, dial, pin, hybrid-group and stream admission failures raise typed `ClientException` variants before submission.
- `cancelPending()` signals only operations already subscribed on this session. A call first polled later can still enter a Ready session. Only the first native poll of `shutdown()` permanently closes admission. An Unlock refused at that cutoff or cancelled while waiting for the authorized stream returns `ClientException.Cancelled`. Once writing may begin, loss of the result yields `DeliveryUnconfirmed`.
- Cancelling the Kotlin coroutine itself frees its Rust future and can discard the result. Treat a cancelled Unlock coroutine as delivery unconfirmed. To display the phase-specific result, call `cancelPending()` from another coroutine and let the original caller finish. Cancellation cannot recall bytes or stop a local cryptsetup operation.

### Session ownership

Protect opening, result collection and handoff from cancellation. With the pinned
UniFFI, losing a ready open before collection can leak the endpoint. Collect
even a late session and retire it if its owner has left. Cancel a single
ordinary Status by cancelling its own coroutine. Keep sensitive work on a
separate session with an independent result owner.

During teardown let admitted calls unwind or destroy their futures. Await
`shutdown()` in a live or `NonCancellable` context. A suspended foreign call can
hold cleanup indefinitely if its owner neither polls nor disposes of it.
If a shutdown waiter leaves, another can join. A valid operation first polled
after cutoff gets `ClientException.Cancelled` before any submission.

Success means admission is closed, admitted native operations have finished or
been destroyed, endpoint close has completed and PeerUnlock has released its
endpoint references. Then dispose of the wrapper. A
`ClientException.ShutdownFailed` permanently retires the session without
confirming cleanup. Keep outstanding work accounted for and withhold its
capacity. Neither failure nor wrapper disposal establishes settlement.
Shutdown provides no evidence about a submitted passphrase or remote outcome.

## Secret ownership

Generation and public derivation borrow a direct buffer for the synchronous call. The caller chooses when and where to protect the generated seed. Opening a session accepts a byte array so no foreign pointer survives an async call. UniFFI's `SecretBytes` is a Kotlin `ByteArray` alias. Its Rust converter moves the lifted vector into a zeroizing owner before the first poll. Validation failures, cancellation before polling and ordinary drops release it through that owner. Passing the passphrase to the shared Rust transaction moves the vector handle. Its bounded padded frame has a separate zeroizing owner. Iroh holds the signing identity for the endpoint lifetime.

Wipe caller-owned byte arrays and direct buffers after use, including exceptional paths. Avoid immutable passphrase strings. UniFFI serialization creates temporary native buffers, and JNA, the JVM, UI/input methods, cryptographic and transport libraries, the OS and crash handling may retain copies beyond Rust's zeroization guarantee. Upstream tasks, sockets and buffers can outlive successful shutdown. [Secret-handling limits](../docs/THREAT-MODEL.md)

## Build and consume the archive

From the repository root on x86_64 Linux or Apple Silicon macOS, with the Google NDK license accepted, run the mobile flake package. The independent flake pins NDK r28c, a target-capable Rust 1.99.1 toolchain and UniFFI 0.33.0. Android tooling is confined to that flake. The separate Cargo lock keeps UniFFI out of the CLI and daemon graphs. Comparison found 366 common registry package/version/checksum entries and 16 mobile-only entries, with every shared package name resolving to matching versions. Review both locks on dependency updates. [Mobile package](../mobile/flake.nix) · [Pinned binding generator](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/by-name/un/uniffi-bindgen/package.nix)

```sh
nix build -L ./mobile
tar -tzf result/peerunlock-mobile-android.tar.gz
```

The Review 40 archive contains the following payload. Starting with v0.1.2 the archive also includes `build.json` with the application version and source revision. Bindings are generated from the compiled arm64 library. The notice generator uses the union of both Android dependency graphs, the existing reviewed Rust and AWS-LC notices, supplemental mobile licenses and the NDK notices.

```text
jniLibs/arm64-v8a/libpeerunlock_mobile.so
jniLibs/x86_64/libpeerunlock_mobile.so
kotlin/uniffi/peerunlock_mobile/peerunlock_mobile.kt
LICENSES.txt
licenses/NOTICE
licenses/NOTICE.toolchain
```

Use **minimum Android API 28**. Compile the generated Kotlin as application source, include `jniLibs` for the selected ABIs, and carry the notices when redistributing. The generated JNA calls use `Reference.reachabilityFence` from API 28. The host check used Kotlin 2.1.21. Android dependencies are `net.java.dev.jna:jna:5.17.0@aar` (including `libjnidispatch.so` for both ABIs) and `org.jetbrains.kotlinx:kotlinx-coroutines-core:1.10.2`. Platform packaging, DNS collection, credential persistence and device compatibility belong to the application. The previous review recorded the move of the smoke Activity to the separate Android checkout. This revision keeps the host binding fixture here. [Android API reference](https://developer.android.com/reference/java/lang/ref/Reference#reachabilityFence(java.lang.Object))

## Validation record

- After the split, `cargo tree --frozen -p peerunlockd -e normal,build,dev` showed only core and protocol among the daemon's project dependencies. The CLI and the two Android production graphs each include the client crate. A before-and-after comparison of the Linux executable graphs matched all external packages and features. Both Cargo locks retained every external entry. The three desktop distribution targets matched their reviewed license graphs.
- Linux workspace build, formatting, Clippy with warnings denied, and tests passed under the root Cargo lock. Existing fixtures exercised classical-only rejection before application bytes on status and submission, wrong pins, authorization, terminal cancellation, stale requests, malformed or incomplete replies and absence of retries. The corrupted-frame and missing-FIN tests moved with the submission code.
- The separate locked mobile host build, formatting, Clippy and tests passed. Run the binding regressions with `cargo test --locked --manifest-path mobile/Cargo.toml`. Loopback fixtures exercised one session with two pins, status-to-submission request identity, exact non-UTF-8 and NUL bytes, typed stale and unknown results, interrupted delivery, explicit cancellation before and after admission, dropped futures, and shutdown. [Binding regressions](../mobile/src/tests.rs)
- The generated Kotlin compiled and ran on a Linux host JVM with JNA against an unprivileged, matching daemon with a disposable allowlist and an unconfigured backend. It exercised raw identity generation and derivation, Ping, Status, a single typed Unavailable submission, invalid request length, wrong-pin rejection, coroutine cancellation of a silent dial, session reuse and shutdown. [Host binding check](../mobile/tests/HostBinding.kt)
- Frozen release Cargo builds cross-linked both Android targets using the official Rust 1.99.1 compiler, matching standard libraries, and the pinned NDK r28c on Linux. Both ELF files have the expected machine type, 16 KiB LOAD alignment, and dynamic dependencies on Android's libc, libm and libdl. Kotlin generated independently from each ABI and the host library matched byte-for-byte. The locally assembled archive at `mobile/artifacts/peerunlock-mobile-android.tar.gz` is 12,862,913 bytes with SHA-256 `9222275ce1c8de168da17dad127c1b1118709699a7303c5975a570dd2487190e`. Its six payload files matched the inspected inputs. The archive paths, notices, generated Kotlin and per-ABI dynamic export names and symbol types matched the pre-split archive. The local build remapped private source paths and inspection confirmed their absence from both libraries. The license generator ran against both resolved graphs, and the existing notice-generator tests passed.
- The mobile flake passed a syntax parse. Maintainer Nix evaluation and realization are pending, as are Apple Silicon host builds and Android runtime qualification. Diagnose targets independently with `nix build -L ./mobile#arm64-v8a` and `nix build -L ./mobile#x86_64`. The comprehensive root gate is `nix flake check -L`. Package diagnosis on Linux is `nix build -L .#peerunlock .#peerunlockd`. Privileged VM and physical-device qualification were outside this run. `git diff --check` passed.
