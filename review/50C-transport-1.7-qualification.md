# Review 50C — Transport 1.7 and dependency qualification

**Accepted.** The maintainer subsequently confirmed the flake check and
builds passed. [Review 52](52-v0.1.3-release.md) consolidates the results
and supersedes the outstanding checklist in section 9.

13 December 2026. Started on `main` at committed [50B](50B-native-client-retirement.md)
`4ecbbb44e2076b14f7dd7cbbfde3333ab37760e5`. `git status --porcelain=v1 --branch`
showed only `## main...origin/main`. Confirmed with `git rev-parse HEAD`.
The working tree now selects Iroh and Noq 1.7.0. Native packaging, VM boots
and field qualification remain with the maintainer. No version bump.

## 1. Review the licensing change independently

The first change comprises the local [inputs](../nix/licenses/supplemental),
their Git attributes, the two Nix input selections, manifest aliases and UniFFI
URL, the shared reader, its tests and the contributor instructions. The
**Iroh URL hunk** in [sources.json](../nix/licenses/sources.json) belongs
with the subsequent dependency update, as do the crate catalog and reviewed
digests. No generated bundles are checked in.

| Previously fetched material | Records | Bytes before sharing | Distinct files | Stored bytes |
| --- | ---: | ---: | ---: | ---: |
| Licenses, copyright, credits, authors and notices | 31 | 189,438 | 24 | 156,224 |
| GCC source for notice excerpts | 5 | 118,461 | 5 | 118,461 |
| Total | 36 | 307,899 | 29 | 274,685 |

The native manifest contributed 34 records (289,990 bytes) and the
[mobile manifest](../mobile/licenses/sources.json) two more (17,909 bytes).
The old mobile fetch farm merged both catalogs. The actual selections use
22 keys on x86 Linux, 25 on ARM Linux, 25 on Darwin and 18 on Android.
Android shares 16 with native builds, covering AWS-LC and third-party
attributions, Rust and compiler-rt, Iroh, metrics, n0-error and net-tools.
The other two are dlopen2 and UniFFI, including generated Kotlin.
The remaining native selections cover GCC, unwind, objc2 and Core Foundation.

Four identical-content sets save 33,214 bytes. Five objc2-family license
explanations match, as do the two Core Foundation copyright files, the two
unwind licenses and the metrics and n0-error Apache texts. Each origin keeps
its URL and SHA-256. An optional `file` points to common bytes. The UniFFI
v0.33.0 license matched the crate's exact commit
`98a29231317036ab3c228a8e4c05b88e40d6e439`. The generated source attribution
still names the release tag.

Store these small, unmodified files locally. The GCC files are crtstuff.c,
libgcc2.c, cpuinfo.c, lse.S and lse-init.c. Their headers grant GPLv3 or
later with the GCC Runtime Library Exception. Keep the headers, warranty
disclaimers, [GPL including §4](../nix/licenses/supplemental/gcc-gpl) and
[exception](../nix/licenses/supplemental/gcc-exception) together. Only the
cataloged lines enter the notices. No GCC source from this directory is
compiled. The objc2 licensing commentary concerns SDK-derived code. This
directory contains the explanation and grants only. Retain the existing
[Darwin disposition](31-final-security-dependency-licensing.md#darwin-redistribution-disposition).

The reader verifies every record in the applicable manifests before
selection, including aliases and review mode. Missing files fail on read,
changed bytes on SHA-256. Original names still label excerpts. Git preserves
upstream whitespace. Explicit source refresh is the only reason to download
these files. Cargo package texts, AWS-LC sources, project grants, Rust
library sources and their vendor tree, musl and NDK notices still come from
existing build inputs. The Rust and system filesets and mobile library
source exclude the supplemental directory. No new runtime references are
intended. Confirm installed closures in Nix.

The [Android consumer](https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/build.gradle.kts)
resolves one versioned, nontransitive native archive. Gradle takes Kotlin
and JNI libraries and copies `LICENSES.txt` and `licenses/**` into
`assets/peerunlock-mobile`. [APK verification](https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/tools/verify-apk.sh)
checks the three notice paths and compares bytes in assembly mode. No
supplemental fetch in the app. No Android source change. That consumer
revision declares minSdk 30. Reconcile the next app release with the
current Android 9+ support statement separately. The native NDK target
remains API 28. The app checkout is distinct from the published v0.1.0.

### Byte comparison before changing Cargo inputs

Fetched the 36 original URLs once with `curl -fsSL --retry 2` and checked
every raw SHA-256. Ran both 50B generators with these named inputs, then
the local implementation against the same frozen graphs. All four
`cmp` comparisons succeeded **before editing any Cargo pin**. All also
matched the committed digests. Android has one union document for both ABIs.

| Bundle | 50B and local-only SHA-256 |
| --- | --- |
| x86_64-linux | `d30035ade62ad4f39f31159c7a919f09ad33cee8494f8cdf01e6a5e092361d24` |
| aarch64-linux | `865b7cfa48a8d9a60f911d17ac64084f007f5fa1bc2749c3ee21a884a98188d3` |
| aarch64-darwin | `9d4950882ba57c5c1daec119c304d6dae7f39770284bca2d6a4ecf4b33d27ded` |
| Android | `bbd0045e6adf2ecf8ced1dd9ce86758f22d31f525928fcb53f6823d6c3873b83` |

## 2. Dependency delta

Used the following targeted resolution in each workspace after changing
the top-level transport requirements. The mobile exact Iroh requirement
and shared core's Noq requirement constrain its independent lock.

```sh
cargo update -p iroh -p noq --precise 1.7.0
cargo update --manifest-path mobile/Cargo.toml -p iroh -p noq --precise 1.7.0
cargo update -p serde --precise 1.0.230
cargo update --manifest-path mobile/Cargo.toml -p serde --precise 1.0.230
```

| Resolved in both locks | Change |
| --- | --- |
| [Iroh](https://github.com/n0-computer/iroh/releases/tag/v1.7.0), iroh-base, iroh-dns, iroh-relay | 1.6.0 → 1.7.0, crate VCS revision `21eba9a79aacee3542db5ca2e820c8414e36f26f` |
| [Noq](https://github.com/n0-computer/noq/releases/tag/noq-v1.7.0), noq-proto, noq-udp | 1.6.0 → 1.7.0, `192aa482b8f4cdbf39f97b757cebb6b4a787f023` |
| iroh-metrics, iroh-metrics-derive | Unchanged at 1.0.3 and 1.0.1 respectively |
| QUIC Retry integrity | aes-gcm 0.10.3 → 0.11.1, aead 0.5.2 → 0.6.1, aes 0.8.4 → 0.9.4, cipher 0.4.4 → 0.5.2, ctr 0.9.2 → 0.10.1, ghash 0.5.1 → 0.6.0, inout 0.1.4 → 0.2.6, polyval 0.6.2 → 0.7.3, universal-hash 0.5.1 → 0.6.1 |
| Added | cpubits 0.1.1 |
| Removed | cpufeatures 0.2.17, crypto-common 0.1.7, generic-array 0.14.7, opaque-debug 0.3.1. Existing cpufeatures 0.3.1 and crypto-common 0.2.2 remain |
| serde, serde_core, serde_derive | 1.0.229 → 1.0.230 |

[Noq #942](https://github.com/n0-computer/noq/pull/942) requires aes-gcm
0.11 with the AES feature under Rustls. Retry tag generation and verification
use its new API. The graph enables cipher's block-buffer and stream-wrapper
and polyval's hazmat feature. The only independent update was Serde.
The first audit reported **all three** 1.0.229 releases yanked, including
production code. Avoid shipping withdrawn pins. [1.0.230](https://github.com/serde-rs/serde/releases/tag/v1.0.230)
adjusts derive attributes and the declared Rust floor. No vulnerability
attributed to that withdrawal. No new build tool, native source package
or target requirement found. The updated crates' declared Rust floors
reach 1.91 for Iroh and 1.89 for Noq and AES, within Rust 1.99.1.
The RustCrypto implementation includes architecture-specific acceleration.
Host builds alone cannot verify cross-target code generation.

| External name/version pairs | Normal 50B → candidate | Including build edges |
| --- | ---: | ---: |
| x86_64-unknown-linux-musl | 229 → 226 | 241 → 238 |
| aarch64-unknown-linux-musl | 228 → 225 | 240 → 237 |
| aarch64-apple-darwin | 239 → 236 | 251 → 248 |
| aarch64-linux-android | 253 → 250 | 268 → 265 |
| x86_64-linux-android | 254 → 251 | 269 → 266 |

Linux counts combine both programs. Registry entries fell from 370 to 367
in the workspace and 382 to 379 in mobile. Compared parsed locks by name,
version and checksum. Both have the same changes and share 363 exact entries,
with four native-only and 16 mobile-only. Among unchanged normal packages
only Rustls gained a feature, `prefer-post-quantum`.

## 3. Security policy and rejection diagnostics

Both manifests continue to disable transport defaults. [Iroh's new
default](https://github.com/n0-computer/iroh/pull/4757) enables
`tls-ring-ml-kem`. Our explicit `tls-aws-lc-rs` enables Rustls hybrid
preference instead. The [relay provider](https://github.com/n0-computer/iroh/blob/v1.7.0/iroh-relay/src/tls.rs)
prefers AWS-LC if both providers exist. Noq resolves with AWS-LC, Rustls and
Tokio, without its Ring or pure-Rust ML-KEM features. No Ring, alternative
ML-KEM provider or FIPS backend in the five production trees, including
build edges. Both locks still list the optional rustls-webpki Ring edge.
The host release CLI, daemon and cdylib each had 1,395 defined
`aws_lc_[0-9]` symbols and zero `ring_core_` definitions.

The [builder's hybrid-only example](https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/endpoint.rs#L801-L834)
would apply to CA TLS as well. [#4191](https://github.com/n0-computer/iroh/issues/4191)
closed with provider guidance. The [CA split](https://github.com/n0-computer/iroh/pull/4528)
and [group inspection](https://github.com/n0-computer/iroh/issues/4195)
remain open. The new group accessor is private to upstream tests. Keep the
[shared explicit offer and verifier](../crates/core/src/network.rs). Prefer
X25519MLKEM768 on infrastructure TLS, retaining X25519, P-256 and P-384.
For peers accept only completed TLS 1.3 connections with actual
X25519MLKEM768 metadata. Both sides fail closed on missing, mistyped,
unknown, classical or standalone ML-KEM groups. No downgrade retry.

- Persistent pinned Ed25519 identities, `peerunlock/1`, client allowlist,
  relay V3 floor and zero initial application stream credit are unchanged.
  The daemon grants one bidirectional stream only after authorization and
  group verification. The client checks before opening a stream on each dial.
- [Core regressions](../crates/core/src/network/tests.rs) inspect both ends
  on fresh and confirmed resumed handshakes. The new classical control
  confirms real X25519 negotiation and rejection by the same verifier
  twice. Raw test peers grant credit solely to obtain a ticket and wait
  for `ZeroRttStatus::Accepted` on the next handshake. No early stream
  or application bytes. [Iroh #4742](https://github.com/n0-computer/iroh/pull/4742)
  now waits for authenticated completion on incoming 0-RTT. Noq's
  `authenticated()` recognizes a completed handshake even after close.
  PeerUnlock production never enters that early-data path.
- [CLI tests](../crates/cli/tests/unlock.rs) withheld bytes from a
  classical-only peer at Status and submission, including a switch after
  the prompt. The daemon denied an allowlisted classical client before
  credit and left its synthetic backend untouched.

### Noq #892

**Retire the specific timeout limitation for the candidate pair.** The
[issue](https://github.com/n0-computer/noq/issues/892) closed via
[#943](https://github.com/n0-computer/noq/pull/943). In the selected
[Noq source](https://github.com/n0-computer/noq/blob/192aa482b8f4cdbf39f97b757cebb6b4a787f023/noq-proto/src/connection/mod.rs#L4527-L4565),
an original-path close can be scheduled while Initial keys remain, even
before path validation. Same-path and amplification checks remain. The
upstream suite covers a lost close, unpadded response and changed address.

Repeated the original loopback `unrelated-protocol` dial in disposable
daemon test copies with the same five-second REQUEST bound. The v0.1.2
daemon and workspace lock match 50B. With 1.6.0 the server reported TLS alert 120
and the client timer expired after 5.002 s. With 1.7.0 all 32 sequential
hybrid attempts on one endpoint pair received
`no_application_protocol` (TLS alert 120 encoded as QUIC 0x178) in
3.04–67.21 ms, median 4.44 ms. An authorized Pong followed in both runs.
The [daemon test](../crates/daemon/src/network/tests.rs) now requires the
local and remote errors on both hybrid and single-Initial classical
handshakes. The [client test](../crates/client/tests/network.rs) requires
`InvalidResponse` for incompatible ALPN. Pin mismatch and authenticated
denial still give `IdentityVerification` and `Unauthorized` respectively.

After the 32 rejections there were 51 live Tokio tasks and seven process
socket descriptors. At 500 ms after close and drop the process returned to
its initial three sockets and zero tasks. RSS moved from 25,660 KiB at
bind to 31,616 after rejections and 32,248 at the final sample. No failure
of subsequent service or persistent task increase observed. The sample
sizes differ between pins. This does not bound peak pressure or exclude
retained allocations. Noq still records a rate-limiting TODO for close
responses. Loss, old servers or unrelated network failures can still cause
timeouts. No deadline or protocol change.

## 4. Upstream and advisory disposition

Reviewed the [Iroh](https://github.com/n0-computer/iroh/security/advisories)
and [Noq](https://github.com/n0-computer/noq/security/advisories)
publisher lists, release sources and open issues on the review date.

| Finding | Disposition |
| --- | --- |
| SEC-002 | Retain accepted availability risk. Keyed hashing remains. Endpoint mappings can outlive peers. [#4293](https://github.com/n0-computer/iroh/issues/4293), [eviction](https://github.com/n0-computer/iroh/pull/4723) and [incoming limits](https://github.com/n0-computer/iroh/pull/4546) remain open. Keep 32 workers, 64 MiB containment, restart limits and independent recovery. |
| SEC-003 | Unchanged client availability risk. Pkarr HTTP body collection still precedes validation. A stalled request can also outlive its caller. |
| [SEC-006](https://github.com/n0-computer/noq/security/advisories/GHSA-58v7-prvq-5462) | Closed for the disclosed draining-state panic. The fixed range starts at 1.6.0. The guard remains and both upstream regressions passed, including the additional coalesced case. Authorization and restart cannot substitute for this fix. |
| [SEC-007](https://github.com/n0-computer/iroh/security/advisories/GHSA-6c8f-xpqm-ff3v) | Closed. The fixed challenge binds the relay URL. V3 minimum retained even with a peer-provided URL. URL mismatch, legacy-only negotiation, downgrade before signing and the application's V3-only WebSocket offer tested. |
| [Noq #806](https://github.com/n0-computer/noq/issues/806) | Open proposal for larger ML-DSA flights. Distinct from shipped [#922](https://github.com/n0-computer/noq/pull/922), which permits an initial congestion-window burst before an RTT sample. Consider burst behavior in network qualification. No local pacing change or performance conclusion. |

Track [Noq #920](https://github.com/n0-computer/noq/issues/920) and open
[#931](https://github.com/n0-computer/noq/pull/931) separately. The internal
path logic can classify an Initial-space close as handshake-confirmed.
PeerUnlock requires the successful authenticated connection result, pin,
allowlist and group independently. The ALPN tests demonstrate rejection.
They do not qualify all migration behavior. Other open reports concern
[multipath](https://github.com/n0-computer/noq/issues/904),
[last-path handling](https://github.com/n0-computer/noq/issues/807) and
[large tokens](https://github.com/n0-computer/noq/issues/885).
Monitor upstream disposition before release. No reproduction or finding
of a PeerUnlock bypass from these reports.

Cargo Audit 0.22.2 refreshed RustSec to
[`9af89d8dc6de67777f9d58b78106c8add835ea2b`](https://github.com/RustSec/advisory-db/commit/9af89d8dc6de67777f9d58b78106c8add835ea2b)
(1,641 advisories). Final scans of 372 and 383 locked packages had zero
vulnerability matches and no yanked warnings. Only [unmaintained
chrono 0.4.45](https://rustsec.org/advisories/RUSTSEC-2026-0543) remains
via Windows netwatch/WMI, absent on all five selected targets.
Rustls 0.23.46 includes the [key-exchange cache correction](https://github.com/rustls/rustls/security/advisories/GHSA-w44r-93j7-qv28).
AWS-LC 5.12.0, aws-lc-rs 1.19.0 and aws-lc-sys 0.47.0 remain outside the
[padded decryption advisory](https://github.com/aws/aws-lc-rs/security/advisories/GHSA-xv35-xp83-5wrf).
Retain the [ARM guest SHA3 restriction](31-final-security-dependency-licensing.md)
and verify deployed [cryptsetup 2.8.9 or equivalent fixes](https://www.kernel.org/pub/linux/utils/cryptsetup/v2.8/v2.8.9-ReleaseNotes).
The locked host baseline and both flake locks are unchanged.

## 5. Lifecycle and ownership

Compared the two registry source trees with `diff -qr` and inspected
the changed files. In Iroh proper only endpoint documentation, presets
and connection code changed under src. The [socket](https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/socket.rs),
remote actors, resolver services and task ownership from
[50A](50A-native-client-lifecycle.md) persist. In Noq proper the runtime
change in connection.rs concerns authentication completion. The 1.7
handshake fixes do not supply a new cleanup contract.

| 50A question | 1.7 finding and host evidence |
| --- | --- |
| Partial construction | Transports and a driver can exist before the monitor await. Dropping the future releases initialized owners without joining all spawned work. A first pending poll showed two sockets and one live Tokio task, still present just after drop. After 20 partial drops the sample was seven descriptors, zero sockets and zero tasks. No partial-bind receipt. |
| Synchronous work | Netwatch 0.20.3 still enumerates interfaces inline. Android still enables netdev 0.48.1 gateway and android-extra. Synchronous work can occupy a foreign poll despite Tokio context and the 20 s budget. In one instrumented Linux replay 20 first polls took 2.84–5.24 ms. This says nothing about Android Main.immediate latency. |
| Discovery and abandoned waiters | The actor owns the merged lookup. A dropped receiver does not prune the [queued sender](https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/socket/remote_map/remote_state/path_state.rs#L158-L205). Pending entries inhibit idle expiry. A stalled local HTTP lookup timed out at about 20 s. Ten further dropped calls opened no second TCP connection. After another 62 s the remote remained registered and TCP open. Close and drop produced EOF. Queue length and indefinite retention were not measured. |
| Concurrent raw close | On both pins a second close returned with the first suspended and `is_closed() == false`. Driving the first to completion set the flag. The start token is distinct from final settlement. |
| Interrupted raw close | Dropping the first pending close and awaiting another close and `closed()` still left the flag false after 200 ms. One socket remained. A later sample after last drop had zero. |
| Drain and local release | Noq waits for active connections to reach draining. Iroh allows 100 ms for the actor, then shuts down its tracked runtime. No public join covers all references or transport tasks. Closing a stalled relay session took about 2.9 s. A later sample after both endpoints and local fixture sockets were dropped returned to seven descriptors, zero sockets and zero tasks. |
| Runtime ownership | Drivers require executor progress. Iroh's per-endpoint tracker is distinct from the Tokio executor. Keep one live opening runtime and poll or destroy suspended foreign calls. No wall-clock guarantee on the drain or tracker wait. |
| Native cancellation | Ten dropped silent dials each allowed a replacement Status. A pre-subscription broadcast missed the future, two subscribed calls cancelled, a dropped read left its sibling usable. An unanswered exchange expired near 5 s and a silent dial near 20 s. Dropping the operation cannot withdraw queued bytes. |

Track [Iroh #4604](https://github.com/n0-computer/iroh/issues/4604),
[idle-boundary #4711](https://github.com/n0-computer/iroh/issues/4711),
[relay permit #4599](https://github.com/n0-computer/iroh/issues/4599),
[Noq driver shutdown #826](https://github.com/n0-computer/noq/pull/826)
and [pause-sensitive RTT #914](https://github.com/n0-computer/noq/issues/914).
These open reports address distinct conditions. A stalled lookup does
not reproduce the idle-boundary race.

### 50B regressions

Retain [the permanent cutoff and shared cleanup](../crates/client/src/lib.rs).
The mutex serializes admission and removal of Ready. A detached cleanup
owner checks the final close flag and releases its endpoint. Each operation
drops its endpoint before its watch receiver by Rust field declaration
order. Once new subscriptions are impossible, waiting for the last receiver
covers those scoped references. Losing the sole settlement sender before
publication remains failure. A stalled owner can remain pending.

The complete suite passed, including racing admission, late first polls,
an owner held past endpoint close, dropped waiters, concurrent and repeated
joins, same-key replacements, interrupted close, task panic and stopped
runtime. In the instrumented replay the second waiter was pending after
37 µs. Active and late reads returned Cancelled, the join took 2.999 s and
same-key reopen plus Status took 38.7 ms. At idle cycles 10 and 50 the
sample was 28,620 KiB and 7/0/0 descriptors/sockets/tasks, versus 28,596
KiB and 7/0/0 in 50B. No plateau or reclamation guarantee follows.

Both [mobile submission phases](../mobile/src/tests.rs), dropped delivery,
separate ownership during ordinary retirement and unconfirmed delivery on
transaction retirement passed. Clarified [cancelPending](40-mobile-client-library.md#unlock-and-cancellation).
A reusable broadcast reaches current subscribers. Shutdown permanently
prevents later admission.

### UniFFI

Kept UniFFI and bindgen 0.33.0, Tokio 1.54.1 and async-compat 0.2.7.
The [Kotlin object-argument advisory](https://github.com/mozilla/uniffi-rs/security/advisories/GHSA-mrxp-mvfr-53r7)
is patched in 0.33.0. [Unclaimed ready results](https://github.com/mozilla/uniffi-rs/issues/3009)
remain a separate open defect. Generated Kotlin from the 50B and candidate
host release libraries and the candidate debug library compared identical
at SHA-256 `85cf515c8e818379857aa551b8a34da1e82725d6ff7eba9b9ea5a6940d5974bc`.
No additional API, checksum or exception change.

HostBinding passed against the direct daemon, including wrapper disposal,
cancelled shutdown waiters, rejoin and permanent rejection. Three separate
ReadyResult JVMs reported 0 sockets for normal, pending cancellation and
discarded Status errors after retirement, then 12 and 24 for four and eight
discarded ready opens, still 24 after the delay. The Python ABI replay
also gave 0/12/24. Cancel alone left two pending sockets until free.
Lowering before collection can strand an Arc. Error buffer retention is
inferred from ownership, without allocation measurements.

Keep protected opening, collection, late handoff and teardown, four ordinary
and two sensitive slots, per-enrollment serialization and four reads per
checker collection. Keep failed ownership accounted for. No Android
ShutdownFailed integration, new handles or UniFFI patch here.

## 6. Compatibility and resources

Built released source from tag v0.1.2
(`5524f38600ec66247f7a6ed791a87f0bb846f5e5`) and the candidate with Cargo
on x86_64 Linux. Each cell exercised authenticated Ping/Pong, path,
fresh Status Unavailable, Unlock refusal before prompting, and unauthorized
Ping denial. Temporary restrictive identity files were reused across pairs.

| Client → daemon | Direct UDP | V3 HTTPS relay only |
| --- | --- | --- |
| v0.1.2 → candidate | Passed | Passed |
| candidate → v0.1.2 | Passed | Passed |
| candidate → candidate | Passed | Passed |

Direct used the unmodified CLI and unprivileged daemon. For the second
column, disposable copies replaced discovery and listener setup with a
custom loopback relay map, its self-signed certificate as the sole trust
root, an explicit relay hint and zero direct peer sockets. The real client
operations, daemon handler, pins, V3 floor and group checks remained in
place. A separate iroh-relay 1.7.0 test process served V3 only with
X25519-only outer TLS. Its server feature enabled Ring in that isolated
process. Peer builds retained their original locks and AWS-LC. Confirmed
the relay path. Repeated both core fresh/resumed controls through that relay
and the daemon's denial of an allowlisted classical client before credit.

These are interoperability observations with no disk backend. Continue to
require matching releases or development revisions. Candidate host tests
with fixtures separately cover fresh authenticated Awaiting, exact ID,
explicit authorization, single submission, rechecked authorization,
duplicate retirement, malformed frames, ambiguous loss with no resend and
verified-outcome handling. Only observed local target activation qualifies
as native success. Boot completion and independent console recovery require
boot evidence.

| Unstripped Cargo release output, host bytes | 50B | Candidate | Delta |
| --- | ---: | ---: | ---: |
| CLI | 20,492,984 | 20,527,464 | +34,480 |
| Daemon | 20,385,928 | 20,420,488 | +34,560 |
| Linux host mobile cdylib | 19,453,680 | 19,483,232 | +29,552 |

No production Rust lines changed. Three test files changed (+74/−44).
Sizes include host linkage and build identity. These are neither musl
nor Android measurements.

## 7. Candidate notices and distribution

Reviewed the 20 new name/version pairs against their registry sources.
All offer MIT or Apache-2.0. Select Apache-2.0, including cpubits. Some
alternative RustCrypto MIT texts changed. No added NOTICE or native
library found. Retain both Iroh BSD3 notices. Refetched the Apache grant
at the 1.7.0 Iroh revision and verified the same SHA-256. AWS-LC, Rust,
GCC, musl, compiler-rt, unwind, NDK and generated Kotlin MPL attributions
are unchanged.

Compared each complete output with 50B using `diff -U0`. All four shrank
by 140 bytes. Only the component lists and the removed generic-array MIT
heading and holder changed. The common permission and warranty remain.
Repeated generation with local sources and compared with `cmp`. All four
matched again. [Reviewed digests](../nix/licenses/reviewed.json) now cover
the new root manifest, lock and bundles.

| Candidate bundle | SHA-256 |
| --- | --- |
| x86_64-linux | `ccfaa837e9018d16b5c72bc2a8fff893cbcbad60569111c59debf650be8197bd` |
| aarch64-linux | `c3e8dd0b6331f592cd66e7211626c32e4c482b0657379186081a4e3123fc3478` |
| aarch64-darwin | `57061cf21c24562d581b05bf944b185666b2656055c770984753b67d08fefaca` |
| Android | `217cd19a97660619325cba2abaf66919d8319c43af9e0aae8ac34651a80c52ca` |

The existing local Review 40 Android archive
(`9222275ce1c8de168da17dad127c1b1118709699a7303c5975a570dd2487190e`)
matched the **old** LICENSES and both reviewed NDK notices. Its Kotlin
predates 50B. The candidate still needs its own archive verification.
Archive layout, normalized tar metadata, integrity checks, revision
metadata and CI provenance workflow remain unchanged.

## 8. Verification record

Ran on x86_64 Linux with rustc 1.99.1 and Cargo 1.99.0. These host checks
passed. Final workspace count was 96 including doctests, counting PTY
subprocesses only through their parent tests. The client subset passed
15, mobile 5, license fixtures 5, candidate fixtures 12, publication
fixtures 17 and Darwin inspection fixtures 5. These are offline fixtures.
Seven resource evidence tests passed. One local socket fallback test
skipped because the host lacks `ss`, supplied by the Linux flake check.

```sh
export CARGO_NET_OFFLINE=true
cargo build --locked --workspace
cargo fmt --all -- --check
cargo test --locked -p peerunlockd unsupported_alpn
cargo test --locked -p peerunlock-client
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --manifest-path mobile/Cargo.toml
cargo fmt --manifest-path mobile/Cargo.toml -- --check
cargo test --locked --manifest-path mobile/Cargo.toml
cargo clippy --locked --manifest-path mobile/Cargo.toml --all-targets -- -D warnings
python3 -B nix/tests/licenses.py
python3 -B nix/tests/candidate.py
python3 -B nix/tests/publication.py
python3 -B nix/tests/darwin-inspection.py
python3 -B nix/tests/resource-evidence.py
git diff --check
```

For sizes, repeated both release builds on each revision, limiting
candidate builds with `--offline -j 3`. The audits used a refreshed index.

```sh
cargo build --locked --release --workspace
cargo build --release --locked --manifest-path mobile/Cargo.toml
stat -c '%s %n' target/release/peerunlock{,d} mobile/target/release/libpeerunlock_mobile.so
nm --defined-only --format=posix target/release/peerunlock{,d} mobile/target/release/libpeerunlock_mobile.so
cargo audit
cargo audit --file mobile/Cargo.lock
cargo tree --locked -i chrono --target all
cargo tree --manifest-path mobile/Cargo.toml --locked -i chrono --target all
```

### Graph and notice reproduction

Host equivalent of the two Nix derivations. For each target in §2 used
the following Bash command with `args=(-p peerunlock -p peerunlockd)`
on Linux, `args=(-p peerunlock)` on Darwin and
`args=(--manifest-path mobile/Cargo.toml)` on Android.

```bash
for edges in normal normal,no-proc-macro normal,build; do
  cargo tree --locked --target "$target" "${args[@]}" -e "$edges" \
    --prefix none --format '{p} {f}' > "$d/$target.$edges"
done
```

Used the first two trees as `tree` and `tt` respectively, concatenating
ARM then x86 for Android. Used the populated Cargo registry source
directory for `vendor`, the installed Rust library source tree for `std`
and unpacked musl 1.2.6 for `musl` (source tar SHA-256
`d585fd3b613c66151fc3249e8ed44f77020cb5e6c1e635a616d3f9f82460512a`).
Set `extra` to the original named downloads on 50B and
`nix/licenses/supplemental` thereafter. Used `--review-output` only for
the proposed native changes before enforcing the new hashes. Android's
digest is checked separately against the reviewed JSON.

```bash
common=(--project . --catalog nix/licenses --vendor "$vendor" --std "$std"
        --extra "$extra" --tree "$tree" --target-tree "$tt" --output "$out")
# Native, per system
python3 -B nix/licenses/generate.py --system "$sys" --musl "$musl" "${common[@]}"
# Android, with the union trees and a separate output
python3 -B mobile/licenses/generate.py "${common[@]}"
sha256sum "$out"
```

### Host and transport probes

Ran the Kotlin and lifecycle blocks in [50B reproduction](50B-native-client-retirement.md#reproduction)
using temporary directories and the indicated classpath. Used UniFFI
0.33.0, Corretto 21.0.13, Kotlin compiler 2.2.10 with explicit standard
library, coroutines 1.10.2 and JNA 5.17.0. Repeated the same bindgen command
with each release cdylib and compared Kotlin with `cmp`. Ran HostBindingKt
once and ReadyResultKt in three fresh processes.

The optional 50A replay initially failed twice during concurrent build
activity. Its assertion that every first opening poll is Pending is
timing-sensitive. The assertion discards the result, so those two Ready
outcomes are unknown. An instrumented temporary copy handled
immediate success with explicit retirement and required 20 Pending polls
within 80 tries. That
run needed 20 polls and passed in 92.96 s. The **unmodified 50B replay**
then passed in 92.47 s, including 50 idle cycles, a 3.000 s join and a
final 7/0/0 sample. The retained probe and production code are unchanged.

Used isolated copies of the published crates with their own locks and
test features. In noq-proto 1.7.0 the two commands passed 7 and 24 tests.
In iroh-relay 1.7.0 the last two passed 20 and one. These tests use
upstream providers independently of our production graphs.

```sh
cargo test --locked -j 3 --lib -- alpn_mismatch draining_connection_ignores
cargo test --locked --offline --lib -- 'connection::pacing' retry
cargo test --locked -j 3 --lib --features server -- protocol_negotiation protos::handshake
cargo test --locked --offline --lib --features server -- rejects_downgrade_before_signing
```

Additional one-off fixtures used disposable source copies. For §3,
wrapped the original test in a loop with `Instant` around the joined
accept and dial. Sampled /proc and Tokio live tasks, then polled a
separate endpoint close once, awaited a second close and resumed the
first. For §6 built the archived tag and candidate with
`cargo build --offline --locked --workspace`. Used both CLI identity
commands with `init` then `id`, a fresh loopback port and a separate
unauthorized key. Repeated with the routing changes in §6, omitting
`--direct-only` and `--direct-addr`. The final two tests below used the
relay address in place of the socket address. No custom trust roots,
relay server dependencies or fixture edits enter the project.

```sh
cargo test --locked --offline -p peerunlockd --bin peerunlockd diagnose -- --nocapture
peerunlockd --identity-file "$s" serve --listen-address 127.0.0.1 --listen-port "$port" \
  --authorized-peer "$cid" --direct-only
# Separate process, each operation in turn
peerunlock --identity-file "$c" "$operation" "$sid" --direct-addr "127.0.0.1:$port"
cargo test --offline --locked -p peerunlock-core --lib confirmed_resumed
cargo test --offline --locked -p peerunlockd --bin peerunlockd authorized_classical
```

## 9. Maintainer qualification still required

1. Run **`nix flake check -L`** on the locked primary with the existing
   [native platform coverage](../CONTRIBUTING.md#maintainer-qualification).
   Use the Linux KVM qualification host for the comprehensive VM suite.
   Reuse the applicable x86_64 and aarch64 Linux and Apple Silicon results.
   This covers quick. No host interface, configuration or NixOS support
   claim changed to trigger a separate 26.11 run.
2. Compare with 50B on the same platforms and toolchains. Inspect stripped
   static musl client and daemon sizes and linkage, Darwin client, provider
   evidence, installed initrd size and closure references. Confirm no raw
   supplemental files in executable or boot closures. Use encrypted-boot
   and initrd-recovery-reserve evidence for remote root/swap unlock,
   ambiguous outcomes, restart, resource pressure and independent offline
   recovery. Compare peak cgroup use and recovery headroom. Optional repeated
   measurements use `nix run .#qualify -- measure locked-unstable`.
3. Use existing [candidate verification](../CONTRIBUTING.md#hosted-native-candidates)
   for archive contents, digests, revisions and fresh-runner checks.
   Compare both arm64-v8a and x86_64 library sizes, linkage, generated
   Kotlin, NDK notices and Android union text. Tagged native CI remains
   necessary for actual release bytes. No signing or publication here.
4. Separately repeat [installed direct, cellular and relay-only paths](../docs/LAB.md)
   with disposable credentials and encrypted fixtures. Observe actual
   routing, fresh authenticated Status, one authorized submission, device
   activation and recovery independently of boot completion. Check public
   discovery and V3 service availability. Repeat phone Wi-Fi and cellular
   replacement and retirement on supported devices before mobile adoption.

For package or archive diagnosis use the existing outputs as needed.

```sh
# Linux
nix build -L .#peerunlock .#peerunlockd
# Apple Silicon
nix build -L .#peerunlock
# Matching native archive host
nix build -L .#candidate-archive
# Android archive on x86_64 Linux
nix build -L ./mobile
# Individual Android outputs for isolation
nix build -L ./mobile#arm64-v8a ./mobile#x86_64
```

Nix evaluation, installed closures, native archive production, Android
ABI builds, KVM, actual encrypted devices, public routing, physical phones
and tagged CI were outside this host run. The local transport evidence
supports adoption subject to those applicable checks.

## 10. Recommended Review 51 scope

After maintainer approval, establish where Android opening and coroutine
polls run and measure synchronous bind work and retirement under realistic
scheduling. Include immediate Ready, delayed collection, failed cleanup
and the upstream UniFFI disposition. Preserve the ownership limits and
protected handoff. Decide on any implementation only after that evidence.
Leave latency optimization, progressive retries, adaptive polling,
shorter deadlines, production phase reporting, cancellable opening
handles, Android ShutdownFailed integration and battery work deferred.
