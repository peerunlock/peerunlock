# Review 50A — Native client lifecycle, cancellation and deadlines

Investigation for maintainer discussion, 2026-12-13. No implementation or policy change.

## Decision in brief

**Keep the Android owners and limits. Make retirement joinable before attempting to shorten it.** An ordinary Status already has an independent cancellation unit, its Rust future. A client-wide cancellation is too broad for row replacement. The strongest small improvement is to close admission permanently on retirement and let every shutdown caller await the same cleanup, even if the original waiter leaves. Keep one protected opening owner. Defer an opening handle until there is evidence that retiring binds are holding slots too long.

Three results change how we should interpret settlement.

* **A ready open can leak an entire endpoint across UniFFI.** Freeing eight ready futures without collecting their results left 24 socket descriptors in the host process. The current Android owner deliberately collects late handles. Removing that protection to cancel opens would expose this failure.
* **A query can stop while its discovery work continues.** A controlled lookup outlived its caller's timeout. Repeated callers can attach to the same outstanding lookup. Per-read permits limit live application reads, but cannot bound all retained transport state.
* **A repeated close can return early.** In one run the second shutdown returned in 37 µs while the first took 3.00 s. Abandoning the first close and calling again did not finish the sequence. A timeout around close would introduce this failure mode.

None establishes why polling stalled on the phone. The 20 + 20 + 5 seconds are separate cooperative wait budgets. There is **no guaranteed wall-clock bound** on a cold read, foreign cancellation, successful shutdown or last socket release.

**Evidence key.** **G** denotes a documented guarantee or a PeerUnlock invariant enforced by ownership or checks. **I** denotes behavior of the pinned implementation. **E** denotes this review's measurements. **U** denotes a hypothesis, missing guarantee or untested environment. Proposals below are conditional on approval.

## 1. What shipped

| Evidence | Revision or pin |
| --- | --- |
| [Android v0.2.1 release metadata][build], code 4 | Annotated tag object `1e739c408410410166fa4f1448d296f454498d0a`, commit `45f92b72ff4033433fad594eba6f6c512117aaa5`. Signed APK SHA-256 `47ac44875af8cc55569fb0b7536620aec8310945aec00656099ab080813e1024`. |
| [Gradle input][gradle], [digest lock][deps], [released mobile bundle][bundle] | `peerunlock-mobile:0.1.2`, SHA-256 `43b11dba80fe9250ca8dd22d3c78c75850f84c9c8598b2d12ae8ae23aaabfbf3`. Bundle `build.json` points to Rust [v0.1.2][rusttag], `5524f38600ec66247f7a6ed791a87f0bb846f5e5`. |
| Generated Kotlin | `kotlin/uniffi/peerunlock_mobile/peerunlock_mobile.kt` in that bundle, SHA-256 `a58536c99373b883e0195caea55fadf860a5119fc48ba4d563049c8223288da1`. Line references **K** below are to these bytes. Kotlin 2.2.10, coroutines Android/core JVM 1.10.2, JNA 5.17.0, AGP 8.10.1. |
| Rust checkout | `fe0995b460e95c29fba33e7ce5f5306893f231b1`. Empty diff against the released commit for `crates/`, `Cargo.toml`, `Cargo.lock`, `mobile/` and root flake inputs. Later docs and [46A](46a-status-query-latency.md) discuss earlier Android behavior. They do not select the deployed library. |
| [Mobile lock](../mobile/Cargo.lock) and [workspace lock](../Cargo.lock) | Both have Iroh, iroh-base, iroh-dns, iroh-relay 1.6.0 ([source][iroh]), Noq, noq-proto, noq-udp 1.6.0 ([source][noq]), Tokio 1.54.1, tokio-util 0.7.20, n0-future 0.3.2, n0-watcher 1.0.1, n0-dns-resolver 0.1.1, netwatch 0.20.3, netdev 0.48.1, reqwest 0.13.5, rustls 0.23.46, aws-lc-rs 1.19.0, aws-lc-sys 0.47.0, ed25519-dalek 3.0.0 and zeroize 1.9.2. |
| [Mobile manifest](../mobile/Cargo.toml) and [generator](../mobile/flake.nix#L36) | UniFFI runtime, macros and bindgen 0.33.0 ([source][uni]), macro scaffolding and Tokio, async-compat 0.2.7 default features. Iroh defaults disabled with AWS-LC TLS. No portmapper feature. The shared Rust client crate and CLI do not need UniFFI. |

**E** Downloaded the tagged Android source, release metadata, signed APK and mobile archive. Checked hashes and compared both APK libraries (arm64-v8a and x86_64) byte for byte with the archive. Inspected its generated Kotlin, which also matches the local generated file. The local generated bundle has a different archive digest and was excluded as release evidence. No certificate verification, APK execution or independent build of the release.

**I** [49C-03][handoff3] isolated live-checker cancellation handling and waiting for a whole retired job in simulations. It did not observe either failure on the phone. [49C-04][handoff4] separates observation age from last completion, drops the old presentation timer and retains owners through cleanup. Its maintainer-reported device results are historical evidence. Increasing age alone cannot distinguish unchanged replies, queued work, a stuck call or lost publication.

## 2. Ownership and release

```text
installation store ── disposable seed copy ── opening future
                                                 │ success
pool/preset owner ── Kotlin wrapper ── raw Arc<ClientSession> handle
                                      ↑ cloned per lifted method
Job ── continuation ⇄ UniFFI RustFuture ── operation + watch receiver
                                      │
ClientSession ── Client ── watch sender + Endpoint (Arc<EndpointInner>)
                                          ├─ TLS/key/cache, resolver, lookup services
                                          ├─ actor, network monitor, remote actors, reports
                                          └─ Noq endpoint → transport → UDP / relay actors
call ── resolve waiter → Connecting → PeerConnection → one send/receive pair
                               Noq drivers run on Tokio independently of the call
```

**I** Ownership can overlap. A wrapper has one reference, a method can have another, and drivers can hold the transport past both. There are two distinct runtimes in the source terminology. Iroh's per-endpoint `Runtime` tracks Noq tasks on the current Tokio executor. It does not create a Tokio runtime per endpoint.

| Resource | Creation, sharing and release |
| --- | --- |
| Installation key | Android [IdentityStore][identity] explicitly creates a Keystore AES-GCM key and encrypted 32-byte seed in no-backup storage. Loading is synchronized and fails on broken pairing. [NetworkSessions][sessions] reads on IO, checks the lifetime job and wipes the array in `finally` after open returns or fails. The encrypted installation survives retirement. The [CLI](../crates/cli/src/main.rs#L135) loads a [strict file identity](../crates/core/src/identity.rs#L60) through a zeroizing seed buffer. Neither path rotates on failure. |
| Native secret copies | K 192–224, 1227–1242, 1982 and [mobile](../mobile/src/lib.rs#L69) copy ByteArray into a length-prefixed RustBuffer. UniFFI [lifts Vec][vec] into a new allocation and [disposes the serialized buffer][lift] without a wipe guarantee. `SecretBytes` immediately owns the lifted vector in `Zeroizing`, including before first poll. Open derives an Iroh key and drops that vector before DNS. [SecretKey][key] clones are separate zeroize-on-drop signing keys. The endpoint's [TLS configuration][tls], relay setup and Pkarr publisher can retain key material, verifiers and cached tickets until their own last drops. Shutdown does not wipe the installation or every library, allocator or JVM copy. |
| Android ownership | One deferred per Boolean preset per pool. The process-wide 4 ordinary and 2 transaction slots cover the owner from before seed read through shutdown and wrapper disposal. A reader only awaits the deferred. Retirement cancels the supervisor, clears the map, and cancels queued acquisitions. An admitted owner uses `NonCancellable` around open, then `use`, `cancelPending`, protected `shutdown` and wrapper close, even for a late result. An exception removes the failed opening. [StatusChecks][checks] separately serializes by enrollment before one of four read slots **per checker collection**. The endpoint slots alone are global. Read settlement in `finally` means that read unwound. Four unsettled reads can occupy all four slots, and one blocked predecessor can stop its enrollment before a permit. Other owners and endpoint work may continue. |
| Endpoint and resolver | [Mobile open](../mobile/src/lib.rs#L150) builds a fresh explicit resolver from LinkProperties IP literals, including for direct sessions. [Client::open](../crates/client/src/lib.rs#L250) moves it into one builder. [DNS builder and reset][dns] share resolver/cache state by reference within an endpoint. There is no system-default JNI lookup in this construction. Empty or failed primary DNS can use the default deferred public fallback tier. Resolution is demand-driven. Cached sockets, reset generations and HTTP clients can outlive one lookup. The CLI uses Iroh's system-default construction. |
| Presets and actors | [Minimal and N0][presets] both have IP transports. Direct requires a numeric hint, with no discovery or relay and no net report for an empty relay map. CLI loopback fixtures also narrow the bind. N0 takes only the pin on mobile and adds default relays, DNS TXT, HTTPS Pkarr resolution and a [publisher task][pkarr]. The publisher's last guard requests abort. [Relay transport][relay] owns an abort-on-drop actor and queues. The socket actor owns the monitor and remote map. [Reports][reports] have their own tasks, cancellation tokens and socket references. Clearing lookup services stops publication ownership but already created streams can persist until actors exit. |
| Connections and streams | Each query owns a fresh dial. [Connecting][connecting] holds an endpoint clone and Noq reference. Registration enqueues a strong connection clone, downgraded by the remote actor to a weak handle. [Noq drivers][nconn] progress separately. Last user reference normally initiates implicit close. After verification [PeerConnection::drop](../crates/client/src/lib.rs#L139) explicitly closes even on cancellation. Streams retain connection references. [Send drop][send] attempts FIN when possible and [receive drop][recv] can stop unread data. Neither rolls back bytes. Transport buffers and draining state end on later driver cleanup. |
| Calls and executor | A client owns one watch sender. Each polled ping, Status or unlock owns a temporary receiver. The FFI future owns lifted arguments and the method's Arc until ready or free. [UniFFI scaffolding][scaffold] wraps the work in [Compat][compat]. Poll and drop enter the current Tokio context or a lazily initialized, shared current-thread fallback driven by a dedicated thread. Foreign calls still poll inline on the invoking thread. Tokio worker progress does not poll a suspended outer FFI future. No session shuts down the shared fallback. The [CLI](../crates/cli/src/main.rs#L205) instead drives one multi-thread runtime per invocation, joins [up to four workers](../crates/cli/src/network.rs#L12) with endpoint clones, then awaits close. |

## 3. Open, cancellation and discovery

**I** [Builder::bind][builder] prepares TLS, tokens, resolver and transport configuration. [EndpointInner::bind][bind] binds transports, can spawn the relay actor, creates the Noq abstract socket and endpoint driver **before** awaiting `netmon::Monitor::new`. Only after that await does it finish the reporter, initialize addresses, spawn the main actor and return the inner value. The builder then attaches lookup services, including the publisher. Successful open means locally bound. It does not wait for a relay, published address or reachable peer.

[Netwatch 0.20.3][netwatch] takes an initial interface snapshot. Its `interfaces/netdev_impl.rs:75–98` enumerates synchronously before awaiting default-route discovery. [Linux/Android route code][route] reads the route file asynchronously and Android can fall back to a fixed `ip route` subprocess with kill-on-drop. Android's `netmon/android.rs` route monitor is a stub. Linux timing cannot establish Android timing.

**I/U — a specific place to measure on Android.** The Android feature tree includes netdev's `android-extra` and `gateway`. [Interface collection][interfaces] can make multiple synchronous netlink dumps, fall back to interface enumeration and [probe for Android context][extras] independently of the explicit DNS resolver. The latter caches a missing context after catching an unwind. [Each netlink receive loop][netlink] checks an absolute two-second deadline and sleeps the calling thread for 5 ms on WouldBlock. This is per dump, inside a bind poll. A denied operation can also fail immediately. Android's owner uses Main.immediate with only seed IO dispatched away. The generated poll can therefore occupy the main thread even though it enters a Tokio context. Measure individual poll duration and main-thread scheduling before blaming the network or assuming a cancellation handle can interrupt this work. File work already dispatched, subprocess exit and synchronous OS/library calls have no PeerUnlock join or preemption guarantee.

**G/I** Dropping an unpolled open drops arguments. Dropping a pending bind stops its state machine and destroys initialized locals. Before construction finishes there is no `EndpointInner::drop` to run. The [Noq endpoint reference and driver][driver] wake on last drop and can exit once connections are gone. Guarded tasks receive abort requests as owners disappear. After construction the last inner drop can invoke Iroh's private abort. None of these paths joins every spawned task on cancellation. A bind error or timeout also takes the applicable drop path. No public builder interrupt, partial endpoint handle or cleanup receipt was found.

For a **raw cancellable** foreign open, Kotlin can free the pending future, subject to polling and dispatcher progress. A completed but unclaimed open has a different hazard in §5. For **released Android**, cancelling an ordinary waiter does neither. The pool's separate owner continues. Retirement can prevent starting after the seed read but cannot interrupt an admitted native bind. This is an intentional trade for ownership safety.

**I/E** [ResolveRemote][resolve] sends a oneshot sender to the actor. On a cache miss [path state][paths] queues it. [The remote actor][remote] owns the merged lookup stream and avoids starting another while one is present. Cancelling the dial drops the receiver. It does not remove its sender from the queue. A path, lookup termination or actor destruction clears pending entries. Nonempty pending requests prevent idle expiry. The [lookup stream contract][lookup] applies when the stream itself drops. The [Pkarr HTTP builder][http] sets no total request deadline and [reqwest 0.13.5][reqwest] defaults to none. If lookup never finishes and no route appears, cancelled waiters can accumulate on a long-lived endpoint. This follows from the queue and idle predicates. The probe below observes persistence, without inspecting queue length or proving infinite retention on production N0.

**Decision.** A PeerUnlock handle could synchronously establish an owner before polling, latch cancellation and race the existing bind against it. A noncancellable collector could receive either failure or the late session and close it. This gives predictable *cooperative control* without an Iroh fork. It cannot preempt a poll, recover a lost lowered handle or certify partial cleanup. A plain timeout, task abort or a second open in parallel does not supply that contract. If device measurements find long synchronous polls, isolating the owned poll from the UI on an existing dispatcher is a separate responsiveness option. Preserve collection and cleanup across the dispatcher handoff.

## 4. Status and cancellation matrix

**G/I** [Android read][model] calls K 1519–1535. The [mobile adapter](../mobile/src/lib.rs#L134) parses the pin and enforces the preset/route combination before [Client::status](../crates/client/src/lib.rs#L281) subscribes. There is no native admission semaphore or closed latch. Each row has a distinct foreign future. The [shared query](../crates/client/src/lib.rs#L153-L241) runs inline inside the cancellation select, with no detached PeerUnlock request worker.

| Boundary or action | What cancellation reaches | What can survive or race |
| --- | --- | --- |
| Queued read, shared opening or Kotlin Job cancellation | Revokes publication first. A suspended cancellable wait unwinds when dispatched. Cancelling a waiter leaves the pool owner alone. | `Job.cancel()` returns before unwinding. Inline JNA calls, a blocked dispatcher and cleanup can delay settlement. |
| Free one pending foreign future / drop one Rust Status | Destroys that call's Rust state and watch receiver, including the losing branch and owned streams. No result is required. | Wakers, actor messages, drivers, queued bytes and other calls can continue. Calling the UniFFI cancel symbol alone has weaker semantics (§5). |
| [Dial][dial] through routing, TLS and registration | Drop stops awaiting actor send/reply, Noq handshake or post-handshake registration/hooks. The pinned ID supplies the expected Ed25519 key even with a numeric address. [TLS verification][verify] and ALPN precede a usable connection. | Other clients of the actor and a queued registration clone may continue. The PeerUnlock close guard does not exist yet. The [dial](../crates/client/src/lib.rs#L153) uses `peerunlock/1` and requires the same authenticated peer over either path. The relay registration minimum is V3. Reachability never changes the pin. Last Noq reference rules apply. |
| Completed dial and stream credit | Synchronous [hybrid check](../crates/core/src/network.rs#L50) rejects missing or wrong X25519MLKEM768 and closes. Only a checked connection attempts `open_bi`. Dropping during that wait closes this connection. | No application 0-RTT, including on resumption. The [daemon](../crates/daemon/src/network.rs#L30) verifies allowlist and group before granting one stream. Matching denial before credit maps to Unauthorized. |
| Write and FIN | `write_all` may have partially queued the Status request. FIN is synchronous. Dropping the guard calls connection close with code zero. | No withdrawal or delivery proof. A peer may process a complete read-only request. Replacing Status is safe. |
| Reply and validation | [Receive](../crates/core/src/network.rs#L92) awaits exact header, bounded payload, then EOF. Partial buffers drop on any branch. Decoding and matching StatusResponse are synchronous. | Partial reads cannot be resumed as a fresh response. An early FIN, invalid length, trailing byte or wrong variant fails. A valid Unavailable is a response. |
| Return and publication | Query samples selected path, drops the connection and returns Status. The mobile adapter discards path, converts the enum and copies an awaiting ID. K completes, lifts and frees. Android publishes only for the current owner. | Poll readiness can race Kotlin cancellation. Late completion has no right to update a retired row or clear its successor. |
| `cancel_pending` | [Watch][watch] `send_replace(())` advances a version even for an equal value. All current subscribers on **that Client**, including ping and unlock, can observe it. Multiple sends can coalesce. | Subscription occurs at first execution, after argument checks. A previous signal is already seen by a new subscriber. No persistent cancellation or protection for created-but-unpolled calls. |
| Close one connection / shut down client | Per-query close affects its own streams. Shutdown broadcasts and starts closing the shared transport. | The former leaves siblings usable. The latter affects all endpoint users but does not await every method, callback or destructor. |

**I** Status and ping use biased `select!`. Cancellation wins when already visible at the cancellation branch. It cannot interrupt the synchronous work in another poll or revoke a ready result. A concurrent send after that check can lose to completion. A subscribed waiter sees a version change even if sent before its first `changed` poll. An earlier send before subscription misses the call by design. A new operation between two broadcasts can see the second. Android retirement signals explicitly and `shutdown` signals again. Shared path state, connection limits, CPU and runtime stalls can still affect sibling latency. There is no independent cancel-by-ID method. Owning and dropping one future suffices for ordinary Rust reads.

## 5. Exact UniFFI boundary

* **G** The [0.33.0 ABI][abi] specifies one callback per poll and requires final free. Kotlin's [prompt cancellation contract][kotlin] can discard even a successful resume before the coroutine proceeds. [Version 1.10.2][kimpl] checks the Job even on the synchronous result path. This guarantee governs delivery to a coroutine. It sets no cleanup latency.
* **I** K 1354–1454 maintains a base count of one, atomic destruction flag and a compare-and-set use count. `callWithHandle` protects cloning and invocation of the scaffolding function. Its decrement occurs **before** the suspension loop. The cloned Arc in the lifted method keeps Rust alive independently. Concurrent methods are possible. `close()` calls `destroy()` once effectively, and the clean action frees the original handle at count zero. A new call fails at zero, but can still increment a positive count while another invocation is in progress despite a destruction request. Cleaner fallback has no timing guarantee. Wrapper destruction neither signals shutdown nor proves the last Arc is gone.
* **I** K 961–1000 and 1460–1560, 2008–2025 call a synchronous FFI constructor, then `suspendCancellableCoroutine` for each poll. Each continuation is inserted into a map. A callback removes it and resumes it with Wake (repoll) or Ready (complete). A wake can arrive on another thread or inline. [The scheduler][scheduler] remembers wake-before-store and invokes callbacks outside its lock. A cancelled continuation may receive a late callback without reviving the Job. Normal execution completes synchronously, lifts and always calls free in `finally`. There is **no** generated call to `rust_future_cancel` in this loop.
* **I** [RustFuture][future] polls the inner future under a mutex. Explicit ABI cancel only marks the scheduler cancelled and notifies continuations. Free cancels the scheduler and clears both inner future and stored result under the mutex. A waker can retain the outer shell. Poll, callback, drop and foreign dispatch require progress. An already executing poll cannot be forcibly interrupted. An unpolled operation has no opportunity to run its Rust body. The [general UniFFI guide][ug] describes cancellation at a higher level. The pinned scheduler and generated code determine this distinction.
* **I** K 334–365 and 1642 onward lift declared failures as `ClientException` variants. [Mapping](../mobile/src/lib.rs#L13-L68) preserves validation, endpoint setup, timeout, unreachable, identity, key exchange, connection, unauthorized, protocol, interrupted and native Cancelled failures. Recognized TLS alerts are mapped specially, other handshake errors can stay generic. Native Cancelled is distinct from Kotlin CancellationException. Unexpected statuses and caught panics can surface as InternalException. Avoid logging their payloads. Live checkers handle failed dependencies and check their own cancellation before publishing.

### The ready-result gap

**I/E — confirmed ABI defect.** `WrappedFuture::poll` lowers the return value **before** notifying Ready. `complete` takes it. Free without complete merely clears the slot. An opaque [Handle][handle] contains a raw Arc reference with no releasing destructor. [RustBuffer][buffer] also lacks Drop and [error buffers][calls] use ManuallyDrop. Discarding an already lowered success from open can strand the entire session, including key copies. The analogous Status or error race can lose a serialized buffer. The completed Status method has already released its operation and session reference. Buffer retention was inferred from source, not measured. See [UniFFI #3009][leak].

The vulnerable interval is after lowering and before collection, including cancellation winning at the Ready continuation. A Wake alone does not mean an output has been lowered. Once a wrapper has been lifted, its recipient still needs ownership across any subsequent cancellable dispatcher handoff. The ABI probe forces the missing-complete sequence. **U** Its frequency on a device is unknown. Android's protected open and shutdown avoid ordinary Job cancellation there. Status is deliberately cancellable. Simply adding the ABI cancel call would not recover a lowered value.

## 6. What shutdown actually waits for

**I** [Mobile shutdown](../mobile/src/lib.rs#L220) forwards to [Client::shutdown](../crates/client/src/lib.rs#L304). It borrows the client. On first poll it broadcasts, then awaits [Iroh close][close]. The following order matters.

1. Return immediately if already closing or closed. Otherwise cancel the start token, stop reports, clear lookup services and invoke [Noq endpoint close][nep]. Noq records closure under its state lock, sends Close to existing drivers and refuses subsequent dials. A concurrent method can still subscribe, enter resolution, race the cutoff or return a transport error instead of Cancelled. Iroh's initial `is_closed` checks the final flag. PeerUnlock has no earlier admission barrier.
2. Await `wait_all_draining`. This waits for zero active connections, a good-faith effort to communicate close. It differs from `wait_idle`, which waits through draining. A peer close can accelerate progress. There is no requirement for a positive remote acknowledgement or application delivery. [Noq's local close timer][pto] uses the smaller of three times the maximum path probe timeout and 60 seconds **when armed**. Driver polling, event delivery and all other shutdown work are outside that timer.
3. Cancel actor tokens. Take the main abort-on-drop handle and allow 100 ms for it to finish. Expiry requests abort. [Iroh runtime shutdown][runtime] signals cancellation, closes its task tracker and awaits tracked Noq tasks without a timeout. Then set the final closed flag. Separately spawned report, relay, monitor, resolver and transport work has no single public join covering every last reference.
4. Drop wrappers, calls and remaining endpoint clones. [Iroh's close documentation][closedoc] explicitly ties UDP release to dropping all endpoint clones. A finished close can leave sockets open. The [IP transport][ip] owns an Arc to the UDP socket. Connection senders, actor tasks and transport references can extend its lifetime. Noq connection close, endpoint close and last local descriptor release are three different events.

**Concurrency.** Repeating the request after completion is harmless for the transport. During closure a later caller can return immediately. The initial test and token cancellation are separate operations, so overlapping threads can both pass the test. The actor handle is taken under a mutex. This is neither a single-flight join nor a documented concurrent settlement barrier. [Endpoint::closed()][closedtoken] listens to the **start** token. `is_closed()` reads a different final flag. Dropping a partially polled close can leave the start token set, later closes short-circuited and the flag false. Last-inner [drop][drop] normally requests private abort without waiting. Even that abort skips an already closing socket. Ordinary field destructors still run. Last drop can be faster and gives weaker evidence.

**U** No PeerUnlock upper bound surrounds drain or tracker wait. If a driver cannot make progress or a caller stops polling, the wait can persist indefinitely. This is not a demonstration of an infinite wait with a healthy deployed runtime. There is no public force-and-join primitive on Iroh Endpoint. Lower-level Noq close is already used internally. Enclosing the wait in a timeout and releasing a permit would confuse an abandoned waiter with successful cleanup.

## 7. Deadline inventory

**G/I** [Core limits](../crates/core/src/network.rs#L20-L74), [client](../crates/client/src/lib.rs#L153-L241), [submission](../crates/client/src/submission.rs#L46) and [protocol](../docs/PROTOCOL.md#admission-and-deadlines) agree. Each Tokio `timeout` creates a fixed monotonic deadline relative to construction within the polled phase. It does not slide with traffic. [Tokio 1.54.1][timeout] polls the inner future first, so a ready result can even win on a late poll. Expiration drops the losing future when observed. It cannot preempt synchronous work or force re-entry from Kotlin.

| Start | Budget and nesting | Expiry and limits |
| --- | --- | --- |
| Android schedule | 30 s between intended starts from read permit admission, overdue starts coalesce. Manual and pull debounces are independently 2 s. One 2 s genuine-background grace, rechecked on return. Lock and relevant network change retire immediately. | These control scheduling and reuse. No ordinary read timeout wraps the whole sequence. Progress uses elapsed time over 25 s from native Status, clamped until settlement. |
| Before bind | Retired-read wait, permits, shared opening wait, installation lock, Keystore, IO dispatch, FFI setup/lift, signing key, DNS build, preset and PeerUnlock transport configuration | No combined deadline. The shared bind may already be running. |
| Calling configured builder's bind | 20 s for Iroh bind including internal TLS, transports, netwatch and service attachment. | Static endpoint setup error on elapsed, separate bind failure otherwise. No readiness wait or partial cleanup receipt. |
| Calling `ep.connect` | Fresh 20 s for the entire address resolution, any needed relay progress, QUIC/TLS, authentication and registration. All share one budget. | TimedOut on elapsed or recognized transport timeout. No-address, pin, negotiation and other failures can return earlier. No separate handshake allowance. |
| After connect | Group verification, construction of checked guard | Synchronous outside both timers. KeyExchange on failure. |
| Entering Status or ping exchange | Fresh 5 s total for stream credit, framing, write, FIN, response reads through FIN and decoding. | TimedOut, otherwise specific exchange error or message. Variant match, selected-path lookup, guard drop, FFI delivery, UI publication and retirement lie outside. |
| Android sensitive attempt | [PeerModel][sensitive] sets elapsed expiry and `withTimeout(120_000)` covering session acquisition, fresh Status and authorization/entry preparation. It rechecks expiry, focus where required and network before dispatch. | A new fallback attempt must recheck. The timer does not bound the protected pool owner, history IO, native delivery or settlement. CLI prompt has no such timeout. |
| New submission dial | 20 s as above, then independent 5 s to obtain authorized credit, 5 s to write including frame construction and FIN, 70 s to receive and decode the result. | Before submission, setup failure can establish non-delivery. Once submission starts, missing or invalid result is unconfirmed. No retries. |
| [Daemon](../crates/daemon/src/network.rs#L21-L137) | Independent 20 s incoming handshake. After credit, one absolute now + 5 s shared by request and Status/ping reply including waiting for client close. Unlock has [1 s local budget](../crates/daemon/src/systemd.rs#L322), [60 s observation](../crates/daemon/src/backend.rs#L55), then new 5 s reply/closure budget. Shutdown worker grace 1 s. | Handshake rejection or exchange failure closes or drops the connection. Observation timeout yields Unknown if deliverable. Synchronous backend work cannot be preempted. The daemon budget does not extend the client's. |
| Cleanup | No deadline for cancellation to be observed, foreign free, shutdown as a whole, last drop or application re-entry. | Actor wait and transport timers below are partial. No end-to-end receipt. |

**Budget arithmetic.** A ready Status can consume 25 s of configured waits, a cold one 45 s. Silent dialing normally uses only the dial allowance. Submission alone can consume 100 s, or 145 s of native waits including one cold open and one fresh check. These are sums of allowances, without rollover, never a defensible wall-time maximum. Four CLI workers can take several waves. No bounded worst-case user-visible completion follows even for one row.

### Internal clocks that affect those waits

**I** These are nested attempts or independent maintenance timers. A new attempt or network update can reset them. None grants extra time to the enclosing PeerUnlock phase.

* [DNS TXT][txt] starts immediately and at nominal offsets 200, 300, 600, 1000, 2000 and 3000 ms with up to ±20% jitter on nonzero offsets. [DNS][dns] uses 3 s per attempt, restarted on resolver reset. Roughly six seconds for a failed stagger is an estimate. [n0 resolver][resolver] races up to three nameservers, staggered by 100 ms, with a 6 s UDP attempt, TCP joining after 900 ms or earlier failure, and 5 s stream attempts. Outer timeouts can drop those futures earlier. Pkarr lookup has the separate HTTP caveat in §3. Publisher retries failures with increasing seconds and republishes after 5 min on success or on change.
* [Relay actor][ra] caps each connect at 10 s, with jittered exponential retry (10 ms to 16 s configuration, no attempt cap). [Relay dial][rd] uses 3 s DNS, 50 ms family preference delay, 250 ms connection staggering and 1.5 s per TCP dial. The actor uses a 3 s undeliverable datagram threshold, 15 s ping interval, [adaptive ping timeout][pingtime] up to 5 s, 60 s inactive non-home cleanup and a 1 s relay close attempt. Neither relay dialing nor its close bounds endpoint lifetime.
* [Socket][reports] schedules periodic reports at 20–26 s, with a [10 s outer wait][reportouter] and [5 s report, 3 s probes/DNS, 2 s captive check][report] after a 200 ms captive delay. Route recheck after network change backs off from 100 ms to 1 s for up to 5 s. Remote actors have 60 s idle and upgrade intervals, 5 s hole-punch spacing and a 3 s datagram send budget. These are conditional on actor state.
* [Iroh QUIC defaults][quic] set 5 s heartbeats, 15 s default path idle and 30 s relay path idle. [Noq][transport] defaults to 30 s connection idle, negotiated with the peer, and 333 ms initial RTT. Idle is resettable. The comment about 10 s in Iroh dial code is not a PeerUnlock connect deadline. For shutdown, §6 distinguishes the capped protocol timer, 100 ms actor grace and untimed joins.

## 8. Sensitive boundary that must survive any change

**G** Follow [transport and trust](../docs/PROTOCOL.md#transport-and-trust), [submission](../crates/client/src/lib.rs#L322), [Android flow][flow] and [transaction owner][sensitive].

1. A visible ordinary Awaiting row can start a fresh check only. Suspend that enrollment, use the dedicated transaction session, authenticate the exact pinned target, require fresh Awaiting and bind its exact 16-byte ID to a single-use prompt. Require explicit authorization. A fallback starts a new check. No cached row, retry timer or phase indicator can authorize submission.
2. Before delivery, cancellation can invalidate the prompt. Android takes it once, persists uncertainty before JNI and rechecks cancellation and authorization after the write. A known pre-call stop or typed native pre-submission error can report NotSubmitted. A missed broadcast alone proves nothing. CLI signals cancel preparation or feed the same phase-sensitive [unlock path](../crates/cli/src/main.rs#L299).
3. Start delivery undispatched and wipe Kotlin input after synchronous handoff. Rust holds a zeroizing `Passphrase` while dialing and verifying again. The vector drops at encoding and the fixed-size [zeroizing frame](../crates/protocol/src/lib.rs#L56) drops before the result wait. Transport retransmission buffers have [different erasure limits](../docs/THREAT-MODEL.md#secret-submission). The first biased select races cancellation against the second dial and stream admission. The second select consumes `SubmissionConnection` and races submission against cancellation without priority. Cancellation can win even before an actual write there, conservatively returning Unconfirmed. Never infer non-delivery by dropping the foreign future or closing transport. Never automatically resend.
4. The independent Sending owner survives ViewModel clearance. Stop waiting, background or lock can retire the transaction endpoint and request interruption, while the submitted call retains responsibility for the result. Ordinary retirement alone cannot cancel this client. Endpoint permits cover handle owners, whereas the sensitive lock and lifted method reference cover settlement. Preserve both responsibilities. If process death or storage failure prevents definitive recording, retain write-ahead uncertainty. Only native ObservedUnlocked supports verified disk success, without attributing causation or boot completion.

Any new admission guard must distinguish refusal **before** submission from loss of the result after it might have started. An operation counter must drop even on foreign future destruction. Never block the executor or wait for a delivery while holding the lock it needs to finish. Avoid exposing a generic replace/cancel-and-retry interface for unlock.

## 9. Empirical evidence and reproduction

**E** Linux host, rustc 1.99.1, Cargo 1.99.0, debug builds, untouched lockfiles. Disposable local peers, no disk backend or production identity. The Rust probe uses a current-thread Tokio test and the actual client, shared bind, protocol and Iroh drivers. The peer is a minimal test responder. The ABI probe uses the host cdylib via Python ctypes to force precise orderings, independently of Kotlin. No Android, JVM, public discovery, successful relay forwarding, privileged VM or Nix qualification here.

One recorded run follows. Elapsed times include the indicated fixture work. Counts are snapshots of process FDs (including directory enumeration), socket symlinks of all kinds and Tokio live tasks on this runtime. They are neither UDP-only nor attributable to a single endpoint. RSS is process-wide and includes runtime initialization, caches and allocator retention.

| Experiment | Observed result |
| --- | --- |
| Drop direct open after its first Pending, 20 cycles | Baseline 7 FDs / 0 sockets / 0 tasks. First pending and immediately after drop both 9 / 2 / 1. Drop took 71 µs. Back to 7 / 0 / 0 at the end with 5 ms between iterations and still there 200 ms later. First-drop return preceded resource release. |
| 50 open/shutdown/drop cycles | First idle shutdown 0.56 ms. With closed client retained, 9 / 2 / 0. Immediately after drop, zero sockets. Cycles 10 and 50 both 7 / 0 / 0. RSS 8,800 KiB at process start, 27,584 after partial opens, 28,204 and 28,228 at cycles 10 and 50. No inference of a memory bound. |
| Ten silent direct dials, then successful reads on the same client | UDP sink received packets. Drop after 25 ms took 26–113 µs. All ten replacements to the responsive peer succeeded. 29 tasks across fixtures immediately after the loop. Sending a broadcast before first poll did not cancel a subsequent read, which succeeded with accept delayed 300 ms. |
| Concurrent and established calls | Broadcast cancelled both subscribers including a silent dial, with responder closure in 1.88 ms. Withholding stream credit then dropping took 1.42 ms through peer close. After observing a complete request, dropping one waiting response took 105 µs, peer saw close at 1.04 ms. An overlapping same-peer Status succeeded and the silent sibling stayed pending. |
| Shutdown while active | First close polled to Pending. Second returned at 37 µs, active dial yielded Cancelled at 64 µs, late Status returned ConnectionFailed. First finished at 2.9995 s. Same-key replacement bound and completed a Status in 40 ms with old closed client still held. |
| Peer loss and appearance | Explicit peer close after request produced Interrupted. Holding the response produced TimedOut at 5.033 s including dial and peer close. Silent UDP gave TimedOut at 20.002 s. Replacing the sink with the correct server after 120 ms let the **original** dial succeed in 1.074 s including server close. No physical interface loss simulated. |
| Relay-capable fixture | N0 with public lookup removed and custom loopback relay map. A local TCP listener saw a connection, no functioning relay. Dropped relay-only query after 250 ms, verified direct Status on that same endpoint, then closed in 2.964 s. After dropping fixtures and 250 ms, 7 / 0 / 0. |
| Discovery persistence | Minimal plus Iroh's Pkarr resolver against a local nonresponding HTTP listener. Query timed out at 20.010 s including fixture setup. Ten further same-ID queries dropped after 25 ms each yielded no second accepted TCP connection. After **another 62 s**, `remote_info` still returned Some, TCP remained open, 19 / 12 / 17 across fixtures. Endpoint close and drop produced EOF by the 250 ms sample. This isolates one resolver, without N0's competing TXT service. |
| Abandon first idle close | Dropped after first Pending. Both a new close and `closed()` returned. After 200 ms `is_closed()` was false with 8 / 1 / 0. At 250 ms after last drop, 7 / 0 / 0, RSS 38,892 KiB. |
| Native UniFFI open, separate process | Warm shutdown left 10 FDs / 2 sockets until handle free, then 8 / 0. On four Wake responses, explicit ABI cancel alone still showed 11 / 2 at 200 ms each, then free returned the batch to 8 / 0. Four normal complete/shutdown/free cycles also gave 8 / 0. Two batches of four **Ready → free without complete** gave 20 / 12 then 32 / 24, unchanged after another 3.2 s. The raw Arc mechanism explains why no foreign owner remains to close those sessions. The bounded probe exits to dispose of them. |

**Replay.** Running the embedded probes again reproduced the Ready/free socket counts, persistence beyond the idle interval, incomplete abandoned close and successful replacements. The second shutdown returned at 29 µs and the first at 2.9993 s.

**Coverage limits.** Timings are individual samples. No forced suspension halfway through a tiny write, precise TLS instruction, JNA callback race, hung Keystore call, actual dropped Android runtime, packet blackhole after a live handshake or independent proof of kernel buffer reclamation. Existing [client tests](../crates/client/tests/network.rs) cover malformed and incomplete frames, pin failure and denial. [Mobile Rust tests](../mobile/src/tests.rs) cover both unlock cancellation regions. Both suites passed here (7 client including doctest, 4 mobile). The [JVM fixture](../mobile/tests/HostBinding.kt) and [Android device fixture][device] were inspected only.

### Commands

Run at the reviewed Rust revision with the review file present. The two optional diagnostic sources are included below so the experiment can be reproduced without installing project files. Use Linux with IPv4/IPv6 sockets, a populated Cargo cache, Python 3, and a disposable host process. Shell timeouts cover the probes even if a poll blocks. Timing-sensitive assertions require the specified pending states. A different scheduler or failure to reach a gate is an inconclusive run.

```bash
set -eu
git diff --exit-code 5524f38600ec66247f7a6ed791a87f0bb846f5e5 fe0995b460e95c29fba33e7ce5f5306893f231b1 -- crates Cargo.toml Cargo.lock mobile flake.nix flake.lock
cargo test --offline --locked -p peerunlock-client
cargo test --offline --locked --manifest-path mobile/Cargo.toml
cargo tree --offline --locked --manifest-path mobile/Cargo.toml -e features -i async-compat
cargo tree --offline --locked --manifest-path mobile/Cargo.toml --target aarch64-linux-android -e features -i netdev
export CARGO_TARGET_DIR="$PWD/mobile/target"
cargo build --offline --locked --manifest-path mobile/Cargo.toml
d=$(mktemp -d)
doc=review/50A-native-client-lifecycle.md
git archive fe0995b460e95c29fba33e7ce5f5306893f231b1 Cargo.toml Cargo.lock crates | tar -x -C "$d"
awk '/^\x60\x60\x60rust$/{p=1;next} /^\x60\x60\x60$/{p=0} p' "$doc" > "$d/crates/client/tests/lifecycle.rs"
awk '/^\x60\x60\x60python$/{p=1;next} /^\x60\x60\x60$/{p=0} p' "$doc" > "$d/abi.py"
ulimit -c 0
timeout 25 python3 "$d/abi.py"
export CARGO_TARGET_DIR="$PWD/target"
(cd "$d" && cargo test --offline --locked -p peerunlock-client --test lifecycle --no-run &&
 timeout 145 cargo test --offline --locked -p peerunlock-client --test lifecycle -- --nocapture)
```

For release provenance, verify the published hashes above before using the archive. These commands assume Bash and unzip.

```bash
d=$(mktemp -d)
cd "$d"
base=https://github.com/peerunlock
curl -fsSL "$base/peerunlock-android/releases/download/v0.2.1/build.json" -o android-build.json
curl -fsSL "$base/peerunlock-android/releases/download/v0.2.1/peerunlock-android-v0.2.1.apk" -o app.apk
curl -fsSL "$base/peerunlock/releases/download/v0.1.2/peerunlock-mobile-v0.1.2-android.tar.gz" -o mobile.tar.gz
sha256sum app.apk mobile.tar.gz
tar xzf mobile.tar.gz
sha256sum kotlin/uniffi/peerunlock_mobile/peerunlock_mobile.kt
for abi in arm64-v8a x86_64; do
  unzip -p app.apk "lib/$abi/libpeerunlock_mobile.so" | cmp - "jniLibs/$abi/libpeerunlock_mobile.so"
done
```

## 10. Findings and candidate contracts

**Confirmed defects and limitations.** The ready-result leak is a concrete upstream defect. The interrupted-close and concurrent-close behaviors are reproducible limitations of using Iroh close as a completion barrier. The client does not remember retirement when admitting a new call. Broadcast cancellation is correct for the documented current subscribers and unsuitable for individual replacement. Persistence of one lookup beyond cancellation is confirmed. Indefinite production retention and a causal connection to the phone stall remain unproven. Preserve the existing [discovery and resource risk assumptions](../docs/THREAT-MODEL.md#resource-availability). Android permits do not bound HTTP response bytes, cached mappings or library-internal queues. [46A](46a-status-query-latency.md) correctly identified independent pending calls, but its proposal to add a caller timeout does not settle these ownership questions.

| Option | Correctness, resources and recovery | Cost, compatibility and tests |
| --- | --- | --- |
| 1. Document current interface | Preserve protected late collection, one shutdown owner, per-future ordinary cancellation, separate transaction ownership and current caps. No new recovery if slots fill. Future consumers can still misuse close or discard ready outputs. | Lowest cost, no upstream or CLI change. Keep Android scheduler and test retirement on device. Document same constraints for other bindings. |
| 2. Strengthen Rust internals **(preferred first)** | Sticky admission cutoff, one owned closing task per retiring endpoint and shared completion. Cooperative cancellation and same outcome for all waiters. A stuck driver still occupies a slot. No secret replay or early release. | Small synchronization and task-lifetime cost, existing Tokio and FFI shapes where possible. CLI free functions retain lexical ownership. Future clients benefit automatically. Test races using gates, including dropped first waiter and failed cleanup. No upstream dependency for this limited contract. |
| 3. Small explicit control surface | Pre-owned opening operation with latched cancel and mandatory result collection. Optionally independent read token if a caller cannot own the future. Can report operation terminal state even when the UI detaches. Does not itself release transport or fix a lost lowered result. | More handles, stale-result races and binding tests. Requires paired mobile release, no wire change, optional for CLI. Keep submission separate. Test cancel before first poll, at bind handoff, after Ready and collector loss. Avoid registries without evidence. |
| 4. Pursue upstream guarantees | Correct disposal of unclaimed outputs, pruning abandoned lookup waiters, cancellation-safe close completion and a local abort/join with defined transport coverage could improve real resource bounds. Executor starvation and process interruption still preclude unconditional deadlines. | Higher lead time. Validate exact fixes with ABI and transport probes before any repin. Iroh changes affect CLI and daemon too. Require security and full transport qualification. Retain protected owners until validated. |

### Minimum next implementation for approval

**Start with tests and option 2, in a separate review.** Model opening as the existing owner, Ready as a client accepting calls, Closing as a permanent cutoff, Closed as a successfully completed local lifecycle, and Failed as a reported failure with no silent reuse. These need not all become public types. Failed opening creates no session. A failed or overdue cleanup must not masquerade as Closed.

* Serialize admission with the first **polled** shutdown. Under one short synchronous guard check Ready, subscribe before releasing the guard, and account for the admitted method. On retirement stop admission first, then signal subscribers outside the lock. No await or callback under the guard. An RAII guard owned by each admitted future retires its count on return **or drop**. Reject queued pre-created calls that first poll after cutoff. Keep reusable broadcast separate.
* Give exactly one task on the existing runtime ownership of close through completion, independent of the first foreign waiter. Concurrent shutdown calls observe a durable terminal result. Keep task ownership bounded by retained endpoint permits. Avoid a self-reference cycle. Close can interrupt work, then wait for admitted guards to leave. Do not delay the cancellation signal behind that wait. A zero-count notification must be race-free. A dead task, panic or runtime loss requires explicit failure handling. If the void method cannot express failure safely, use a small typed result before promising acknowledgement. A waiter timeout only marks overdue work.
* For a useful **PeerUnlock release acknowledgement**, move the endpoint out of Ready into that single owner. Give only admitted operations scoped clones. Drop the owner's endpoint and all such clones before publishing terminal success. Then, assuming executor and foreign polling progress, no leaked references and normal task completion, PeerUnlock can attest to admission closed, operations returned or destroyed, the designated close finished and its endpoint references gone. This does not attest to foreign result consumption, every library task, every socket, secret erasure, remote receipt or unlock outcome. Keep those separate. For a literal transport-release acknowledgement seek an upstream barrier with specified coverage.
* Retain the Kotlin owner and its noncancellable handoffs. Keep all four ordinary endpoint slots, two transaction slots, four reads and per-enrollment serialization. At most the redundant retirement broadcast could later disappear once the atomic cutoff is tested. A native per-operation acknowledgement could replace some retired-read bookkeeping only if it covers pending, completed and cancelled delivery across generations. Ownership caps remain necessary under scheduler stalls. No service, runtime replacement, process boundary or UniFFI replacement is justified.

### Questions for upstream

* [UniFFI #3009][leak] matches the observed Ready/free gap. Can completion defer lowering, or free dispose of every unclaimed object, buffer and error exactly once? Test this with the generated Kotlin continuation, without asking callers to guess whether Ready was genuine or cancellation-induced.
* [Iroh #4604](https://github.com/n0-computer/iroh/issues/4604) describes a dropped dialing runtime on 1.3.0. Android normally has a long-lived fallback. Does 1.6.0 guarantee driver cleanup across runtime loss, interrupted bind and cancelled close? Can concurrent close join the first and can a public local abort report exactly which tasks and sockets are gone? [Drop design history](https://github.com/n0-computer/iroh/pull/3879) provides context.
* [Iroh #4711](https://github.com/n0-computer/iroh/issues/4711) reports a dial near the actor's idle boundary on earlier pins through 1.5.0. Check separately on 1.6.0. That race differs from an actor kept alive by unanswered resolution. Can the latter prune closed oneshot senders, terminate a lookup with no consumers and bound stalled Pkarr exchanges without disrupting siblings?
* Issue reports are leads. No conclusion here depends on current main, an assumed fix or a planned release. No upstream filing was made.

## 11. Measurement and maintainer qualification

**I** [Endpoint observers][observers] expose address updates, online/home relay state, net report and remote snapshots. These can show local readiness and candidates. They do not establish reachability or authentication. `online()` can wait forever without a connected relay and says nothing about lookup completion. Keep it off the critical path. `connect_with_opts` returning Connecting separates resolution and starting Noq from awaiting the completed handshake and registration. [Handshake metadata and paths][pathobs] allow post-handshake inspection, RTT, selected-path snapshots and changes. Neither split isolates exact on-wire TLS duration. [current_path](../crates/client/src/lib.rs#L170) samples only after a successful Status. The binding currently exports no stage or path. Endpoint metrics require a feature absent here.

For a later experiment record monotonic deltas for queue, permit, seed, open entry/return, first candidate, relay ready, dial start, Connecting, authenticated and group checked, credit, write/FIN, complete reply, FFI return, publication, cancel request, future disposal, close start/finish and last-owner drop. Sample actual local descriptor counts separately. Keep only coarse stage, elapsed duration, path class (direct, relay, unknown), outcome class and an ephemeral in-process sequence. No IDs, addresses, requests, credentials, raw exceptions or full Iroh tracing. Compare same-clock intervals and account for sleep and dispatcher delay. If warranted, keep the observer as simple as Opening, Connecting, Exchanging, Cleaning up and Finished. A small read-only phase snapshot with elapsed and phase budget could improve Android's estimate without exposing Iroh types or adding callbacks on a locked poll. Do not claim percent complete or ETA. Defer production reporting, retries, polling and timeout changes.

**Proposed qualification, separate from this report**

1. Extend the host binding fixture to gate before poll, during Pending, around Ready/complete, during shutdown and after wrapper destruction. Count active Rust owners, continuation entries, unclaimed outputs, FD and RSS plateaus. Race single read cancellation with a healthy sibling, retirement and multiple waiters. Verify that dropping a waiter cannot strand future cleanup. Use bounded subprocess tests for deliberately lost results.
2. On a disposable Android installation run [StatusCancellationTest][device] and the [49C-03 trace procedure][handoff3]. Correlate fixed `PeerUnlockPoll` stages with dispatcher delay and native samples. Recreate foreground, grace-boundary returns, lock, DNS/network change, repeated refresh, four blocked reads, exhausted endpoint slots and ViewModel recreation. Compare observation age, last completed check, settlement and actual publication. After a controlled daemon exit watch at least three cycles and test recovery on peer return.
3. Compare warm/cold, direct-only, discovery, confirmed relay-only and cellular paths. Separately stall TXT, HTTPS, relay setup, stream credit and response, interrupt a connected peer without a close packet, and dial around 60 s idle. Measure cancellation-to-return, first replacement success, close-to-last-FD and retained tasks over many cycles. Verify no stale publication or cross-client cancellation. Public-network testing needs disposable enrollments and maintainer-controlled connectivity.
4. In isolated VMs and on disposable clients race ordinary retirement, authorization expiry, background, Stop waiting and process death on both sides of the delivery boundary. Require pin and hybrid refusal, fresh binding, zero or one submission, no replay, conservative durable uncertainty, verified native success only and independent console recovery. For material implementation changes use the maintainer's `nix flake check -L` and applicable mobile archive and Android checks. No new mandatory qualification command proposed.

**Review 50B scope.** Approve or reject the exact local settlement definition, reproduce the Ready race with Kotlin and specify admission, join and failure regressions first. Revisit cancellable open only with a safe collection design. Investigate discovery retention upstream in parallel with that discussion. Leave connection-latency policy for a subsequent measured review.

[abi]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi/rustfuture/mod.rs#L125
[bind]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket.rs#L873
[buffer]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi/rustbuffer.rs#L18
[build]: https://github.com/peerunlock/peerunlock-android/releases/download/v0.2.1/build.json
[builder]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/endpoint.rs#L230
[bundle]: https://github.com/peerunlock/peerunlock/releases/download/v0.1.2/peerunlock-mobile-v0.1.2-android.tar.gz
[calls]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi/rustcalls.rs#L43
[checks]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/StatusChecks.kt#L135-L260
[close]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket.rs#L1137
[closedoc]: https://docs.rs/iroh/1.6.0/iroh/endpoint/struct.Endpoint.html#method.close
[closedtoken]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket.rs#L416
[compat]: https://github.com/smol-rs/async-compat/blob/6aa16ae23d55235191081e517230be9e501049c8/src/lib.rs#L547-L598
[connecting]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/endpoint/connection.rs#L317
[deps]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/package-deps.json
[device]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/androidTest/java/org/peerunlock/android/StatusCancellationTest.kt#L50
[dial]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/endpoint.rs#L1096
[dns]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh-dns/src/dns.rs#L513-L554
[drop]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket.rs#L1217
[flow]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/UnlockFlow.kt#L96-L170
[future]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi/rustfuture/future.rs#L109
[gradle]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/build.gradle.kts#L74-L82
[handle]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi/handle.rs#L60
[handoff3]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/review/49B-android-state-machine.md#L227-L250
[handoff4]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/review/49B-android-state-machine.md#L3-L80
[http]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/util.rs#L10
[identity]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/IdentityStore.kt#L22
[iroh]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/Cargo.toml
[key]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh-base/src/key.rs#L260
[kimpl]: https://github.com/Kotlin/kotlinx.coroutines/blob/1.10.2/kotlinx-coroutines-core/common/src/CancellableContinuationImpl.kt#L290-L337
[kotlin]: https://kotlinlang.org/api/kotlinx.coroutines/kotlinx-coroutines-core/kotlinx.coroutines/suspend-cancellable-coroutine.html
[leak]: https://github.com/mozilla/uniffi-rs/issues/3009
[lift]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi_converter_traits.rs#L231
[lookup]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/address_lookup.rs#L555
[model]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/PeerModel.kt#L312-L320
[nconn]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq/src/connection.rs#L1420
[nep]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq/src/endpoint.rs#L351
[netwatch]: https://github.com/n0-computer/net-tools/blob/900a2e64d244f21bbf0dfd610506d511fae5a45a/netwatch/src/netmon/actor.rs#L58
[noq]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq/Cargo.toml
[observers]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/endpoint.rs#L1317
[pathobs]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/endpoint/connection.rs#L1184
[paths]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket/remote_map/remote_state/path_state.rs#L155
[pingtime]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh-relay/src/ping_tracker.rs#L5
[pkarr]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/address_lookup/pkarr.rs#L320
[presets]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/endpoint/presets.rs#L41
[pto]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq-proto/src/connection/mod.rs#L6699-L6708
[quic]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/endpoint/quic.rs#L154
[ra]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket/transports/relay/actor.rs#L69
[rd]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh-relay/src/defaults.rs#L32-L54
[recv]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq/src/recv_stream.rs#L627
[relay]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket/transports/relay.rs#L52
[remote]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket/remote_map/remote_state.rs#L871
[report]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/net_report/defaults.rs#L10
[reportouter]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/defaults.rs#L129
[reports]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket.rs#L790
[reqwest]: https://github.com/seanmonstar/reqwest/blob/de55373434f07f42926599dbb5a88550d8e55112/src/async_impl/client.rs#L300-L315
[resolve]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket.rs#L1324
[resolver]: https://docs.rs/crate/n0-dns-resolver/0.1.1/source/src/resolver.rs#91
[route]: https://github.com/n0-computer/net-tools/blob/900a2e64d244f21bbf0dfd610506d511fae5a45a/netwatch/src/interfaces/linux.rs#L44-L142
[runtime]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/runtime.rs#L35
[rusttag]: https://github.com/peerunlock/peerunlock/commit/5524f38600ec66247f7a6ed791a87f0bb846f5e5
[scaffold]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_macros/src/export/scaffolding.rs#L288-L316
[scheduler]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi/rustfuture/scheduler.rs#L10
[send]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq/src/send_stream.rs#L417
[sensitive]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/PeerModel.kt#L450-L608
[sessions]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/NetworkSessions.kt#L20-L94
[timeout]: https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/time/timeout.rs#L205-L227
[tls]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/tls.rs#L27
[transport]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq-proto/src/config/transport.rs#L589
[txt]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/address_lookup/dns.rs#L18
[ug]: https://mozilla.github.io/uniffi-rs/latest/internals/async-ffi.html
[uni]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/Cargo.toml
[vec]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi_converter_impls.rs#L360
[verify]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/tls/verifier.rs#L33
[watch]: https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/watch.rs#L1381-L1412

[driver]: https://github.com/n0-computer/noq/blob/e7ccaf74afc63b29003f48c817cb6ac4260684a9/noq/src/endpoint.rs#L453-L490
[ip]: https://github.com/n0-computer/iroh/blob/9432590936f1bb9b7ad6d3933d5584c0da1478fd/iroh/src/socket/transports/ip.rs#L20
[interfaces]: https://github.com/shellrow/netdev/blob/df195cc2e55c93645c1f84c7ce6ad41edf92abcc/src/os/android/interface.rs#L157-L260
[extras]: https://github.com/shellrow/netdev/blob/df195cc2e55c93645c1f84c7ce6ad41edf92abcc/src/os/android/api.rs#L29-L84
[netlink]: https://github.com/shellrow/netdev/blob/df195cc2e55c93645c1f84c7ce6ad41edf92abcc/src/os/linux/netlink_io.rs#L174-L218

## Appendix — Optional probe sources

[Review 51](51-connection-latency.md) updated the pending-open trials.
An immediate success is collected and retired. Check the reported counts
against the targets of 20 Rust drops and four ABI cancellations. A short
count is inconclusive. For 50B and later use the
[shutdown adaptation](50B-native-client-retirement.md#reproduction).

<details>
<summary>Rust lifecycle probe for the temporary workspace</summary>

```rust
use iroh::{Endpoint, EndpointAddr, RelayConfig, RelayMap, RelayMode, SecretKey, endpoint::presets};
use peerunlock_client::{Client, QueryError, address, query};
use peerunlock_core::network::{bind, receive};
use peerunlock_protocol::{ALPN, Message, Status};
use std::{
    fs,
    future::Future,
    net::UdpSocket,
    task::{Context, Waker},
    time::{Duration, Instant},
};
use tokio::time::sleep;
fn key() -> SecretKey {
    SecretKey::generate()
}
fn snap(label: &str) {
    let f: Vec<_> = fs::read_dir("/proc/self/fd").unwrap().flatten().collect();
    let sockets = f
        .iter()
        .filter(|x| fs::read_link(x.path()).is_ok_and(|p| p.to_string_lossy().starts_with("socket:")))
        .count();
    let m = fs::read_to_string("/proc/self/status").unwrap();
    println!(
        "{label}: {} {sockets} {} {}",
        f.len(),
        tokio::runtime::Handle::current().metrics().num_alive_tasks(),
        m.lines().find(|s| s.starts_with("VmRSS")).unwrap()
    );
}
async fn pause(ms: u64) {
    sleep(Duration::from_millis(ms)).await
}
async fn open() -> Client {
    Client::open(key(), true, None).await.unwrap()
}
async fn local() -> Endpoint {
    bind(
        Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .alpns(vec![ALPN.to_vec()]),
        key(),
    )
    .await
    .unwrap()
}
fn addr(s: &Endpoint) -> EndpointAddr {
    address(s.id(), Some(s.bound_sockets()[0]))
}
async fn reply(s: &Endpoint, mode: u8) {
    let c = s.accept().await.unwrap().await.unwrap();
    c.set_max_concurrent_bi_streams(1u32.into());
    let (mut tx, mut rx) = c.accept_bi().await.unwrap();
    assert_eq!(receive(&mut rx).await.unwrap(), Message::StatusRequest);
    match mode {
        0 => {
            tx.write_all(&Message::StatusResponse(Status::NotAwaiting).frame())
                .await
                .unwrap();
            tx.finish().unwrap();
        }
        1 => c.close(0u32.into(), b""),
        _ => {}
    }
    c.closed().await;
}
async fn success(c: &Client, s: &Endpoint) {
    let (r, ()) = tokio::join!(c.status(addr(s)), reply(s, 0));
    assert_eq!(r, Ok(Status::NotAwaiting));
}
#[tokio::test]
async fn lifecycle() {
    snap("base");
    let mut partial = 0;
    for _ in 0..80 {
        let mut b = Box::pin(Client::open(key(), true, None));
        if let std::task::Poll::Ready(result) =
            b.as_mut().poll(&mut Context::from_waker(Waker::noop()))
        {
            let c = result.unwrap();
            c.shutdown().await;
            continue;
        }
        if partial == 0 {
            snap("partial")
        }
        let t = Instant::now();
        drop(b);
        if partial == 0 {
            println!("bind drop {:?}", t.elapsed());
            snap("dropped")
        }
        pause(5).await;
        partial += 1;
        if partial == 20 {
            break;
        }
    }
    snap(&format!("partial x{partial}"));
    pause(200).await;
    snap("quiet");
    for j in 1..=50 {
        let c = open().await;
        let t = Instant::now();
        c.shutdown().await;
        if j == 1 {
            println!("idle close {:?}", t.elapsed());
            snap("closed")
        }
        drop(c);
        if [1, 10, 50].contains(&j) {
            snap("cycle")
        }
    }
    pause(200).await;
    snap("rest");
    let seed = key();
    let c = Client::open(seed.clone(), true, None).await.unwrap();
    let s = local().await;
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    u.set_nonblocking(true).unwrap();
    let silent = address(key().public(), Some(u.local_addr().unwrap()));
    let mut times = vec![];
    for _ in 0..10 {
        let mut op = Box::pin(c.status(silent.clone()));
        tokio::select! {_=pause(25)=>{},_=&mut op=>panic!()}
        let mut buf = [0; 2048];
        assert!(u.recv(&mut buf).is_ok());
        let t = Instant::now();
        drop(op);
        times.push(t.elapsed().as_micros());
        success(&c, &s).await;
    }
    println!("drop us {times:?}");
    snap("replacements");
    let a = c.status(addr(&s));
    c.cancel_pending();
    let (r, ()) = tokio::join!(a, async {
        pause(300).await;
        reply(&s, 0).await
    });
    assert_eq!(r, Ok(Status::NotAwaiting));
    println!("prepoll missed; delayed accept passed");
    let (r, ()) = tokio::join!(c.status(addr(&s)), reply(&s, 1));
    println!("peer close {r:?}");
    {
        let mut one = Box::pin(c.status(addr(&s)));
        let serve = reply(&s, 2);
        tokio::pin!(serve);
        let mut two = Box::pin(c.status(silent.clone()));
        tokio::select! {_=&mut one=>panic!(),_=&mut two=>panic!(),_=&mut serve=>panic!(),_=pause(150)=>{}}
        let t = Instant::now();
        c.cancel_pending();
        let (a, b, ()) = tokio::join!(one, two, serve);
        assert_eq!((a, b), (Err(QueryError::Cancelled), Err(QueryError::Cancelled)));
        println!("broadcast + peer {:?}", t.elapsed());
    }
    let mut credit = Box::pin(c.status(addr(&s)));
    let waiting =
        tokio::select! {_=&mut credit=>panic!(),x=async{s.accept().await.unwrap().await.unwrap()}=>x};
    tokio::select! {_=&mut credit=>panic!(),_=pause(50)=>{}}
    let start = Instant::now();
    drop(credit);
    waiting.closed().await;
    drop(waiting);
    println!("credit drop and peer {:?}", start.elapsed());
    let mut op = Box::pin(c.status(addr(&s)));
    let mut sibling = Box::pin(c.status(silent.clone()));
    let conn = tokio::select! {_=&mut op=>panic!(),_=&mut sibling=>panic!(),x=async{
     let c=s.accept().await.unwrap().await.unwrap();c.set_max_concurrent_bi_streams(1u32.into());
     let (_tx,mut rx)=c.accept_bi().await.unwrap();assert_eq!(receive(&mut rx).await.unwrap(),Message::StatusRequest);
     (c,_tx,rx)
    }=>x};
    let mut live = Box::pin(c.status(addr(&s)));
    tokio::select! {_=&mut live=>panic!(),_=pause(30)=>{}}
    let t = Instant::now();
    drop(op);
    println!("read drop {:?}", t.elapsed());
    conn.0.closed().await;
    println!("peer saw {:?}", t.elapsed());
    drop(conn);
    tokio::select! {_=&mut sibling=>panic!(),(r,())=async{tokio::join!(live,reply(&s,0))}=>assert_eq!(r,Ok(Status::NotAwaiting))}
    let t = Instant::now();
    let mut first = Box::pin(c.shutdown());
    assert!(
        first
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    c.shutdown().await;
    println!("second {:?}", t.elapsed());
    println!("active {:?} {:?}", sibling.await, t.elapsed());
    println!("late {:?}", c.status(addr(&s)).await);
    first.await;
    println!("first {:?}", t.elapsed());
    snap("after shutdown");
    let before = Instant::now();
    let fresh = Client::open(seed, true, None).await.unwrap();
    success(&fresh, &s).await;
    println!("fresh {:?}", before.elapsed());
    drop(c);
    fresh.shutdown().await;
    drop(fresh);
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let relay = format!("https://{}", l.local_addr().unwrap())
        .parse::<iroh::RelayUrl>()
        .unwrap();
    let map = RelayMap::from_iter([std::sync::Arc::new(RelayConfig::new(relay.clone(), None))]);
    let ep = bind(
        Endpoint::builder(presets::N0)
            .clear_address_lookup()
            .relay_mode(RelayMode::Custom(map)),
        key(),
    )
    .await
    .unwrap();
    let mut q = Box::pin(query(
        &ep,
        EndpointAddr::new(key().public()).with_relay_url(relay),
    ));
    tokio::select! {_=pause(250)=>{},_=&mut q=>panic!()}
    l.set_nonblocking(true).unwrap();
    println!("relay TCP {}", l.accept().is_ok());
    drop(q);
    let (r, ()) = tokio::join!(query(&ep, addr(&s)), reply(&s, 0));
    assert_eq!(r.unwrap().path, Some("direct"));
    let t = Instant::now();
    ep.close().await;
    println!("relay close {:?}", t.elapsed());
    drop(ep);
    drop(l);
    s.close().await;
    drop(s);
    drop(u);
    pause(250).await;
    snap("end");
    extra().await;
    let ep = local().await;
    let mut x = Box::pin(ep.close());
    assert!(
        x.as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    drop(x);
    ep.close().await;
    ep.closed().await;
    pause(200).await;
    println!("abandoned is_closed {}", ep.is_closed());
    snap("abandoned");
    drop(ep);
    pause(250).await;
    snap("last drop");
}
async fn extra() {
    let c = open().await;
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    let ad = u.local_addr().unwrap();
    u.set_nonblocking(true).unwrap();
    let k = key();
    let t = Instant::now();
    let (r, ()) = tokio::join!(c.status(address(k.public(), Some(ad))), async {
        pause(120).await;
        assert!(u.recv(&mut [0; 2048]).is_ok());
        drop(u);
        let s = bind(
            Endpoint::builder(presets::Minimal)
                .clear_ip_transports()
                .bind_addr(ad)
                .unwrap()
                .alpns(vec![ALPN.to_vec()]),
            k,
        )
        .await
        .unwrap();
        reply(&s, 0).await;
        s.close().await;
    });
    println!("late bind {r:?} {:?}", t.elapsed());
    let s = local().await;
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    let t = Instant::now();
    tokio::join!(
        async {
            let r = c
                .status(address(key().public(), Some(u.local_addr().unwrap())))
                .await;
            println!("silent {r:?} {:?}", t.elapsed())
        },
        async {
            let (r, ()) = tokio::join!(c.status(addr(&s)), reply(&s, 2));
            println!("held {r:?} {:?}", t.elapsed())
        },
        async {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.set_nonblocking(true).unwrap();
            let pk = iroh::address_lookup::PkarrResolver::builder(
                format!("http://{}", l.local_addr().unwrap()).parse().unwrap(),
            );
            let ep = bind(Endpoint::builder(presets::Minimal).address_lookup(pk), key())
                .await
                .unwrap();
            let a = EndpointAddr::new(key().public());
            let r = query(&ep, a.clone()).await;
            println!("lookup {:?} {:?}", r.err(), t.elapsed());
            let mut stream = l.accept().unwrap().0;
            stream.set_nonblocking(true).unwrap();
            use std::io::Read;
            let mut discard = [0u8; 2048];
            assert!(stream.read(&mut discard).unwrap() > 0);
            for _ in 0..10 {
                let mut op = Box::pin(query(&ep, a.clone()));
                tokio::select! {_=pause(25)=>{},_=&mut op=>panic!()}
            }
            println!("another TCP {}", l.accept().is_ok());
            snap("lookup");
            pause(62000).await;
            println!("still registered {}", ep.remote_info(a.id).await.is_some());
            assert_eq!(
                stream.read(&mut discard).unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            snap("past idle");
            ep.close().await;
            drop(ep);
            pause(250).await;
            println!("lookup EOF {}", stream.read(&mut discard).unwrap() == 0);
        }
    );
    c.shutdown().await;
    s.close().await;
}
```

</details>

<details>
<summary>Python probe for the pinned host ABI only</summary>

```python
import ctypes as c, os, queue, time
L=c.CDLL("mobile/target/debug/libpeerunlock_mobile.so")
H,P,I=c.c_uint64,c.c_void_p,c.c_int8
class B(c.Structure): _fields_=[("cap",H),("len",H),("data",P)]
class S(c.Structure): _fields_=[("code",I),("buf",B)]
def fn(name,ret,*args):
    f=getattr(L,name.replace("f.","ffi_peerunlock_mobile_").replace("u.","uniffi_peerunlock_mobile_fn_"))
    f.restype,f.argtypes=ret,args
    return f
def buf(data):
    s=S()
    b=fn("f.rustbuffer_alloc",B,H,P)(len(data),c.byref(s))
    assert not s.code
    c.memmove(b.data,data,len(data))
    b.len=len(data)
    return b
q=queue.Queue()
@c.CFUNCTYPE(None,H,I)
def cb(_,code): q.put(code)
def poll(h,t):
    fn("f.rust_future_poll_"+t,None,H,type(cb),H)(h,cb,1)
    return q.get(timeout=3)
def free(h,t): fn("f.rust_future_free_"+t,None,H)(h)
def finish(h,t):
    s=S()
    x=fn("f.rust_future_complete_"+t,H if t=="u64" else None,H,P)(h,c.byref(s))
    free(h,t)
    assert not s.code
    return x
def counts():
    fds=os.listdir("/proc/self/fd")
    return (len(fds),sum(os.path.islink('/proc/self/fd/'+f) and os.readlink('/proc/self/fd/'+f).startswith('socket:') for f in fds))
def sample():
    time.sleep(.2)
    print(counts(),flush=True)
def run(mode):
    h=fn("u.func_open_session",H,B,I,B)(buf(b"\0\0\0 "+os.urandom(32)),1,buf(bytes(4)))
    r=poll(h,"u64")
    if mode=="pending" and r:
        fn("f.rust_future_cancel_u64",None,H)(h)
        sample()
        free(h,"u64")
        return True
    while r: r=poll(h,"u64")
    if mode=="discard":
        free(h,"u64")
        return
    x=finish(h,"u64")
    s=S()
    y=fn("u.clone_clientsession",H,H,P)(x,c.byref(s))
    assert not s.code
    h=fn("u.method_clientsession_shutdown",H,H)(y)
    while poll(h,"void"): pass
    finish(h,"void")
    if mode=="warm": sample()
    fn("u.free_clientsession",None,H,P)(x,c.byref(s))
    assert not s.code
for mode in ["warm","pending","normal","discard","discard"]:
    print(mode,flush=True)
    if mode=="pending":
        pending=0
        for _ in range(16):
            if run(mode): pending+=1
            if pending==4: break
        print("pending count",pending,flush=True)
    else:
        for _ in range(1 if mode=="warm" else 4): run(mode)
    sample()
time.sleep(3)
sample()
```

</details>
