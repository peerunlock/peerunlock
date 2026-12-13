# Review 51 — Native connection latency and execution

## Executive summary

**The costly part of a first direct check on this Linux host was inside
a synchronous poll.** In 20 fresh host binding processes the second Status
poll occupied the caller for a median 37.65 ms, including 37.35 ms of
calling-thread CPU. Opening's longest poll took 3.12 ms. In a separate
Rust control, starting the configured hybrid key exchange once before
dial moved about 34 ms of work out of connection setup. Checking the
negotiated group afterwards took microseconds. Keep both peers' checks.
Measure first Status as well as bind on the phone.

**A new dial buys another transmission opportunity. Fresh discovery
depends on the state of the previous lookup.** A known direct destination
that appeared at 15 s answered the original dial. One appearing at 15.5 s
missed the last observed burst and the dial timed out. A delayed local
signed record could satisfy the original lookup at every requested offset.
A stuck lookup survived three replacements on the same endpoint. A local
negative response ended the attempt immediately.

**Cancellation and retirement have very different costs.** Median local
Status destruction was 33 µs. Closing after a cancelled silent handshake
could take another 3 s. Recreating an endpoint forfeited relay readiness.
A 1/2/5 s sequence helped at some offsets and delayed success at others.
There is no basis here for a production retry schedule.

**Maintainer decision after this investigation.** Defer progressive retries,
adaptive polling, further discovery latency optimization and native phase
reporting indefinitely unless actual use demonstrates a need.
[Review 52](52-v0.1.3-release.md) prepares the native release.

This is host evidence for Status only. No application changes, device
operations, public discovery, public relay, cellular, boot or disk tests.
All durations below are observations unless identified as contracts,
source analysis or proposals.

## Baseline and scope

Investigated 2026-12-13. Clean main at
**`05a07b9a4ca877acb2f3071913ab600f010dca08`** (accepted
50C), PeerUnlock 0.1.2, `peerunlock/1`. The revision matters even where
version strings match. The [50C pin comparison](50C-transport-1.7-qualification.md)
and these SHA-256 digests identify the complete inputs.

| Input | SHA-256 |
|---|---|
| Cargo.lock | `39b64111435aa53d576c06181719771855a9addbb1277b8752c472c05573dd72` |
| mobile/Cargo.lock | `7349a71f6a6dcbbdbdb9c6df5935a2ffbae1fc95c9240062366634fd116cbc62` |
| flake.lock | `3bbd1b2985ccbd56d16f1ed8ef22a2c8950b569e56a869c8c41051b6a972658f` |
| mobile/flake.lock | `f800931b125a67c0aa1e50b1d45ed1a3ea3b228eb0737446d66cca2d1f28042a` |

Both locks resolve [Iroh, base, DNS and relay 1.7.0][iroh]
(`21eba9a79aacee3542db5ca2e820c8414e36f26f`), [Noq, proto and UDP
1.7.0][noq] (`192aa482b8f4cdbf39f97b757cebb6b4a787f023`), Tokio
1.54.1, tokio-util 0.7.20, netwatch 0.20.3, netdev 0.48.1,
n0-dns-resolver 0.1.1, n0-future 0.3.2, n0-watcher 1.0.1,
reqwest 0.13.5, rustls 0.23.46, aws-lc-rs 1.19.0, aws-lc-sys
0.47.0, ed25519-dalek 3.0.0 and zeroize 1.9.2. Mobile adds UniFFI
0.33.0 with Tokio and async-compat 0.2.7. No lock edits.

[Android source inspected][app] at HEAD
`45f92b72ff4033433fad594eba6f6c512117aaa5` (v0.2.1) consumes the
released 0.1.2 bundle described in [50A §1](50A-native-client-lifecycle.md#1-what-shipped).
That bundle predates 50B/C. I inspected its generated Kotlin (local
SHA-256 `a58536c99373b883e0195caea55fadf860a5119fc48ba4d563049c8223288da1`),
the locked templates and runtime, and used the 50B/50C binding comparison
for the candidate (`85cf515c8e818379857aa551b8a34da1e82725d6ff7eba9b9ea5a6940d5974bc`,
including ShutdownFailed). The ABI measurements use the **50C host build**.

## Method and clocks

Linux 6.18.66 x86_64, eight logical CPUs, rustc 1.99.1, Cargo 1.99.0.
Optimized client lib tests, current-thread Tokio, peers in one process
except where stated. Separate debug V3 relay. No simultaneous project
build during the main matrix. One-minute load average fell from 9.09 to
6.71 across the reachable batches after compilation and ranged 1.77–6.71
during delayed trials. Other host activity uncontrolled. The additional
runs started around 4.48. The earlier debug lifecycle replay overlapped
builds and is separate. Process start, dynamic loading, daemon launch
and test setup are outside the timed calls.

- 20 fresh processes per route, rotating route order across rounds.
  One first check then four consecutive warm checks per process against
  the same responder. Every check dials anew. Reuse includes any transport
  caches and ticket effects. Resumption was not classified.
- Separate repeated retirement runs per route keep the process and
  responder warm. After one initial success, 20 times retire, await
  acknowledgement, reopen with the same client identity, check twice.
  Use the runs without a client online observer for this comparison.
- One process per appearance cell, rotating strategy order, up to four
  independent processes at once. Real timers. Bound each run externally
  and preserve the normal nested native allowances. No sampling of
  production users. Min / median / p90 / p95 / max use the middle-pair
  median and nearest-rank tails. With 20 samples p95 is the second
  largest. Warm samples cluster by process. Individual examples and
  small cells cannot establish rates or reliable tails.
- Temporary copies only. Minimal plus a numeric loopback hint for
  direct. For lookup, Minimal plus the real PkarrResolver pointed at a
  loopback HTTP fixture returning signed packets with a direct candidate.
  For relay the record instead names the sole local HTTPS relay, with
  its disposable certificate as the sole custom root, V3 floor on both
  sides and zero peer IP sockets. Verified selected paths after replies.
  These isolate mechanisms. [N0][presets] also uses DNS TXT, HTTPS lookup,
  publication, multiple relays and IP transports. The fixture pre-signs
  the record and gates delivery. It measures neither propagation nor
  competition between public sources.
- Synthetic keys only. The responder verifies the client ID and hybrid
  group before granting one stream, requires a complete StatusRequest,
  replies NotAwaiting and waits for closure. Real daemon ABI control
  uses an allowlist and no disk backend, expecting Unavailable. No
  credentials submitted. No transport trace, addresses or IDs in the
  recorded samples.

The 128 main matrix processes (including the extra direct offsets)
accounted for 443 starts. There were 370 valid replies including recovery
checks (265 direct, 105 relay), 61 cancellations, six timeouts, five
Unreachable and one Interrupted. All 164 retirements acknowledged. The
longest successful individual call was 15.044 s with a deliberately
held record. The failures and recoveries below are separate observations.
Supplementary controls and ABI runs are outside these counts.

### What the markers mean

Time is monotonic within a process (`Instant`, or Python monotonic ns).
Durations include scheduling, clock and marker overhead. Adjacent µs
values are indicative. These are observation boundaries, not packet
timestamps. No subtraction across clocks or processes.

| Interval or event | What it covers |
|---|---|
| Resource acquisition | Kotlin predecessor, read permit, deferred endpoint, pool permit, IO and dispatcher waits have no host analogue here. Rust already owns the seed and passes one numeric DNS server. |
| open → identity → dns → bind → bound → local | Key reconstruction, explicit resolver construction, builder selection and fixture configuration, shared configuration plus timed bind, then Ready publication and return. Local means usable for dialing. Relay availability and publication are separate. |
| start → created → admit → dial | Construct Status future, first poll through the admission mutex, clone, subscription and cancellation selection, enter query. Admission marker is just inside the selected work. No independent lock-wait measurement. |
| dial → connecting | Same single timeout around the two awaits in [Endpoint::connect][connect]. Includes hooks, actor and address waits, client configuration and synchronous Noq startup. GET is when the fixture reads the headers. Offer is before writing the signed response. Neither identifies the precise resolver start or insertion time. Connecting establishes that a route was available to start Noq. |
| connecting → auth → group | Completed authenticated connection including registration, then [mandatory metadata check](../crates/core/src/network.rs). Handshake work can begin before Connecting. These times cannot isolate TLS flight time. |
| group → credit → fin → valid → ok | Wait for open_bi, frame/write and local FIN, then receive through FIN, decode and check response variant, sample path and unwind through connection close and operation drop. Local finish is no delivery receipt. No separate measurement of codec, server scheduling or individual packets. |
| cancel → settled | Destroy one pending boxed Rust Status and its admission guard synchronously. Excludes scheduling the cancel, ABI handoff, remote detection and transport drain. |
| retire → close → closed → ack | First shutdown poll, spawned owner enters and returns from endpoint close, checks closure, drops reference, joins admitted owners, publishes and waiter observes success. No separate timestamp for each drop. |
| ABI create → polls → Ready observed → complete/free | Foreign argument packing and future creation, each synchronous foreign poll, time between polls, collection and buffer/future disposal. Wrapper release follows shutdown separately. No Android dispatcher in this measurement. |

## Reachable Status

All **300/300** batch replies validated. Direct and signed-IP lookup each
sampled direct 100 times. Relay sampled relay 100 times. Unknown zero.
Only the path at successful observation is classified. Failures have no
such sample. Times in ms.

| Route and interval | n | Min | Median | p90 | p95 | Max |
|---|---:|---:|---:|---:|---:|---:|
| Direct open | 20 | 0.66 | 1.61 | 2.15 | 2.37 | 2.55 |
| Direct first Status | 20 | 31.41 | 35.05 | 39.48 | 40.49 | 54.80 |
| Direct open through first reply | 20 | 32.07 | 37.15 | 41.62 | 42.55 | 56.32 |
| Direct warm Status | 80 | 1.07 | 1.24 | 1.46 | 1.50 | 2.10 |
| Lookup open | 20 | 0.81 | 1.68 | 2.16 | 2.29 | 2.31 |
| Lookup first Status | 20 | 33.82 | 37.01 | 39.78 | 40.58 | 71.79 |
| Lookup open through first reply | 20 | 34.93 | 38.76 | 41.92 | 42.15 | 72.60 |
| Lookup warm Status | 80 | 1.36 | 1.79 | 2.71 | 3.08 | 3.67 |
| Relay open | 20 | 0.93 | 1.26 | 1.97 | 2.41 | 2.63 |
| Relay first Status | 20 | 16.86 | 19.29 | 21.07 | 24.10 | 30.23 |
| Relay open through first reply | 20 | 18.16 | 20.60 | 23.06 | 25.66 | 31.39 |
| Relay warm Status | 80 | 2.50 | 3.36 | 4.67 | 5.81 | 15.49 |

**Do not rank routes by the cold rows.** The relay responder completed
its own HTTPS setup in the same process before client open. Median test
start to server online was 315 ms, excluded from these rows. This can
pay first-use library costs. The direct server waited for its first
incoming handshake. A separate cold daemon process also had a cold
first exchange (see [host binding](#host-binding-and-android-execution)).

Median component times in ms, first / warm. Medians need not add up.

| Component | Direct | Lookup | Relay |
|---|---:|---:|---:|
| Dial to Connecting | 33.312 / 0.226 | 35.483 / 0.364 | 0.618 / 0.342 |
| Connecting to authenticated | 1.237 / 0.797 | 1.273 / 1.174 | 16.845 / 1.443 |
| Hybrid verification | 0.003 / 0.003 | 0.004 / 0.004 | 0.008 / 0.005 |
| Stream credit | 0.114 / 0.081 | 0.119 / 0.091 | 0.822 / 0.706 |
| Write and finish | 0.004 / 0.003 | 0.004 / 0.004 | 0.008 / 0.007 |
| Finish to valid response | 0.203 / 0.099 | 0.220 / 0.107 | 0.738 / 0.719 |
| Validation to native return | 0.008 / 0.005 | 0.008 / 0.005 | 0.011 / 0.010 |

Direct first medians for identity, DNS construction and configured bind
were 47 µs, 20 µs and 1.531 ms. Future construction and first poll through
admission were about 1 and 2 µs. Cold lookup GETs arrived a median
0.381 ms after dial (relay 0.266). The longest first lookup spent
70.265 ms getting to Connecting. A slow local GET was not observed.

**First-use control.** Alternated ten fresh direct controls with ten
fresh processes calling the locked Rustls provider's
`X25519MLKEM768.start()` twice and dropping both disposable exchanges
before Status. No change to negotiated groups or actual handshakes.
The first start cost 29.58–37.82 ms (median 34.54), the second
46–65 µs (median 50). Dial to Connecting moved from 34.26 to 0.30 ms
median. Local readiness through Status, including the extra work, moved
from 35.88 to 36.53 ms. This localizes most of the process-cold penalty
to work triggered by first use of that provider path. It does not identify
the internal primitive, initialization or self-test responsible, or
justify adding a warm-up step.

### New endpoint in a warm process

Each row has 20 samples, ms. The first Status on each new client is
paired with its next Status. The initial checks before cycling were
32.69 / 35.19 / 20.79 ms respectively. The responder stays live.

| Route and interval | Min | Median | p90 | p95 | Max |
|---|---:|---:|---:|---:|---:|
| Direct reopen | 0.77 | 1.01 | 2.07 | 2.64 | 2.76 |
| First | 1.35 | 1.63 | 3.30 | 3.86 | 4.09 |
| Reused | 1.22 | 1.36 | 3.58 | 10.94 | 12.67 |
| Retire through next first success | 2.30 | 2.88 | 6.03 | 6.85 | 7.32 |
| Lookup reopen | 0.74 | 0.95 | 1.47 | 1.63 | 1.79 |
| First | 1.55 | 1.84 | 2.48 | 2.86 | 2.89 |
| Reused | 1.45 | 1.74 | 2.26 | 2.38 | 2.67 |
| Retire through next first success | 2.59 | 3.06 | 3.82 | 4.29 | 5.26 |
| Relay reopen | 0.75 | 0.86 | 1.36 | 1.40 | 2.41 |
| First | 15.74 | 17.27 | 19.54 | 21.60 | 22.27 |
| Reused | 2.63 | 2.99 | 3.86 | 3.88 | 4.08 |
| Retire through next first success | 17.28 | 18.89 | 22.29 | 23.82 | 23.83 |

Median retirement through next local readiness was 1.26 / 1.20 /
1.63 ms. The 12.67 ms direct outlier is included. The first process
cost did not recur with every endpoint. The extra cost of the first
relayed check did recur.

## Server appearance and replacement

For a known address, a silent UDP sink counted arrivals until the
specified offset. Drop it, bind the actual responder at the same port,
then mark available. The offset timer starts in the same join just
before the first dial. Direct readiness ran about 2–5 ms past nominal.
This allows an arrival during bind to queue. For signed discovery the
responder also releases the record at that mark. Time to success ends at
native return after authentication, hybrid check and complete Status.

- **Keep** runs one ordinary call to completion.
- **Same** drops a still-pending Status after 1, then 2, then 5 seconds
  on successive calls, and gives a last diagnostic call its normal
  allowance. **New** does this with full successful retirement and
  reopening between calls. Stop the sequence at any return, including
  early failure. These are independent per-call budgets, not equal total
  budgets. Fixture snapshots add a little delay after cancellation.
- **Manual** gives a pending call one same-client replacement at nominal
  offset + 50 ms. This deliberately uses information the app lacks.
  **Replace** uses the same signal and a fresh client. No overlap of live
  PeerUnlock calls for that target. On terminal failure the harness
  separately checks recovery after availability and settlement. Recovery
  is excluded from the failed strategy's result.

### Known direct route

Each cell is **ms from actual availability to success**, one observation.
Parentheses count cancelled calls. A zero means the original answered.
The middle-of-gap offsets supplement the requested ones.

| Nominal ms | Keep | Same | New | Manual |
|---:|---:|---:|---:|---:|
| 250 | 820.6 | 750.7 (1) | 3751.8 (1) | 51.3 (1) |
| 1000 | 40.8 | 3.5 (1) | 3006.0 (1) | 33.4 (0) |
| 1300 | 1738.5 | 701.9 (1) | 2702.9 (1) | 52.0 (1) |
| 2000 | 1029.6 | 2.4 (1) | 2002.5 (1) | 51.0 (1) |
| 3500 | 2527.0 | 504.6 (2) | 504.0 (1) | 51.7 (1) |
| 5000 | 1037.8 | 1000.3 (2) | 1.5 (1) | 50.5 (1) |
| 7500 | 2533.5 | 504.8 (3) | 1504.6 (2) | 50.7 (1) |
| 10000 | 28.1 | 1002.4 (3) | 4.5 (2) | 29.9 (0) |
| 15000 | 30.8 | 3000.9 (3) | 2007.8 (3) | 30.4 (0) |
| 15500 | Timed out | 2504.6 (3) | 1510.8 (3) | 50.8 (1) |

All six requested offsets succeeded uninterrupted. **The 15.5 s case
changes the interpretation.** Keep timed out at 20.001 s despite a
listener being ready for about 4.5 s. A separate post-retirement check
succeeded at 23.009 s. With the sink present until 21 s the original
also timed out at 20.002 s. The following fresh Status took 4.88 ms.
A comment in Iroh about a ten-second timeout is not the observed limit.

On that silent run, pairs of datagrams arrived at 0.041, 1.042, 3.041,
6.040, 10.039 and 15.038 s relative to dial, then one near timeout.
The [Noq loss timer][pto] uses an RTT-based probe timeout with capped
increments. The spacing fits that implementation. Arrival counts
include any control packets. No packet contents, purpose of the last
datagram or exact loss timer were inferred. At 15.5 s the sink counted
12 datagrams for Keep, 23 for Same and 15 for New. Same restarted at
1.001, 3.003 and 8.004 s. New restarted at 4.004, 9.009 and 17.011 s.
The latter spent almost nine seconds closing. The longest individual
successful call and the longest multi-attempt sequence are different
quantities. The 15 s uninterrupted direct check took 15.035 s from dial.
Same took 18.004 s overall there.

A replacement starts a new handshake and loss timer. It can hit a gap
or throw away imminent progress. There was no discovery service in this
case. The sink prevents any successful handshake before appearance,
so these runs cannot price losing a half-completed handshake on a slow
network.

### Discovery and relay

For signed direct records, all originals were still waiting for their
first candidate. Each saw one GET and succeeded. Values below are ms
after release. Dashes are unrun cells.

| Offset ms | Keep | Same | New |
|---:|---:|---:|---:|
| 250 | 34.1 | — | — |
| 1000 | 41.1 | — | — |
| 2000 | 41.3 | 38.2 | 41.7 |
| 5000 | 35.7 | — | — |
| 10000 | 38.6 | 36.0 | 40.3 |
| 15000 | 40.0 | — | — |

The last original returned at 15.044 s from dial. The cold provider
cost is included. At 2 and 10 s Same had one GET despite one and three
cancellations. New had two and four GETs. Old server-side handlers could
still wake on release. An offer marker alone cannot establish receipt.

Three other states explain why the simple question “does restart
refresh discovery?” has no single answer.

1. **Completed lookup with usable state.** Every lookup and relay batch
   dial caused a GET (100 each). For all 80 warm calls in each set,
   Connecting preceded the new GET. An existing route allowed immediate
   progress while a new lookup ran. This is evidence of route reuse
   without waiting for the new answer. It gives no cache TTL guarantee.
2. **Completed negative.** Five initial local 404s produced Unreachable
   in 0.29–0.61 ms, before any planned cancellation. All five fresh-client
   recovery checks succeeded after publication. In a separate same-client
   test, a 0.53 ms negative was followed by publication after a 250 ms
   pause and bind. A second GET and successful Status took 37.21 ms.
   A finished negative cannot notice a future publication on its own.
3. **Unfinished, stale request.** Hold only the first GET unanswered.
   Later GETs could receive the new record once the server bound around
   2 s. Keep, Same and Manual each made only one GET through failure.
   They timed out at 20.001, 28.004 and 22.053 s from first dial.
   Same's last call spent another full connect allowance waiting. Only
   the separate recovery client made GET number two and succeeded.
   New at 1 s and Replace at 2.05 s both got a second GET and succeeded
   54.3 and 88.8 ms after publication. This deliberately models a bad
   individual request with a responsive replacement service. A common
   outage could stall both.

[RemoteState][remote] inserts hints, resolves immediately if paths exist,
and skips a new stream when there is a selected path or a lookup stream
already exists. [PathState][paths] queues oneshot senders on a miss.
Dropping the caller loses its receiver. The actor keeps the stream
and queued senders until results, termination or destruction. Pending
requests inhibit idle expiry. No public operation can promise to force
an uncached answer. A new endpoint also cannot purge upstream caches.

**Relay readiness.** With the relay address held until server online,
a 2 s start produced server readiness 2.267–2.283 s after dial. Keep,
Same, New, Manual and Replace returned 4.7, 5.1, 4.0, 3.2 and 18.6 ms
later. Same and Manual shared the GET. New and Replace made two. The
late fresh client still had to establish relay connectivity. In a
separate watch run Status succeeded on relay at +17.38 ms from local
open, and the client's [online observer][online] first returned at
+255.33 ms. Home-relay status is a separate observation. Waiting for
it would have delayed this check.

With a **known relay record from the start** and server registration
delayed, Keep, Same and New succeeded 764, 733 and 1741 ms after the
server's online marker (one each). Same made three GETs and twice
reached Connecting before the replacement GET. New waited about
3 s for the first shutdown. The server may be routable before its
online marker. Neither this clock nor the GET-release test measures
actual public publication, relay registration time on the wire, DNS
negative caching or cellular reachability.

## Failure, cancellation and resources

| Fixture | Observation |
|---|---|
| Explicit close after reading Status | Interrupted 0.106 ms after the responder's request marker. Next same-client success in 1.15 ms. |
| Withheld reply on a live connection | TimedOut 5000.65 ms after request receipt. Next same-client success in 3.40 ms. |
| Responder process exits after validating request, without graceful close | Child exit observed 2.42 ms after local FIN. TimedOut 4998.83 ms after observed exit. Rebound same identity and address, then same-client success in 4.14 ms. One run. |
| Four independent calls on one client | Three distinct silent destinations driven to first UDP arrival and left suspended. Ten healthy checks with three pending took 1.00–1.77 ms, median 1.15. Drop one silent future. Ten more with two pending took 1.11–1.79 ms, median 1.14. No read failed. This does not exercise Android permit queues. |

Across 61 explicit cancellations in the main and off-grid matrix,
cancel to Rust drop completion was **16.6 / 32.5 / 47.7 / 55.3 /
102.4 µs**. The seven direct Manual calls that actually replaced a dial
took 4.04–4.65 ms from cancellation to success including a resource
snapshot. Their later shutdown still took about 2.99 s. A completed
lookup-free handshake, a queued lookup and a draining connection leave
different work behind. In the 20 successful batches per route,
median close / overall retirement in ms was 0.186 / 0.335 direct,
0.217 / 0.396 lookup and 0.677 / 0.711 relay. Maximum acknowledgement
times were 1.07, 0.96 and 9.41 ms. These exclude cancellation-heavy
cases. The host did not measure Android cancellation-to-finally latency.

**Resource samples.** Linux /proc/self/fd including the enumeration FD,
socket symlinks, current runtime live tasks and VmRSS in KiB. Counts
include both peers and local fixtures. They exclude the relay process.
No conclusion about exact queue length, battery or reclamation from RSS.

- Initial 7/0/0 descriptors/sockets/tasks. In the stalled Same run
  14/7/9 after the first cancellation and 15/8/15 after the third,
  by which point the server had bound. RSS 14384 → 14900 KiB. The
  debug [50A probe via 50B](50B-native-client-retirement.md#reproduction)
  independently reproduced one stalled HTTP connection through a 20 s
  timeout, ten more abandoned calls and 62 s more waiting. Still registered,
  19/12/17 across the fixtures, EOF after close/drop. The extra calls
  produced no second TCP connection.
- The sibling run went from 15/8/21 to 15/8/61 across 20 quick successes
  and pending-call drops. After shutdown and 150 ms it was 7/0/0.
  More live tasks during a burst need not imply a permanent leak.
- An initial repeated relay run left 8/1/**22** after 21 clients. The
  probe itself held an endpoint clone in each outstanding online observer.
  [online()][online] can remain pending on watcher disconnect. Repeating
  without that observer left 8/1/**1**, including the fixture HTTP listener,
  RSS 19012 KiB versus 25544 in the observed run. Direct and lookup
  controls ended at 7/0/0 and 8/1/1. The initial observer run is unsuitable
  for attributing retained tasks to production. Short relay batches also
  include that observer. All client shutdown results were awaited.
- Debug lifecycle replay reached 20 pending partial opens, 50 idle cycles,
  and a 3.000 s join with a previously suspended owner. Final 7/0/0.
  The isolated debug ABI leak control still counted 0 sockets after
  normal and four pending cancellations, then 12 and 24 after deliberate
  Ready discards. The processes were bounded and disposable. The
  [optional Rust and Python probes](50A-native-client-lifecycle.md#appendix--optional-probe-sources)
  now collect unexpected Ready successes and retire them. They count
  actual Pending/Wake cases with caps of 80/16 trials for goals of 20/4.
  A short count is inconclusive. I also forced the immediate-success
  branches in temporary copies. For Rust, wrap the awaited open result in
  `std::future::ready` for the partial-open loop only. For Python, drive
  the real poll to Ready inside a wrapper before returning to the pending
  trial. With 80/16 such trials the pending counts were zero and both
  ended with zero sampled sockets. These are control-flow tests, not
  evidence about how frequently a real opening completes inline.
  The deliberate discard control stays isolated. No new opening
  cancellation surface.

**Contract.** [50B](50B-native-client-retirement.md) closes admission
permanently on first shutdown poll. The retained runtime's single owner
closes, checks, drops and joins admitted operations. Waiters can rejoin.
ShutdownFailed is explicit. Lost scheduling progress can leave a wait
pending. Success covers PeerUnlock's ownership contract only. It cannot
attest to every task, socket, foreign result, remote observation or
secret copy. Independent cancellation destroys one read. Broadcasting
cancel_pending would also affect other current operations.

## Host binding and Android execution

### A caller can be busy even with a live Tokio driver

I drove the unmodified release cdylib from Python ctypes against a
separate unprivileged release daemon over numeric loopback. Successful
Unavailable replies only. The ABI does not export a path, so these are
direct-only by configuration with no selected-path observation. Twenty
fresh process pairs, one open, two Status calls and shutdown each.
Wall ms include ctypes and callbacks. Thread CPU brackets the same poll
with an additional clock read. Each open took three polls and each
Status six in this sample. No correctness assumption depends on that.

| Fresh pair, n = 20 each | Min | Median | p90 | p95 | Max |
|---|---:|---:|---:|---:|---:|
| Open through collection | 3.66 | 4.00 | 4.71 | 5.10 | 5.34 |
| Open longest poll (first) | 2.89 | 3.12 | 3.68 | 3.96 | 4.22 |
| First Status through collection | 65.69 | 71.58 | 80.10 | 83.32 | 84.63 |
| First Status longest poll (second) | 32.52 | 37.65 | 40.32 | 40.36 | 40.43 |
| Calling-thread CPU of that poll | 32.36 | 37.35 | 39.95 | 40.07 | 40.17 |
| Second Status through collection | 1.45 | 1.77 | 2.53 | 2.64 | 3.87 |
| Second Status longest poll | 0.18 | 0.20 | 0.28 | 0.44 | 0.47 |
| Shutdown through collection | 0.24 | 0.28 | 0.46 | 0.52 | 0.60 |

Median create / collect-and-free µs were 224 / 22 open, 55 / 33
first Status, 18 / 23 second Status, 21 / 12 shutdown. Median elapsed
inside the first Status polling loop **outside** synchronous polls was
33.06 ms. It includes remote work, asynchronous waiting, wake delivery,
queue and interpreter scheduling. The daemon doing its own first hybrid
work is plausible, unmeasured separately here. No one of those delays
can be read off the residual. A long synchronous poll, in contrast,
occupies the invoking thread until it returns.

In one longer-lived process pair the first Status took 68.63 ms. The
next 20 reopen cycles gave median / max ms of 0.94 / 2.32 open,
1.98 / 3.92 first Status, 1.60 / 2.39 repeat, 0.18 / 0.40 shutdown.
The final additional cycle deliberately delayed Ready collection for
50.11 ms. Open took 51.03 ms including that delay. It still collected,
used and retired the handle. This models a late consumer, without
simulating a Kotlin dispatcher or discarding results.

### Source analysis

- [NetworkSessions][sessions] owns one deferred per preset per pool on
  Main.immediate. Four ordinary and two transaction permits are process
  wide through disposal. The seed read switches to IO. Execution returns
  to the owner for the lifetime check, protected open and seed wipe.
  NonCancellable changes cancellation context and leaves the dispatcher
  in place. Reader cancellation can drop its await without interrupting
  that open. Late results still enter protected cleanup.
- [PeerModel][model] uses viewModelScope for [StatusChecks][checks].
  Per-enrollment predecessor settlement precedes a read permit (four
  per collection). The read awaits its endpoint before starting the ring
  and calling Status. Cancelling one row revokes publication rights.
  Slot availability, read settlement and endpoint settlement are distinct.
- Generated Kotlin lines 970–1001, 1498–1535 and 2008–2020 and the
  [template][async] show argument lowering and the call creating the
  Rust future before suspension. [Scaffolding][scaffold] lifts inputs
  synchronously, including buffers and object references. The generated
  loop polls inside suspendCancellableCoroutine. A Wake resumes a
  continuation, possibly after a dispatcher wait. A synchronous callback
  may need no dispatch. Ready leads to synchronous complete, error check,
  lift and finally free. [RustFuture][future] polls under its future mutex
  and lowers ready results before notifying. Free can wait on the mutex
  and drops outstanding state. Keep protected collection for opening,
  late cleanup and sensitive results. Do not use the Ready/free gap as
  cancellation. Keep ordinary Status independently cancellable.
- [Compat][compat] enters a Tokio context and calls the inner poll on
  the invoking thread. The shared lazy current-thread fallback has a
  driver thread for spawned work. It does not move the outer poll there.
  [Mobile open](../mobile/src/lib.rs) reconstructs the signing key, drops
  the lifted zeroizing seed and builds an explicit [resolver][dns] from
  LinkProperties IP literals even in direct mode. Configuration and
  allocations can be synchronous. This path avoids system DNS discovery
  via JVM context. Actual DNS is demand driven and the default deferred
  fallback tier may still apply. Target parsing, admission, parts of TLS
  startup, metadata checks and frame processing can run in later polls.
- [Bind][bind] sets up transport resources and the Noq driver before
  awaiting the network monitor. Netwatch 0.20.3
  `src/interfaces/netdev_impl.rs:75–98` calls get_interfaces inline
  before awaiting default-route information. Both Android feature trees
  enable netdev gateway and android-extra. In netdev 0.48.1
  `src/os/android/{interface,netlink,api}.rs`, synchronous link and
  address dumps, gateway/neighbor work, enumeration fallbacks and an
  optional Android context probe can occur independently of DNS.
  A missing context is cached after a caught unwind.
  `src/os/linux/netlink_io.rs` checks a two-second receive deadline
  **per dump** and sleeps the thread for 5 ms on WouldBlock. Permission
  denial may instead fail immediately. Netwatch's route file read and
  Android fallback to an ip route subprocess include asynchronous work.
  Its Android route monitor is a stub. None predicts actual phone timings.

**Assessment.** The current ownership and generated loop can occupy
Main.immediate for a meaningful interval. A poll lasting the host's
37.65 ms would span more than two 60 Hz frame intervals. Neither that
duration nor an Android frame miss was measured on a phone. A queued
continuation can also make the ring look stalled while Main is doing
other work. A cooperative timeout cannot preempt a synchronous poll.
Moving only seed IO leaves this exposure. Changing dispatchers would
require a separate review of ownership across cancellation and dispatch
back, including ShutdownFailed handling and retention of failed owners.

## Proposed progress model

The [ring][checks] clamps elapsed time since beginStatus divided by
25 s. It excludes acquisition and opening. A withheld reply can exhaust
the exchange near 5 s while the ring is near one fifth. A silent dial
can end near four fifths. A slow poll or delayed publication may outlast
the indicated allowance.

Consider a small pull snapshot per operation, scoped by its generation.
Use a phase (Waiting, Opening, Connecting, Exchanging, Settling,
Finished), monotonic phase elapsed time at sampling, optional phase
allowance and remaining time, optional overall allowance and remaining
time, and terminal outcome if known. Internally capture phase entry and
actual deadline using the same monotonic clock. Return relative times
so Android need not compare Rust Instant to elapsedRealtime epochs.
A sampled start or deadline projected to UI time inherits dispatch,
sampling and suspend uncertainty. Keep ownership of queue/permit,
late-handle and publication states in Android. A shared opening should
retain its own start time when a second reader joins.

The [native limits](../crates/core/src/network.rs) are separate 20 s
bind, 20 s connect and 5 s exchange waits. Exchange starts after the
group check and includes credit. Report a deadline only once armed.
There is currently no single wall deadline covering those stages, foreign
collection and cleanup. Show time spent, budget consumed, overdue or
indeterminate as appropriate. Do not promise percent complete, an ETA,
a live peer, a specific discovery step or release of all resources.
A ready result may still await collection. A stalled main thread cannot
render even a correct snapshot. No polling changes or API proposed for
implementation in this review.

## Maintainer phone measurement

1. On a disposable test installation record exact app, generated binding
   and library revisions, ABI, Android version, refresh rate and power
   state. Keep the shipped combination separate from a matching candidate.
   Use one synthetic enrollment and an authorized Status-only responder
   without a disk backend. No saved credentials or submissions.
2. In a temporary instrumented build use monotonic timestamps, a local
   sequence and fixed trace names. Pair existing PeerUnlockPoll stages
   with permit, seed IO start/end, owner resume, open and Status create,
   **every** JNA poll enter/exit, Wake/Ready callback on its actual thread,
   continuation resume, complete/free, publication, cancel, read-finally,
   shutdown and wrapper disposal. Record thread role and calling-thread
   CPU. For long polls add nested native markers around interface
   enumeration, resolver construction and connect_with_opts. Keep all
   dispatch and protection unchanged. No payloads, pins, network details
   or exception text.
3. Capture a short system trace with Main scheduling and frame deadlines
   during a scrolling or animation control. Compare callback-to-resume
   delay against poll wall time, thread CPU, sleeping and runnable gaps,
   and missed frames. Handle inline callbacks as overlapping intervals.
   Compare one uninstrumented trace for observer effects.
4. Start with five process-cold opens, first and repeat checks, then five
   same-process retire/reopen cycles on direct Wi-Fi. Alternate with
   discovery, confirm relay-only separately, then repeat on cellular if
   available. Include one silent target, manual replacement with a healthy
   sibling, a network change during opening and one foreground return.
   Check late collection, no stale publication, slot recovery or explicit
   failure. Stop on an unsettled owner and record it. Report individual
   traces and failure counts privately, then publish only sanitized
   durations and route classes. Do not infer tails from five runs.

## Deferred candidates and open questions

| Candidate | Expected benefit and cost to test |
|---|---|
| Keep one uninterrupted attempt | Baseline for in-flight discovery and slow handshakes, lowest duplicate setup. Can miss late direct availability between probes. |
| Retry only after an explicit transient failure | A completed miss can get another lookup without resetting live work. Rate-limit under a shared budget. Changing a failure classification or retrying pin, authorization, hybrid or protocol failures is unjustified. |
| Replace Status on the same endpoint | Preserves warm routes and relay state, cheap local disposal. Compare a single replacement and short-to-long attempts. More packets, CPU, potential queued senders and overlapping drains. Can discard useful progress. |
| Recreate only with evidence of unusable state | Escaped a deliberately stuck request. Can add seconds, consume bounded slots and repeat DNS, relay and publication traffic. Establish a reliable trigger before considering it. |
| Overall Status budget and phase allowances | Compare under the same start and wall budget including any retries. Distinguish user-visible acquisition from transport waits. Exhaustion must leave cleanup owned and joinable. |
| Different cold and warm treatment | Separate process initialization from endpoint and relay readiness. Test whether cold setup needs more time or a different UI indication. Loopback alone cannot justify different limits. |

Prioritize phone poll attribution and scheduling, then randomized appearance
offsets under matched overall budgets, delayed or changed signed records,
stale routes, DNS and Pkarr disagreement, relay loss, partially completed
handshakes, constrained links and a healthy sibling. Measure success by
budget, availability-to-reply, time to first publication, lookups, bytes,
handshake count, frame delay, task/socket recovery and phone energy.
More attempts may keep radios active and increase battery use. This
review did not measure energy. PeerUnlock can govern admission, when to
start and stop waiting, reuse, presentation and eventual dispatch. It
cannot schedule upstream retransmissions through this API, guarantee
fresh public data or compel external cleanup.

Preserve [50B](50B-native-client-retirement.md), [50C](50C-transport-1.7-qualification.md)
and the [protocol](../docs/PROTOCOL.md). Require fresh authenticated
Status before credential authorization, a separately pinned and hybrid-
verified submission connection and at most one authorized submission.
Preserve protected secret ownership and conservative unknown delivery.
**Never apply these Status experiments to automatic unlock retries.**
These experiments left production networking policy unchanged.

## Reproduction and checks

Run from this repository with Bash, jq, Python 3, GNU timeout and
populated Cargo caches on Linux. Use a private temporary directory.
The client and relay fixtures below combine the disposable variants
using flags. Only build the client **lib test** in the instrumented
copy. All real packages and ABI runs use the untouched sources.
Times are sensitive to host activity. Finish compilation first.

```bash
set -euo pipefail
ulimit -c 0
umask 077
root=$PWD
doc=review/51-connection-latency.md
base=05a07b9a4ca877acb2f3071913ab600f010dca08
d=$(mktemp -d)
mkdir "$d/work"
git archive "$base" Cargo.toml Cargo.lock crates | tar -C "$d/work" -xf -
python3 - "$doc" "$d" <<'PY'
from pathlib import Path
import sys
src=Path(sys.argv[1]).read_text()
for name in ['inject.py','bench.rs','relay.rs','matrix.py','binding.py']:
    marker='<!-- file '+name+' -->\n'
    body=src.split(marker)[1].split('\n',1)[1].split('\n```')[0]
    Path(sys.argv[2],name).write_text(body+'\n')
PY
cp "$d/bench.rs" "$d/work/crates/client/src/"
(
  cd "$d/work"
  python3 ../inject.py
  cargo test --locked --offline --release -p peerunlock-client --lib \
    --no-run --message-format=json > bins
  cp "$(jq -r 'select(.executable!=null)|.executable' bins | tail -1)" probe
)
cp -R "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/iroh-relay-1.7.0 "$d/relay51"
(
  cd "$d/relay51"
  cat ../relay.rs >> src/server.rs
  cargo test --offline --locked --features server --lib --no-run
)
```

In the same shell, start the isolated relay. The harness's 360 s
external relay cap expired after the client trials (exit 124, intentional
service stop). No client matrix process hit its 55 s cap. The three
initial smoke checks, one per route, passed separately. The relay uses
its own published lock and test features. No custom trust roots in the
product. As with all the fixtures, inspect results before drawing any
conclusions from a replay.

```bash
(
  cd "$d/relay51"
  exec timeout 360 cargo test --offline --locked --features server --lib local51 -- --nocapture
) >"$d/relay.log" 2>&1 &
relay_pid=$!
for i in {1..100}; do
  if test -s "$d/relay51/url"; then break; fi
  sleep 0.1
done
test -s "$d/relay51/url"
(
  cd "$d/work"
  unset EARLY
  export WATCH=1
  python3 ../matrix.py > timings
  for plan in keep same new; do
    EARLY=1 MODE=relay MS=2000 PLAN=$plan timeout 35 ./probe bench::latency51 --nocapture > "hint-$plan"
  done
  for m in direct lookup relay; do
    MODE=$m MS=0 PLAN=repeat timeout 35 ./probe bench::latency51 --nocapture > "repeat-$m"
  done
  MODE=relay MS=0 PLAN=watch timeout 10 ./probe bench::latency51 --nocapture > watch
  for m in siblings negative vanish; do
    MODE=$m timeout 35 ./probe bench::additional51 --nocapture > "$m"
  done
  unset WATCH
  for n in {1..10}; do
    for p in keep kx; do
      MODE=direct MS=0 PLAN=$p timeout 10 ./probe bench::latency51 --nocapture > "$p-$n"
    done
  done
  for m in relay direct lookup; do
    MODE=$m MS=0 PLAN=repeat timeout 35 ./probe bench::latency51 --nocapture > "control-$m"
  done
)
wait "$relay_pid" || test "$?" = 124
```

Each `M` line contains process-relative ns then event name. Subtract
paired events in order, for example ok minus start for a success.
Associate cancelled and failed starts with their own terminal marker
first. Pair the first available with the first successful return only
when it belongs to the strategy. `reopen` introduces the separate
recovery check. `R` gives FDs, sockets, live tasks and RSS. `K` gives
provider start/drop ns. Use initial and remaining batch calls separately.
Example for the nearest-rank warm p95 from successful direct batches.

```bash
python3 - "$d/work/runs" <<'PY'
import math, sys
from pathlib import Path
values=[]
for f in Path(sys.argv[1]).glob("direct-batch-*"):
    events=[line.split() for line in f.read_text().splitlines() if line.startswith("M ")]
    def times(key): return [int(x[1]) for x in events if x[2]==key]
    assert len(times("ok"))==len(times("start"))==len(times("direct"))==5
    values.extend((b-a)/1e6 for a,b in zip(times("start")[1:],times("ok")[1:]))
assert len(values)==80
print(sorted(values)[math.ceil(.95*len(values))-1])
PY
```

For the host ABI run on the baseline with the corrected 50A document
available locally. The binding script reuses only its ctypes declarations
through the callback definition. It prints operation, creation, poll
loop, collection delay, completion/free, total, then each poll in ns
(wall/CPU pairs with CPU51). The original working directory must contain
the two default Cargo target directories. Do not use a mismatched ABI.

```bash
cd "$root"
cargo build --release --locked --offline --manifest-path mobile/Cargo.toml
cargo build --release --locked --offline -p peerunlockd
unset CPU51
timeout 40 python3 "$d/binding.py" > "$d/abi"
for i in {1..20}; do
  CPU51=1 timeout 35 python3 "$d/binding.py"
done > "$d/cpu"
```

The [50B optional lifecycle replay](50B-native-client-retirement.md#reproduction)
uses the 50A sources and the 50B shutdown adaptation. Run its last Bash
block in a separate shell after building the debug mobile library.
Keep intentional ABI discards inside that bounded disposable process.

The first relay build setup nested its crate in the disposable workspace.
Cargo rejected that layout. The sibling directories above resolved it.
The host builds above, the debug build and replay, these tests and
the diff check passed. The Android checks were feature-tree inspections
only. No Kotlin rebuild, physical device, Nix or privileged qualification
in this investigation. Reuse the accepted baseline for unchanged
production behavior. These optional probes add no root gate.

```bash
cargo build --locked --offline --manifest-path mobile/Cargo.toml
cargo test --locked --offline -p peerunlock-client
cargo test --locked --offline --manifest-path mobile/Cargo.toml
for arch in aarch64 x86_64; do
  cargo tree --locked --offline --manifest-path mobile/Cargo.toml \
    --target "$arch-linux-android" -e features -i netdev
done
git diff --check
```

[iroh]: https://github.com/n0-computer/iroh/tree/21eba9a79aacee3542db5ca2e820c8414e36f26f
[noq]: https://github.com/n0-computer/noq/tree/192aa482b8f4cdbf39f97b757cebb6b4a787f023
[pto]: https://github.com/n0-computer/noq/blob/192aa482b8f4cdbf39f97b757cebb6b4a787f023/noq-proto/src/connection/mod.rs#L3650-L3701
[presets]: https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/endpoint/presets.rs#L103-L123
[connect]: https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/endpoint.rs#L1127-L1228
[online]: https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/endpoint.rs#L1410-L1458
[bind]: https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/socket.rs#L875-L1055
[dns]: https://github.com/n0-computer/iroh/blob/v1.7.0/iroh-dns/src/dns.rs#L513-L554
[remote]: https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/socket/remote_map/remote_state.rs#L870-L925
[paths]: https://github.com/n0-computer/iroh/blob/v1.7.0/iroh/src/socket/remote_map/remote_state/path_state.rs#L158-L205
[app]: https://github.com/peerunlock/peerunlock-android/tree/45f92b72ff4033433fad594eba6f6c512117aaa5
[sessions]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/NetworkSessions.kt#L20-L94
[model]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/PeerModel.kt#L312-L327
[checks]: https://github.com/peerunlock/peerunlock-android/blob/45f92b72ff4033433fad594eba6f6c512117aaa5/src/main/java/org/peerunlock/android/StatusChecks.kt
[async]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_bindgen/src/bindings/kotlin/templates/Async.kt
[scaffold]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_macros/src/export/scaffolding.rs#L290-L317
[future]: https://github.com/mozilla/uniffi-rs/blob/98a29231317036ab3c228a8e4c05b88e40d6e439/uniffi_core/src/ffi/rustfuture/future.rs#L109-L240
[compat]: https://github.com/smol-rs/async-compat/blob/6aa16ae23d55235191081e517230be9e501049c8/src/lib.rs#L351-L358

## Appendix

<details>
<summary>Individual samples in ms, rounded to 0.001</summary>

<!-- file samples.txt -->
```text
route round | open | first | warm 1–4 | retire
direct 0 0.821 31.649 1.323 1.366 1.359 1.271 0.409
direct 1 0.662 31.405 1.235 1.117 1.201 1.353 0.352
direct 2 1.470 34.934 1.504 1.295 1.239 1.231 0.356
direct 3 1.547 38.910 1.340 1.309 1.441 1.344 0.333
direct 4 2.370 34.112 1.216 1.140 1.167 1.176 0.321
direct 5 2.552 35.170 1.502 1.253 1.253 1.237 0.328
direct 6 2.046 31.970 1.467 1.190 1.239 1.278 0.358
direct 7 1.920 36.286 1.326 1.102 1.158 1.187 0.336
direct 8 1.244 36.597 1.207 1.074 1.109 1.144 0.312
direct 9 1.972 34.563 1.209 1.190 1.163 1.159 0.280
direct 10 1.591 37.536 1.658 1.213 1.275 2.102 0.861
direct 11 1.607 34.854 1.233 1.074 1.145 1.190 0.308
direct 12 1.495 33.523 1.293 1.121 1.153 1.233 1.073
direct 13 1.619 38.208 1.270 1.123 1.146 1.160 0.331
direct 14 2.134 39.476 1.231 1.405 1.461 1.466 0.317
direct 15 1.568 33.663 1.235 1.175 1.255 1.171 0.313
direct 16 2.148 39.179 1.261 1.206 1.156 1.166 0.583
direct 17 2.046 40.491 1.279 1.247 1.552 1.492 0.338
direct 18 1.642 34.353 1.274 1.429 1.243 1.181 0.318
direct 19 1.510 54.802 1.254 1.100 1.160 1.417 0.476
lookup 0 1.492 37.234 1.836 2.022 1.588 1.486 0.383
lookup 1 2.131 39.784 3.111 2.134 1.646 1.484 0.857
lookup 2 2.305 34.540 1.594 1.471 1.431 1.610 0.327
lookup 3 1.656 36.364 1.744 1.823 1.517 1.955 0.454
lookup 4 1.571 38.805 2.619 2.431 2.500 2.165 0.353
lookup 5 2.067 39.619 2.047 1.443 1.466 1.448 0.356
lookup 6 1.999 34.471 1.604 1.582 2.047 3.153 0.924
lookup 7 1.570 40.576 2.626 2.137 2.943 2.269 0.466
lookup 8 2.285 34.880 2.094 1.852 1.456 1.618 0.348
lookup 9 1.394 36.248 1.568 1.413 1.589 1.915 0.406
lookup 10 1.695 37.086 1.557 1.407 1.727 2.651 0.385
lookup 11 1.100 33.822 1.581 1.393 1.374 1.367 0.296
lookup 12 1.588 37.400 2.247 2.121 2.138 2.391 0.578
lookup 13 1.648 39.575 3.669 2.710 2.836 2.408 0.635
lookup 14 2.160 36.924 1.840 1.684 1.594 1.585 0.309
lookup 15 1.482 34.907 2.250 1.964 1.868 3.078 0.557
lookup 16 1.709 39.487 1.655 1.494 3.093 2.789 0.961
lookup 17 2.113 35.130 1.759 1.473 1.602 1.546 0.373
lookup 18 1.814 34.055 1.635 1.360 1.450 1.517 0.298
lookup 19 0.807 71.788 1.848 2.539 1.902 2.383 0.518
relay 0 1.299 20.125 3.600 4.595 3.849 2.725 0.895
relay 1 1.063 18.668 5.128 3.249 5.813 4.201 9.411
relay 2 2.410 19.981 2.842 3.155 4.236 3.704 0.616
relay 3 1.160 18.935 2.777 3.905 4.344 5.681 0.680
relay 4 1.551 24.101 4.048 2.787 2.568 2.734 0.471
relay 5 1.431 19.478 3.632 2.641 2.866 3.280 0.557
relay 6 1.532 19.178 3.806 4.359 4.110 3.746 0.889
relay 7 1.360 19.093 2.747 3.095 3.033 2.766 0.556
relay 8 1.227 19.520 3.167 4.393 3.827 3.490 0.739
relay 9 0.993 17.219 2.854 3.125 2.657 2.833 0.934
relay 10 1.081 19.401 3.617 4.012 3.175 4.561 1.326
relay 11 1.164 30.225 6.243 5.073 14.825 15.489 0.697
relay 12 1.698 16.856 3.051 4.172 2.664 2.787 0.608
relay 13 0.948 17.797 4.137 4.674 3.346 3.681 0.473
relay 14 2.628 19.468 2.834 3.139 2.854 2.992 0.818
relay 15 1.091 17.105 3.634 3.559 3.870 3.960 0.726
relay 16 0.926 17.230 3.797 3.367 4.235 3.273 1.198
relay 17 1.970 21.072 2.560 2.798 2.965 3.286 0.905
relay 18 1.365 18.034 4.071 12.815 2.755 2.497 0.581
relay 19 1.148 19.751 3.344 2.787 2.952 2.754 0.555

route | 20 new endpoint first calls | 20 paired warm calls | 20 retirement-to-success
direct 1.826 1.707 1.431 1.440 1.404 2.191 2.161 3.300 4.091 3.862 2.784 1.502 1.499 1.632 1.619 1.835 1.529 1.432 1.476 1.346 | 1.580 1.286 1.248 1.216 1.245 1.943 1.887 3.576 12.672 10.937 2.124 1.244 1.251 1.462 1.396 1.552 1.320 1.307 1.248 1.254 | 3.225 3.873 2.525 2.392 2.359 3.544 3.774 5.533 7.323 6.847 6.029 2.591 2.482 2.697 3.053 3.307 2.599 2.440 2.640 2.301
lookup 1.692 1.658 1.657 1.550 1.640 2.886 2.479 1.659 2.859 1.847 1.694 1.854 1.865 1.626 1.676 1.992 1.957 1.844 2.145 1.829 | 1.459 1.577 1.489 1.446 1.738 2.248 1.736 1.780 2.255 1.760 1.519 1.903 1.457 1.467 2.668 1.917 1.746 1.887 2.382 1.581 | 3.131 3.310 2.715 2.659 2.677 4.292 3.808 2.788 5.255 3.821 3.040 2.921 3.330 2.636 2.592 3.257 3.087 2.925 3.675 2.955
relay 18.189 17.256 19.535 22.271 18.718 18.776 17.066 16.923 17.818 17.026 17.406 16.622 16.994 18.297 17.290 16.314 15.740 21.602 16.376 16.483 | 3.320 2.999 2.847 3.689 3.857 2.970 3.747 3.123 2.632 3.856 3.687 4.078 2.757 2.977 2.915 2.662 2.842 3.876 2.737 2.760 | 19.607 18.749 21.183 23.817 22.291 20.761 18.490 18.277 19.497 18.293 19.124 18.242 18.636 20.176 18.960 17.653 17.281 23.833 18.809 17.778

fresh ABI pair | open (total, longest poll) | first (total, longest poll, its CPU) | repeat | shutdown
0 4.529 3.348 69.859 38.468 38.148 1.546 0.239
1 3.930 2.921 84.625 40.427 40.167 1.699 0.315
2 4.043 2.979 79.398 39.092 38.840 2.193 0.316
3 3.950 3.005 72.811 40.355 40.067 1.645 0.284
4 4.128 3.225 83.318 39.949 39.683 2.528 0.285
5 3.785 2.909 75.091 40.081 39.840 1.949 0.271
6 3.812 2.923 72.818 40.317 39.952 1.896 0.344
7 3.942 3.087 70.469 38.518 38.315 1.847 0.390
8 4.332 3.389 71.994 37.065 36.849 2.641 0.517
9 4.170 3.329 76.954 35.886 35.710 3.868 0.604
10 3.660 2.887 67.588 36.856 36.660 1.453 0.243
11 3.872 2.923 65.689 34.659 34.549 1.853 0.325
12 4.668 3.357 70.151 36.013 35.837 1.529 0.253
13 5.336 3.958 69.293 36.867 36.594 1.978 0.462
14 4.109 3.220 78.247 36.809 36.546 1.585 0.258
15 3.941 3.143 69.186 37.651 37.362 1.667 0.271
16 5.097 4.223 71.166 32.518 32.361 1.906 0.463
17 3.666 2.939 68.333 37.653 37.329 1.511 0.275
18 3.889 2.972 80.101 39.043 38.724 1.681 0.261
19 4.706 3.681 68.831 35.946 35.708 1.568 0.241

KX control | normal dial to Connecting | first and second provider starts | subsequent dial to Connecting
1 31.069 34.532 0.046 0.281
2 35.402 34.551 0.065 0.380
3 34.019 29.576 0.051 0.310
4 34.491 36.395 0.052 0.296
5 34.980 32.590 0.046 0.270
6 30.894 33.794 0.053 0.353
7 35.640 37.818 0.049 0.271
8 32.238 37.062 0.048 0.357
9 32.921 34.522 0.054 0.578
10 37.824 34.563 0.046 0.264
```

</details>

<details>
<summary>Temporary instrumentation</summary>

<!-- file inject.py -->
```python
from pathlib import Path
p=Path("crates/client/src/lib.rs")
s=p.read_text()
def change(a,b):
    global s
    assert s.count(a)==1,a
    s=s.replace(a,b)
change("mod tests;", """mod tests;
#[cfg(test)] mod bench;
#[cfg(test)] use bench::mark;""")
change("ep.connect(addr, ALPN)", """async {
        let f = ep.connect_with_opts(addr,ALPN,Default::default()).await?;
        mark("connecting");
        Ok::<_,ConnectError>(f.await?)
    }""")
for token,label in [
("let conn = timeout(limit","dial"),
("if verified_peer_group","auth"),("Ok(PeerConnection {","group"),
("send.write_all","credit"),("receive(&mut recv)","fin"),
("let (settled, receiver)","bind"),("Ok(Self {","bound"),
("endpoint.close().await;","close"),("if !endpoint.is_closed()", "closed")]:
    change(token,'mark("'+label+'"); '+token)
change("Ok(status),","{mark(\"valid\");Ok(status)},")
change("path: current_path(&conn),",'path: {let p=current_path(&conn);mark(p.unwrap_or("unknown"));p},')
change("result = query(&op.endpoint, addr)",'result = async {mark("admit"); query(&op.endpoint, addr).await}')
change("if let Some(resolver)",'builder = bench::routes(builder); if let Some(resolver)')
p.write_text(s)
with Path('crates/core/src/network.rs').open('a') as f:
    f.write('''
pub fn test_start() {
    for _ in 0..2 {
        let t = std::time::Instant::now();
        drop(kx_group::X25519MLKEM768.start().unwrap());
        println!("K {}", t.elapsed().as_nanos());
    }
}
''')
```

</details>

<details>
<summary>Client test, controlled responder and signed record fixture</summary>

<!-- file bench.rs -->
```rust
use super::*;
use iroh::{
    RelayConfig, RelayMap, RelayMode, RelayUrl,
    address_lookup::{EndpointInfo, PkarrResolver},
    dns::{DnsResolver, NameserverConfig},
};
use std::{
    env, fs,
    sync::{Arc, OnceLock},
    time::Instant,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, UdpSocket},
    time::sleep,
};
static ZERO: OnceLock<Instant> = OnceLock::new();
static HTTP: OnceLock<String> = OnceLock::new();
pub fn mark(s: &str) {
    println!(
        "M {} {s}",
        ZERO.get_or_init(Instant::now).elapsed().as_nanos()
    )
}
fn mode() -> String {
    env::var("MODE").unwrap()
}
fn snap() {
    let f: Vec<_> = fs::read_dir("/proc/self/fd").unwrap().flatten().collect();
    let sockets = f
        .iter()
        .filter(|x| {
            fs::read_link(x.path()).is_ok_and(|p| p.to_string_lossy().starts_with("socket:"))
        })
        .count();
    let m = fs::read_to_string("/proc/self/status").unwrap();
    println!(
        "R {} {} {} {}",
        f.len(),
        sockets,
        Handle::current().metrics().num_alive_tasks(),
        m.lines()
            .find(|s| s.starts_with("VmRSS"))
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
    );
}
fn url() -> RelayUrl {
    fs::read_to_string("../relay51/url")
        .unwrap()
        .parse()
        .unwrap()
}
fn relay(b: Builder) -> Builder {
    let roots =
        iroh::tls::CaTlsConfig::custom_roots([fs::read("../relay51/ca.der").unwrap().into()]);
    let map = RelayMap::from_iter([Arc::new(RelayConfig::new(url(), None))]);
    b.clear_ip_transports()
        .relay_mode(RelayMode::Custom(map))
        .ca_tls_config(roots)
}
pub fn routes(mut b: Builder) -> Builder {
    if mode() == "relay" {
        b = relay(b)
    }
    if let Some(h) = HTTP.get() {
        b = b.address_lookup(PkarrResolver::builder(h.parse().unwrap()))
    }
    b
}
async fn open(seed: &[u8; 32]) -> Client {
    mark("open");
    let k = SecretKey::from_bytes(seed);
    mark("identity");
    let d = DnsResolver::builder()
        .add_nameserver_config(NameserverConfig::udp("127.0.0.1".parse().unwrap()))
        .build();
    mark("dns");
    let c = Client::open(k, true, Some(d)).await.unwrap();
    mark("local");
    if mode() == "relay" {
        let ep = c.ready.lock().unwrap().as_ref().unwrap().endpoint.clone();
        assert!(ep.bound_sockets().is_empty());
        if env::var_os("WATCH").is_some() {
            tokio::spawn(async move {
                ep.online().await;
                mark("online")
            });
        }
    }
    c
}
async fn retire(c: Client) {
    mark("retire");
    c.shutdown().await.unwrap();
    mark("ack");
    drop(c);
}
async fn read(c: &Client, a: EndpointAddr) -> Result<Status, QueryError> {
    mark("start");
    let op = c.status(a);
    mark("created");
    let r = op.await;
    mark(match r {
        Ok(Status::NotAwaiting) => "ok",
        Err(e) => error_text(e),
        _ => panic!(),
    });
    r
}
async fn serve(s: Endpoint, id: EndpointId) {
    let mut n = 0;
    while let Some(incoming) = s.accept().await {
        mark("accept");
        let Ok(c) = incoming.await else {
            mark("lost");
            continue;
        };
        assert_eq!(c.remote_id(), id);
        assert!(verified_peer_group(&c).is_some());
        c.set_max_concurrent_bi_streams(1u32.into());
        let Ok((mut tx, mut rx)) = c.accept_bi().await else {
            continue;
        };
        assert_eq!(receive(&mut rx).await.unwrap(), Message::StatusRequest);
        mark("request");
        n += 1;
        match (mode().as_str(), n) {
            ("close", 1) => c.close(0u32.into(), b""),
            ("hold", 1) => {}
            _ => {
                tx.write_all(&Message::StatusResponse(Status::NotAwaiting).frame())
                    .await
                    .unwrap();
                tx.finish().unwrap();
            }
        }
        c.closed().await;
    }
}
async fn lookup(payload: Vec<u8>, gate: watch::Receiver<bool>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    HTTP.set(format!("http://{}", l.local_addr().unwrap()))
        .unwrap();
    tokio::spawn(async move {
        for i in 0..100 {
            let (mut s, _) = l.accept().await.unwrap();
            let mut g = gate.clone();
            let p = payload.clone();
            tokio::spawn(async move {
                let mut buf = [0; 4096];
                let mut n = 0;
                while !buf[..n].ends_with(b"\r\n\r\n") {
                    let m = s.read(&mut buf[n..]).await.unwrap();
                    assert!(m > 0);
                    n += m;
                }
                mark("get");
                if mode() == "stuck" && i == 0 {
                    let _ = s.read(&mut buf).await;
                    mark("eof");
                    return;
                }
                if mode() == "negative" && !*g.borrow() {
                    s.write_all(
                        b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                    )
                    .await
                    .unwrap();
                    return;
                }
                if g.wait_for(|v| *v).await.is_err() {
                    return;
                }
                mark("offer");
                let h = format!(
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    p.len()
                );
                if s.write_all(h.as_bytes()).await.is_ok() {
                    let _ = s.write_all(&p).await;
                }
            });
        }
    });
}
async fn delay(ms: u64) {
    sleep(Duration::from_millis(ms)).await
}
#[tokio::test]
async fn latency51() {
    mark("base");
    snap();
    let m = mode();
    let plan = env::var("PLAN").unwrap();
    let offset: u64 = env::var("MS").unwrap().parse().unwrap();
    let k = SecretKey::generate();
    let seed = SecretKey::generate().to_bytes();
    let id = SecretKey::from_bytes(&seed).public();
    let u = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let ad = u.local_addr().unwrap();
    let (gate, rx) = watch::channel(false);
    let direct = address(k.public(), Some(ad));
    let a = if matches!(m.as_str(), "lookup" | "stuck" | "negative" | "relay") {
        let hint = if m == "relay" {
            EndpointAddr::new(k.public()).with_relay_url(url())
        } else {
            direct
        };
        lookup(
            EndpointInfo::from(hint)
                .to_pkarr_signed_packet(&k, 30)
                .unwrap()
                .to_relay_payload(),
            rx,
        )
        .await;
        EndpointAddr::new(k.public())
    } else {
        direct
    };
    let server = async {
        if offset > 0 {
            let mut b = [0; 2048];
            let t = delay(offset);
            tokio::pin!(t);
            loop {
                tokio::select! {_=&mut t=>break,_=u.recv(&mut b)=>mark("packet")}
            }
        }
        drop(u);
        let b = Endpoint::builder(presets::Minimal).alpns(vec![ALPN.to_vec()]);
        let b = if m == "relay" {
            relay(b)
        } else {
            b.clear_ip_transports().bind_addr(ad).unwrap()
        };
        let s = bind(b, k).await.unwrap();
        if m == "relay" {
            assert!(s.bound_sockets().is_empty());
            s.online().await;
        }
        tokio::spawn(serve(s.clone(), id));
        mark("available");
        gate.send_replace(true);
        s
    };
    if env::var_os("EARLY").is_some() {
        gate.send_replace(true);
    }
    let mut server = Box::pin(server);
    let pre = if offset == 0 {
        Some(server.as_mut().await)
    } else {
        None
    };
    let mut c = open(&seed).await;
    if plan == "kx" {
        peerunlock_core::network::test_start();
    }
    let check = async {
        for budget in match plan.as_str() {
            "same" | "new" => vec![1000, 2000, 5000],
            "manual" | "replace" => vec![offset + 50],
            _ => vec![],
        } {
            let mut op = Box::pin(read(&c, a.clone()));
            tokio::select! {
              r=&mut op=>{drop(op);retire(c).await;return r},
              _=delay(budget)=>{mark("cancel");drop(op);mark("settled");snap();}
            }
            if plan == "new" || plan == "replace" {
                retire(c).await;
                c = open(&seed).await;
            }
        }
        let r = read(&c, a.clone()).await;
        if plan == "watch" {
            delay(500).await;
        }
        if plan == "repeat" {
            for _ in 0..20 {
                retire(c).await;
                c = open(&seed).await;
                read(&c, a.clone()).await.unwrap();
                read(&c, a.clone()).await.unwrap();
            }
        }
        if plan == "batch" {
            assert!(r.is_ok());
            for _ in 0..4 {
                read(&c, a.clone()).await.unwrap();
            }
        }
        if m == "close" || m == "hold" {
            assert!(r.is_err());
            read(&c, a.clone()).await.unwrap();
        }
        snap();
        retire(c).await;
        r
    };
    let (s, r) = if offset == 0 {
        (pre.unwrap(), check.await)
    } else {
        tokio::join!(biased;server,check)
    };
    if r.is_err() {
        mark("reopen");
        let fresh = open(&seed).await;
        read(&fresh, a).await.unwrap();
        retire(fresh).await;
    }
    s.close().await;
    drop(s);
    delay(150).await;
    mark("end");
    snap()
}
#[tokio::test]
async fn additional51() {
    mark("base");
    snap();
    let m = mode();
    let sk = SecretKey::from_bytes(&[41; 32]);
    let seed = [42; 32];
    let id = SecretKey::from_bytes(&seed).public();
    let bind_at = |ad: SocketAddr| {
        bind(
            Endpoint::builder(presets::Minimal)
                .clear_ip_transports()
                .bind_addr(ad)
                .unwrap()
                .alpns(vec![ALPN.to_vec()]),
            sk.clone(),
        )
    };
    if m == "exit" {
        let ad: SocketAddr = env::var("ADDR").unwrap().parse().unwrap();
        assert!(ad.ip().is_loopback());
        let s = bind_at(ad).await.unwrap();
        mark("listening");
        let c = s.accept().await.unwrap().await.unwrap();
        assert_eq!(c.remote_id(), id);
        assert!(verified_peer_group(&c).is_some());
        c.set_max_concurrent_bi_streams(1u32.into());
        let (_tx, mut rx) = c.accept_bi().await.unwrap();
        assert_eq!(receive(&mut rx).await.unwrap(), Message::StatusRequest);
        std::process::exit(0)
    }
    let u = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let ad = u.local_addr().unwrap();
    drop(u);
    let a = address(sk.public(), Some(ad));
    let (tx, rx) = watch::channel(false);
    if m == "negative" {
        lookup(
            EndpointInfo::from(a.clone())
                .to_pkarr_signed_packet(&sk, 30)
                .unwrap()
                .to_relay_payload(),
            rx,
        )
        .await;
    }
    let c = open(&seed).await;
    if m == "vanish" {
        let mut child = std::process::Command::new(env::current_exe().unwrap())
            .args(["bench::additional51", "--nocapture"])
            .env("MODE", "exit")
            .env("ADDR", ad.to_string())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        delay(150).await;
        let (r, ()) = tokio::join!(read(&c, a.clone()), async {
            while child.try_wait().unwrap().is_none() {
                delay(1).await
            }
            assert!(child.wait().unwrap().success());
            mark("exited")
        });
        assert_eq!(r, Err(QueryError::TimedOut));
    }
    let no_hint = EndpointAddr::new(sk.public());
    if m == "negative" {
        assert_eq!(
            read(&c, no_hint.clone()).await,
            Err(QueryError::Unreachable)
        );
        delay(250).await;
    }
    let s = bind_at(ad).await.unwrap();
    tokio::spawn(serve(s.clone(), id));
    mark("available");
    tx.send_replace(true);
    if m == "siblings" {
        let mut sinks = vec![];
        let mut ops = vec![];
        read(&c, a.clone()).await.unwrap();
        for _ in 0..3 {
            let u = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let mut op = Box::pin(c.status(address(
                SecretKey::generate().public(),
                Some(u.local_addr().unwrap()),
            )));
            let mut buf = [0; 2048];
            tokio::select! {_=&mut op=>panic!(),_=u.recv(&mut buf)=>{}}
            ops.push(op);
            sinks.push(u);
        }
        snap();
        for _ in 0..10 {
            read(&c, a.clone()).await.unwrap();
        }
        mark("cancel");
        drop(ops.pop());
        mark("settled");
        for _ in 0..10 {
            read(&c, a.clone()).await.unwrap();
        }
        drop(ops);
        snap()
    } else {
        read(&c, if m == "negative" { no_hint } else { a })
            .await
            .unwrap();
    }
    retire(c).await;
    s.close().await;
    drop(s);
    delay(150).await;
    snap();
}
```

</details>

<details>
<summary>Isolated V3 relay</summary>

<!-- file relay.rs -->
```rust
#[tokio::test]
async fn local51() {
    use std::{fs, net::TcpListener};
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}/", l.local_addr().unwrap());
    let (roots, server_config) = testing::self_signed_tls_certs_and_config();
    let mut r = testing::relay_config();
    r.tls = Some(TlsConfig::from_https_listener(l, CertConfig::Manual { server_config }).unwrap());
    r.min_protocol_version = crate::http::ProtocolVersion::V3;
    r.relay_urls = Some(RelayUrls::new([url.parse().unwrap()]).unwrap());
    let _s = Server::spawn(ServerConfig {
        relay: Some(r),
        quic: None,
        metrics_addr: None,
    })
    .await
    .unwrap();
    fs::write("ca.der", roots[0].as_ref()).unwrap();
    fs::write("url", url).unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(360)).await;
}
```

</details>

<details>
<summary>Process ordering and matrix</summary>

<!-- file matrix.py -->
```python
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os, subprocess

out = Path("runs")
out.mkdir()
def run(x):
    mode, plan, offset, i = x
    name = f"{mode}-{plan}-{offset}-{i}"
    env = dict(os.environ, MS=str(offset), PLAN=plan, MODE=mode)
    with (out/name).open("w") as log:
        r = subprocess.run(["timeout","55","./probe","bench::latency51","--nocapture"],
                           stdout=log, stderr=subprocess.STDOUT, env=env)
    print(name, r.returncode, os.getloadavg()[0], flush=True)
    r.check_returncode()

def rotate(a,i):
    return a[i%len(a):] + a[:i%len(a)]

def group(offsets, main):
    jobs = [("close","keep",0,0),("hold","keep",0,0),("direct","keep",21000,0)] if main else []
    for i,t in enumerate(offsets):
        for p in rotate(["keep","same","new","manual"],i):
            jobs.append(("direct",p,t,0))
        if main:
            for p in (["keep","same","new"] if t in (2000,10000) else ["keep"]):
                jobs.append(("lookup",p,t,0))
    if main:
        for m in ["stuck","negative","relay"]:
            for p in ["keep","same","new","manual","replace"]:
                jobs.append((m,p,2000,0))
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(run,jobs))

for i in range(20):
    for m in rotate(["direct","lookup","relay"],i):
        run((m,"batch",0,i))
group([250,1000,2000,5000,10000,15000],True)
group([1300,3500,7500,15500],False)
```

</details>

<details>
<summary>Linux host ABI only</summary>

<!-- file binding.py -->
```python
from pathlib import Path
import subprocess as sp,socket,tempfile,struct
prefix=Path('review/50A-native-client-lifecycle.md').read_text().split('```python\n')[1].split('def poll(')[0]
exec(prefix.replace('/debug/','/release/'))
with_cpu = "CPU51" in os.environ
now=time.monotonic_ns
def string(s):return struct.pack('>i',len(s))+s.encode()
def drive(op,create,t,delay=0):
 start=now()
 h=create()
 made=now()
 polls=[]
 f=fn('f.rust_future_poll_'+t,None,H,type(cb),H)
 while True:
  if with_cpu:
   a=now(); cpu=time.thread_time_ns()
   f(h,cb,1)
   polls.extend((now()-a,time.thread_time_ns()-cpu))
  else:
   a=now(); f(h,cb,1); polls.append(now()-a)
  if not q.get(timeout=28):break
 ready=now()
 if delay:time.sleep(delay)
 s=S()
 rtype={'u64':H,'rust_buffer':B,'void':None}[t]
 complete=fn('f.rust_future_complete_'+t,rtype,H,P)
 before=now()
 x=complete(h,c.byref(s))
 assert not s.code
 if t=='rust_buffer':
  assert c.string_at(x.data,x.len)==struct.pack('>i',1)
  fn('f.rustbuffer_free',None,B,P)(x,c.byref(s))
  assert not s.code
 fn('f.rust_future_free_'+t,None,H)(h)
 end=now()
 print(op,made-start,ready-made,before-ready,end-before,end-start,*polls,flush=True)
 return x
def clone():
 s=S();y=fn('u.clone_clientsession',H,H,P)(x,c.byref(s));assert not s.code;return y
with tempfile.TemporaryDirectory() as d:
 daemon='target/release/peerunlockd'
 def cmd(key):return [daemon,'--identity-file',d+'/'+key]
 sid=sp.check_output([*cmd('server'),'init'], stderr=sp.DEVNULL).decode().strip()
 seed=os.urandom(32)
 Path(d+'/client').write_bytes(seed)
 cid=sp.check_output([*cmd('client'),'id']).decode().strip()
 with socket.socket(type=socket.SOCK_DGRAM) as sock:
  sock.bind(('127.0.0.1',0));port=str(sock.getsockname()[1])
 peer=string(sid)+b'\1'+string('127.0.0.1:'+port)
 p=sp.Popen([*cmd('server'),'serve','--direct-only','--listen-address','127.0.0.1','--listen-port',port,'--authorized-peer',cid],stdout=sp.DEVNULL,stderr=sp.DEVNULL)
 try:
  time.sleep(.35);assert p.poll() is None
  for i in range(1 if with_cpu else 22):
   x=drive('open',lambda:fn('u.func_open_session',H,B,I,B)(buf(struct.pack('>i',32)+seed),1,buf(struct.pack('>i',1)+string('127.0.0.1'))),'u64',.05 if i==21 else 0)
   for op in ['first','again']:
    drive(op,lambda:fn('u.method_clientsession_status',H,H,B)(clone(),buf(peer)),'rust_buffer')
   drive('shutdown',lambda:fn('u.method_clientsession_shutdown',H,H)(clone()),'void')
   s=S();fn('u.free_clientsession',None,H,P)(x,c.byref(s));assert not s.code
 finally:
  p.terminate();p.wait(timeout=5)
```

</details>
