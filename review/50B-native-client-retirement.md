# Review 50B — Native client admission and joinable retirement

Implemented [50A option 2](50A-native-client-lifecycle.md#10-findings-and-candidate-contracts)
against `fe0995b460e95c29fba33e7ce5f5306893f231b1`. The maintainer
[confirmed that all requested qualifications passed](#maintainer-qualification).
The original client let a second shutdown return while the first close was
unfinished. The first regression reproduced this before the implementation.
The [shared client](../crates/client/src/lib.rs) now has one permanent cutoff
and a single cleanup task whose result survives waiter cancellation.

## State and ownership

| State | Meaning and transition |
| --- | --- |
| Opening | The existing protected owner binds and collects the result. Failure produces no client. Collect and retire even a late success. |
| Ready | A mutex holds the endpoint, the opening runtime handle and the only settlement sender. Ping, Status and Unlock may enter. |
| Closing | The first polled shutdown takes that value permanently. Admission is closed. Cancellation is broadcast and one task owns close. All waiters join. |
| Closed | The task has published success. Later shutdown calls return the same success. |
| Failed | The only sender disappeared before publication. Every waiter receives failure. Neither terminal state permits reuse. |

Construction of a future has no effect. On first poll, `admit` checks Ready,
clones the endpoint and subscribes to cancellation under the same short
synchronous guard. This is the entire accounting step. No network work,
callbacks, signalling, spawning or awaits under the mutex. A racing call
either owns a subscription before cutoff or receives `QueryError::Cancelled`,
including calls constructed earlier. The mobile adapter still validates
arguments before entry. A reusable `cancel_pending` only signals existing
subscribers. Signals may coalesce or race a completion.

Each admitted future owns one private `Operation`. Nested network futures
borrow its endpoint. They unwind before the owner on return, error or drop.
Rust drops struct fields in declaration order, so the endpoint drops before
the receiver. Keep that order and keep subscriptions exclusive to admission.
After cutoff, Tokio's `Sender::closed()` can therefore wait for a stable zero
without a second counter, notification protocol or per-call registry.
Dropping a single Status still leaves its sibling usable.

### Exactly what success acknowledges

1. Admission is permanently closed.
2. All admitted PeerUnlock operations have returned or been destroyed.
3. The designated endpoint close has completed.
4. PeerUnlock has released both the owner's endpoint and all scoped endpoint references.

The task checks Iroh's `is_closed()` after `close().await`, drops its endpoint,
waits for the last subscription and only then publishes. This covers the
shared Rust client. It excludes foreign result consumption, completion of
every upstream task, release of all sockets and buffers, erasure of every
secret copy, remote acknowledgement, application delivery and unlock outcome.

### Runtime, failure and cancellation

There is no suspension between taking Ready, signalling cancellation and
dispatching cleanup. The task runs on the existing Tokio handle captured at
open. It owns the endpoint and two senders, with no reference back to Client.
Dropping the Tokio join handle detaches the task. A separate watch channel
carries a single success notification. Each caller clones the original
receiver, whose version stays unchanged. Even after the sender drops, a
late clone sees a published change. Without that change, channel closure
means failure. This handles an interrupted Iroh close that returns with
`is_closed() == false`, task unwind and runtime shutdown that drops the task,
including before it runs. Iroh exposes no detailed close result. Failures
handled internally by Iroh may be invisible.

The CLI continues to own raw endpoints lexically and join its Status workers.
Tests exercise Client on Tokio's multi-thread scheduler as used by the CLI,
and on a current-thread scheduler. Native-host Kotlin calls use the pinned
UniFFI Tokio integration and async-compat's shared fallback thread. Cleanup
can run without polling the first waiter. A suspended foreign operation still
requires foreign polling or destruction to release its subscription. Do not
park a call and wait for shutdown on the only path that can release it.
A stalled executor or upstream join can leave Closing pending indefinitely.
Process abort provides no receipt. There is no watchdog or second runtime.

## API, unlock safety and Android handoff

Rust `Client::shutdown` now returns `Result<(), ShutdownFailed>`. The
[mobile adapter](../mobile/src/lib.rs) returns `Result<(), ClientError>`.
Kotlin retains suspend `Unit` on success and can throw the appended
`ClientException.ShutdownFailed`. A void return could silently acknowledge a
lost owner. The generated shutdown checksum changed from 12153 to 61277.
Regenerate and consume the library and Kotlin together. No release version,
wire format, ALPN, dependency pin, timeout, scheduling policy or daemon change.

For the later Android review, audit exhaustive exception handling, including
cleanup inside `use` and permit release in `finally`. Protect opening,
collection, delivery ownership and teardown across cancellation. On shutdown
failure keep outstanding ownership accounted for, quarantine the failed slot
and surface cleanup failure separately. Do not free capacity merely because
an exception unwound the owner. A cancelled waiter can rejoin on the retained
wrapper. Dispose of it after successful settlement. Keep four ordinary and
two sensitive endpoint slots, four reads per checker collection and
per-enrollment serialization. No Android source changed.

Ordinary retirement only signals its own session. The separate transaction
owner still needs fresh authenticated Awaiting Status, the same pin and exact
request ID, and explicit single-use authorization. Both dials require
X25519MLKEM768. A rejected Unlock maps to `NotSubmitted(Cancelled)` before
submission. The original submission path still writes at most once. Once
writing may begin, loss of a valid result remains unconfirmed. Neither
shutdown, waiter cancellation nor guard release can recall a passphrase.
Preserve write-ahead uncertainty and never automatically retry. Only native
`ObservedUnlocked` establishes observed target activation, independently of
boot completion.

### Production complexity

Physical lines including comments, blanks and module registration, excluding
external test files, measured with `wc -l` against the base revision.

| File | Before | After |
| --- | ---: | ---: |
| crates/client/src/lib.rs | 339 | 405 |
| mobile/src/lib.rs | 226 | 231 |

The client previously held an endpoint and one cancellation sender. It adds
one synchronous mutex, a runtime handle, one completion channel and one task
per retirement. No task per read. Tokio `rt` is now explicit and
`rt-multi-thread` is a test feature. Compared locked `cargo tree -e normal
--prefix none --format '{p} {f}'` before and after for both musl hosts,
Apple Silicon and both Android targets. Production package and feature
lists matched after normalizing checkout paths. Updated the [review inputs](../nix/licenses/reviewed.json)
for the client manifest and the inspected generated Kotlin only. Notice
digests and both Cargo locks are unchanged.

## Host evidence

Linux x86_64, Rust 1.99.1, Cargo 1.99.0, debug builds, disposable identities
and loopback peers. The locked workspace passed 94 tests including doctests
(counting each top-level harness once), the client alone passed 14 and the
separate mobile workspace passed 5. Builds, formatting and Clippy passed.
The offline license and candidate fixtures passed 4 and 12 tests respectively.

- [Unit tests](../crates/client/src/tests.rs) hold admitted ownership past
  endpoint close, check cancellation before the first receiver wait, race
  admission against two waiters at a barrier and exercise interrupted close,
  a panicking task holding the sole settlement sender and a stopped runtime.
- [Network tests](../crates/client/tests/network.rs) cover successful and
  erroneous returns, dropped calls, three abandoned waiters, concurrent and
  repeated joins, late first polls and permanent rejection. Two fully
  received requests with replies withheld isolate sibling cancellation across
  three same-key replacements.
- [Mobile tests](../mobile/src/tests.rs) retain both sides of stream
  admission and dropped delivery. An additional test holds a received
  submission across ordinary retirement, then retires its own client and
  checks delivery uncertainty.

### UniFFI 0.33.0

Generated Kotlin from the locked host cdylib. The diff against the 50A
binding was confined to the shutdown checksum, exception handling and the
new error variant. SHA-256 was
`85cf515c8e818379857aa551b8a34da1e82725d6ff7eba9b9ea5a6940d5974bc`.
[HostBinding](../mobile/tests/HostBinding.kt) passed against an unprivileged
direct-only daemon with no disk backend. Alongside the existing checks, a
suspended Status survived destruction of its wrapper while a second wrapper
retained the same session. Two shutdown waiters were cancelled before the
event loop resumed the read. The read returned native Cancelled, a later
waiter settled, a new read was rejected and repeated shutdown succeeded.

[ReadyResult](../mobile/tests/ReadyResult.kt) uses the generated Kotlin
`uniffiRustCallAsync` loop, real native constructors, poll and free, and a
test callback that cancels the Job on Wake or Ready before forwarding to the
generated continuation. It checks one free and rejects collection in the
Ready cases. This deliberately forces the vulnerable interval. It measures
neither the frequency in ordinary application use nor device behavior.
An exploratory run found that open can complete without a Wake. The final
probe collects those fast results, shuts them down and counts only actual
Wake cancellations, with at most 16 tries. No generated code was edited.

Three separate final JVMs gave the same Linux process socket counts.
Samples follow a 250 ms pause.

| Stage in each JVM | Socket descriptors |
| --- | ---: |
| Four collected opens with normal shutdown and wrapper disposal | 0 |
| Four opens cancelled while pending at Wake | 0 |
| Eight ready invalid-pin Status errors discarded, session retired | 0 |
| Four ready opens discarded | 12 |
| Eight ready opens discarded cumulatively | 24 |
| After another three seconds and sample delay | 24 |

The separate 50A Python ABI probe also gave 0, 12 and 24 sockets across
normal disposal and the two discard batches. The warm settled handle retained
zero sockets even before wrapper free in that run. ABI cancel alone left two
while pending until free. The pinned Rust future lowers before Ready.
Clearing its slot without complete loses the raw Arc handle and strands the
endpoint. The Status error experiment confirms skipped collection.
Serialized error-buffer retention is inferred from the pinned
`RustCallStatus` and `RustBuffer` ownership described in [50A §5](50A-native-client-lifecycle.md#5-exact-uniffi-boundary).
No allocation counts or retained bytes were measured for errors or successful
Status results.

**Separate upstream work.** Prefer retaining owned Rust results until
complete, with exactly-once disposal of unclaimed values including errors.
For a Kotlin-only correction, a generator could arbitrate Ready versus
cancellation and complete and dispose of an unclaimed result with its
type-specific converter before final free. It must distinguish a real result
from a cancellation signal, handle nested handles, errors and panics, and
avoid double collection or release. ABI cancel alone cannot recover an
already lowered value. A template change would diverge from the pinned
generator until upstreamed. Review ABI compatibility and regenerated
checksums, test both race orders and late callbacks, measure allocations
and handles on the host, and qualify both Android ABIs and protected
handoffs before adoption. No patch or repin here.

### Other bounded experiments

Replayed the [50A probes](50A-native-client-lifecycle.md#appendix--optional-probe-sources)
with the Rust join sequence adapted below. One run took 92.43 s. Process
snapshots include unrelated runtime work and allocator effects.

- After 20 partial opens, the process returned to 7 descriptors, zero
  sockets and zero live Tokio tasks. The same counts appeared after the
  first idle shutdown with its client retained, and at cycles 10 and 50.
  RSS at both later samples was 28,596 KiB. Ten dropped silent dials
  each allowed a successful replacement read.
- Dropped the first active shutdown waiter. The next was still pending
  at 15 µs. The active operation and a late read both returned Cancelled.
  The join finished at 2.999 s. Same-key replacement and Status took 28.8 ms.
- A stalled loopback lookup still had an open connection and a registered
  remote after the additional 62 s idle interval. Closing and dropping the
  endpoint led to EOF. Abandoning a raw Iroh close still left
  `is_closed() == false` after the second raw close. Last drop returned the
  process to zero sockets in the later sample.

These samples establish no resource plateau, wall-clock bound or transport
release guarantee. Cancellation can leave queued lookup work, draining
connections, actor tasks and library buffers. Partial bind still lacks a
cleanup receipt. For the next latency investigation, measure synchronous
poll duration on Android Main.immediate, especially interface enumeration
during bind, separately from dispatcher delay and network waits. Entering a
Tokio context still allows inline foreign-thread work. No production phase
reporting or causal diagnosis of phone stalls here.

## Reproduction

Run from the repository root with populated Cargo caches.

```bash
set -eu
export CARGO_NET_OFFLINE=true
cargo build --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p peerunlock-client
cargo test --locked --workspace
cargo build --locked --manifest-path mobile/Cargo.toml
cargo fmt --manifest-path mobile/Cargo.toml -- --check
cargo clippy --locked --manifest-path mobile/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path mobile/Cargo.toml
python3 -B nix/tests/licenses.py
python3 -B nix/tests/candidate.py
git diff --check
```

The optional host experiments below use Linux, Bash, Python 3, UniFFI
bindgen 0.33.0, JDK 21, Kotlin 2.2.10, coroutines-core-jvm 1.10.2 and JNA
5.17.0. Set `CP` to the classpath containing Kotlin stdlib, coroutines and
JNA. The host run used temporary JVM and compiler tools outside the project.
Use bounded disposable processes for the deliberate leaks.

```bash
set -eu
ulimit -c 0
umask 077
d=$(mktemp -d)
(cd mobile && uniffi-bindgen generate target/debug/libpeerunlock_mobile.so \
  --language kotlin --config bindings.toml --out-dir "$d/kotlin" --no-format --metadata-no-deps)
binding=kotlin/uniffi/peerunlock_mobile/peerunlock_mobile.kt
python3 - "$d" "$binding" <<'PY'
import hashlib, json, sys
from pathlib import Path
review = json.loads(Path("nix/licenses/reviewed.json").read_text())
for path, expected in review["inputs"].items():
    assert (hashlib.sha256(Path(path).read_bytes()).hexdigest() if Path(path).is_file() else None) == expected
assert hashlib.sha256(Path(sys.argv[1], sys.argv[2]).read_bytes()).hexdigest() == review["android"][sys.argv[2]]
PY
kotlinc -classpath "$CP" -d "$d/host.jar" "$d/$binding" mobile/tests/*.kt
host=(timeout 35 java -Xmx512m -Djna.library.path="$PWD/mobile/target/debug" -cp "$d/host.jar:$CP")
(
  dir=$(mktemp -d)
  daemon=target/debug/peerunlockd
  server=$("$daemon" --identity-file "$dir/server" init)
  python3 -c 'import sys; sys.stdout.buffer.write(bytes([42])*32)' > "$dir/client"
  client=$("$daemon" --identity-file "$dir/client" id)
  port=$(python3 -c 'import socket; s=socket.socket(type=socket.SOCK_DGRAM); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
  "$daemon" --identity-file "$dir/server" serve --direct-only --listen-address 127.0.0.1 \
    --listen-port "$port" --authorized-peer "$client" > "$dir/log" 2>&1 &
  pid=$!
  trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true; rm -rf "$dir"' EXIT
  "${host[@]}" HostBindingKt "$server" "127.0.0.1:$port"
)
"${host[@]}" ReadyResultKt
```

For the optional 50A replay use a temporary source copy. Poll the second
joiner once before driving the suspended sibling. Awaiting the join first
would leave that sibling unable to release its ownership.

```bash
set -eu
ulimit -c 0
d=$(mktemp -d)
cp -R Cargo.toml Cargo.lock crates "$d/"
doc=review/50A-native-client-lifecycle.md
awk '/^```python$/{p=1;next} /^```$/{p=0} p' "$doc" > "$d/abi.py"
timeout 25 python3 "$d/abi.py"
awk '/^```rust$/{p=1;next} /^```$/{p=0} p' "$doc" | sed '
  /let mut first = Box::pin(c.shutdown());/,/first.await;/ {
    s/c.shutdown().await;/drop(first); let mut second = Box::pin(c.shutdown()); assert!(second.as_mut().poll(\&mut Context::from_waker(Waker::noop())).is_pending());/
    s/first.await;/second.await.unwrap();/
  }
  s/"second {:?}"/"second pending {:?}"/
  s/"first {:?}"/"joined {:?}"/
  s/shutdown().await;/shutdown().await.unwrap();/g
' > "$d/crates/client/tests/lifecycle.rs"
export CARGO_TARGET_DIR="$PWD/target"
(cd "$d" && cargo test --offline --locked -p peerunlock-client --test lifecycle --no-run &&
 timeout 155 cargo test --offline --locked -p peerunlock-client --test lifecycle -- --nocapture)
```

## Maintainer qualification

The maintainer reported that all three requested checks passed for Review 50B.

| Check | Command |
| --- | --- |
| Comprehensive root gate | `nix flake check -L` |
| Linux client and daemon packages | `nix build -L .#peerunlock .#peerunlockd` |
| Mobile archive | `nix build -L ./mobile` |

The agent ran the host checks above. Release candidate verification still
checks the archive's arm64-derived Kotlin against the reviewed digest, along
with both native libraries and the notices. Android app integration, device
testing and public-network qualification remain separate.
