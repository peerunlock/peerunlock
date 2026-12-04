# Stage B — One remote unlock transaction and the initial public protocol

Stage B is accepted after independent source review of `09f5eccdcd3369e0a6f4ea5206cd191e8e18f6de` and authoritative locked x86_64 Linux qualification of the implementation working tree before commit. One remote worker owns a handoff through outcome observation. Other authorized peers can query the daemon during that interval.

## Transaction ownership

Previously, the systemd mutex serialized handoffs. Once a worker released it, another worker could retire a different publication while the first was still observing. Each observer carried its request ID. The tracker set `last_attempt` on retirement, including before a final recheck that could fail. An earlier observer seeing a different ID returned `Unknown` to avoid reporting evidence from the later handoff. That ID had no role in restart recovery. [Original inventory](12-simplification.md#5-production-concurrency-and-ownership-model)

| Lifetime | Owner and boundary |
| --- | --- |
| Connection | The accept loop refuses excess incoming connections and tracks up to 32 workers in its `JoinSet`. A worker owns the handshake (20 seconds), the authenticated connection, one exchange and its response drain. Only a fully authenticated allowlisted peer receives credit for one bidirectional stream. |
| Application request | Dispatch starts after one bounded, canonical frame and its FIN. Ping and status share the five-second request budget. The client closes the status connection before human entry, retains the verified pin and authenticates a fresh submission connection. Neither status nor entry takes a transaction permit. |
| Acceptance and plaintext | While holding the shutdown watch read guard, the worker calls synchronous acceptance. A backend `try_lock` conflict returns `Busy`. A poisoned mutex returns `Unavailable`. Under the mutex it rescans, checks ID and supported bytes, then tries the single owned permit. Only the winner retires, rescans, checks the pinned recipient and deadline, and sends once. The one-second local budget is cooperative and the send is nonblocking. |
| Secret buffers | The CLI's bounded zeroizing input is consumed by encoding. Its 282-byte zeroizing frame lives through the write. The daemon lends a slice of its zeroizing receive payload. The local positive reply owns one bounded zeroizing copy for the datagram send. The local reply drops on return or error and the worker drops its payload before awaiting any outcome. |
| Accepted submission | `Submission::Observe` owns an `Arc` to the backend and the permit. The same worker moves both into the observation future. Each poll takes the backend mutex briefly, then sleeps 200 ms outside it if the evidence is inconclusive. A verified mapping or a new eligible publication ends the observation. The limit is 60 seconds. Loss of the client leaves the bounded observation running. |
| Release and response | The permit drops on handoff error, normal result, timeout, cancellation, worker abort or Rust unwinding. Passing the named `_transaction` parameter by value keeps it alive across observation awaits. The worker determines the unlock result before starting the separate five-second response write, FIN and peer-close budget. A slow peer can occupy one network worker during drain. |
| Shutdown | SIGINT/SIGTERM ends admission. Publishing the watch cutoff is ordered against the read guard spanning synchronous acceptance. Workers waiting for a handshake or request stop. Accepted work gets up to one second of grace, then the server aborts and joins remaining workers and the endpoint closes. Process death discards process-local ownership. Completed retirement entries survive. |

The tracker replaces `last_attempt` with a one-permit Tokio semaphore. Acquisition uses only `try_acquire_owned`. The added cost is one shared allocation and permit accounting per backend, with one acquire/release per eligible winner. This removes the observer ID, its supersession comparison and the outcome branch for a newer remote handoff. There is no new task, channel, waiting acquisition or plaintext queue. Rust drop releases the permit without reacquiring a potentially poisoned backend mutex. The existing admission limit, synchronous target mutex, shutdown watch and lifetime file lock each retain a separate job. [Backend adapter](../crates/daemon/src/backend.rs) · [Systemd transaction](../crates/daemon/src/systemd.rs) · [Network worker](../crates/daemon/src/network.rs)

A completed append still spends the publication if final validation or delivery fails. The tracker retains the current ID and pinned request for publication continuity, all consumed ask/socket numbers, and the most recent retired publisher's PID/start ticks to exclude a different publisher while the previous one lives. The broken-write flag and locked per-boot file still fail closed on damaged history. The format is an eight-byte header and up to 128 checked 56-byte entries. Restart reloads the record and assigns fresh IDs to eligible requests. The daemon still checks the pinned executable, requester, socket and target mapping. Local console agents operate independently. The production 64 MiB limit, zero service swap, group kill, abnormal-only restart, five-second delay and three-starts-per-minute limit continue to apply. [Systemd evidence and retirement](../docs/SYSTEMD.md) · [Containment qualification](10-sec-002-containment.md)

## Wire contract and operation

Both binaries use `peerunlock/1`. Wire results occupy eight consecutive values. Systemd can verify the mapping and recognize a new publication. It cannot tell which agent caused activation or positively diagnose an incorrect passphrase. The simulator's comparison of disposable bytes now models an observed mapping or renewal. Its controlled outcome, acceptance count, one-shot gate and cancellation handling remain test-only.

| Wire result | Unlock exit | Operator meaning |
| --- | ---: | --- |
| 0 ObservedUnlocked | 0 | Configured mapping observed open. Which attempt unlocked it and whether boot completed are unknown. |
| 1 NewRequest | 7 | A fresh request is eligible. The operator must start a new interaction and enter a passphrase again. |
| 2 Stale | 4 | A different ID is current. |
| 3 NoPending | 4 | No eligible publication, including a visible but spent request. |
| 4 Busy | 4 | Short backend contention, or an otherwise eligible submission during an active transaction. No new retirement or delivery. |
| 5 Unavailable | 4 | Local backend or operation failure. A failed final check can leave a spent request. |
| 6 UnsupportedPassphrase | 4 | Systemd cannot represent these bytes. Rejected before retirement. |
| 7 Unknown | 5 | The server explicitly reports it could not establish the outcome. An interrupted or invalid exchange also exits 5 with a different diagnostic. |

Pre-submission failures still exit 1 and argument errors exit 2. The old unlock-specific exit 3 disappears. Aggregate status still exits 3 for mixed results. No automatic retry occurs. The other wire enumerations already have contiguous assignments. Message tags run from 0 (Ping) to 5 (UnlockResult), including the separately typed secret request at tag 4. Status values are 0 (Unavailable), 1 (NotAwaiting) and 2 (Awaiting). Application close codes are 0 for normal closure, 1 for denial and 2 for an invalid exchange. The canonical CBOR shapes, four-byte length prefix, 16-byte ID and 256-byte padded field for 1–255 passphrase bytes retain their existing definitions. [Wire vectors](../docs/PROTOCOL.md) · [Client exits](../docs/USER-FLOWS.md#2-unlocking)

Pre-release development protocols are unstable. Historical binaries must never be mixed with the current implementation. Even a successful authenticated `peerunlock/1` handshake can pair builds that interpret result bytes differently. Deploy matching builds of the client and the daemon, including the intended initrd. Use console recovery for an older boot generation. The installed qualification fixture builds both generations from the same checkout, checks both against the packaged daemon and boots the retained and repaired generations. [Installed driver](../nix/tests/encrypted-boot.py) · [Deployment guide](../docs/NIXOS.md)

## Regression evidence

- Authenticated loopback peers race the same ID. While the winner is held, the duplicate sees no eligible request, ping and status complete, a new publication becomes visible, the old ID is stale and the matching new submission receives busy **before** releasing the winner. The acceptance count stays fixed. An explicit fresh submission succeeds after renewal. A second case holds the first connection open after result FIN while another transaction completes. [Network regressions](../crates/daemon/src/network/tests.rs)
- Disconnect after acceptance preserves the bounded observer. Tests check a competing rejection, timeout, preservation of the replacement, fresh submission, and explicit unknown to a connected peer on timeout. Shutdown tests cover the cutoff with a partially sent request, grace-period completion and forced worker termination. [Worker lifecycle tests](../crates/daemon/src/network/tests.rs)
- The real tracker, temporary history file, synthetic publisher files and real nonblocking Unix datagrams establish one delivery and byte-for-byte preserved retirement on stale, unsupported and competing eligible submissions. Tests hold a permit across renewal and a supplied mapping observation, reintroduce a retired publication after a later handoff and reopen the history. A failed final recheck releases ownership. A production observation future with an unavailable fixture target is polled into its wait, aborted and joined. The next eligible handoff can deliver once. These tests exercise local ownership and datagram delivery with disposable inputs. [Tracker fixtures](../crates/daemon/src/systemd/tests.rs)
- Codec tests pin each result to its exact frame, reject every result byte from 8 through 255, and verify a 282-byte frame for every supported length. A loopback daemon rejects an unrelated ALPN during handshake, then serves an authenticated request on `peerunlock/1`. Invalid or missing results never trigger another submission. The PTY fixture sends literal result codes, checks the exit and diagnostic for each, distinguishes explicit Unknown from an invalid code or interruption, and reauthentication to the retained pin after entry. [Codec](../crates/protocol/src/lib.rs) · [Client exchange](../crates/cli/src/network/tests.rs) · [CLI/PTY](../crates/cli/tests/unlock.rs)
- The new `observe-console` runtime regression passed in 3.94 seconds in the cache-disabled secondary-disk VM check. With the verified publisher stopped, the stock console agent queues the correct answer first. The remote client submits incorrect disposable bytes. One additional retirement and a subsequent authenticated status snapshot order the handoff before the publisher resumes. The case requires observed-unlocked exit 0 with unknown cause, independent verification of the mapped volume's plaintext, and exactly one added retirement. The existing console-only race, timeout, lost-result, cache and installed-boot cases remain in the gate. [Runtime driver](../nix/tests/unlock.nix) · [Guest expectations](../nix/tests/unlock-fixture.py)

## Local Linux validation

The revised protocol was validated on 2026-12-02 in the x86_64 Linux agent environment with the existing Cargo artifacts. Times are command wall times. The 69 distinct unit/integration tests include isolated child re-execution of six PTY tests and one hardening test, counted once each.

| Command or host fixture | Result | Seconds |
| --- | --- | ---: |
| `cargo fmt --all -- --check` | Pass | 0.186 |
| `cargo build --locked --workspace --all-targets` | Pass | 16.442 |
| `cargo test --locked --workspace` | 69 unit/integration and 4 compile-fail doctests passed, 0 failed or ignored | 12.903 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Pass | 1.536 |
| `cargo audit` | 368 locked dependencies scanned, 0 vulnerabilities, 2 allowed warnings | 0.899 |
| `python3 -B nix/tests/qualify.py -v` | 15 passed, 1 skipped (GNU cpio unavailable) | 11.988 |
| `python3 -B nix/tests/lab.py -v` | 13 passed | 2.692 |
| `python3 -B nix/tests/resource-evidence.py -v` | 7 passed, 1 skipped (ss unavailable) | 0.266 |
| `python3 -B nix/tests/provisioning.py -v` | 14 passed | 0.153 |
| Guest/driver syntax | Python compiled the guest helper and the runtime driver with fixture substitutions in both cache modes. Bash parsed the eight shell commands in the new case. | 0.058 |

The audit used RustSec revision `8b46c1ad6c00f8bf237b4b12a64652364eb3b2e8`. It reported the previously investigated unmaintained `chrono 0.4.45` (RUSTSEC-2026-0543) and yanked `sha2 0.11.2`. Neither lockfile changed. The initial development build flagged unused must-use permit values in three tracker tests. The final tests explicitly hold or drop those values and Clippy passed with warnings denied. The complete tracked diff was inspected and `git diff --check` passed. [Prior advisory disposition](10-sec-002-containment.md)

## Source size

Physical lines include comments and blanks. Integration tests, test files/modules and individually gated simulator arms/items count as test Rust. API documentation, including its compile-fail examples, counts as production. The baseline is the specified starting revision. The new VM scenario adds 21 net Nix/Python fixture lines outside these Rust counts.

| Crate | Production before → after | Test before → after |
| --- | ---: | ---: |
| CLI | 1,047 → 1,045 | 1,399 → 1,395 |
| Core | 204 → 204 | 158 → 158 |
| Daemon | 1,202 → 1,203 | 1,586 → 1,797 |
| Protocol | 168 → 164 | 155 → 165 |
| **Workspace** | **2,621 → 2,616 (−5)** | **3,298 → 3,515 (+217)** |

## Maintainer qualification and timing

The maintainer ran the authoritative locked `nix flake check -L` on x86_64 Linux against the implementation working tree before commit. All 14 applicable checks passed. The timing capture reported `nix=0 logger=0 wall_seconds=548`.

| Qualification provenance | Value |
| --- | --- |
| Qualified starting revision | `264ff9ca722b473a089fef23451c6fcdc5f8531f` |
| Qualified tracked patch SHA-256 | `dedd449bf51df13bc5afad3da2bc62c8c4205c92094c7617eee8cbed6e6127ba` |
| Accepted committed implementation | `09f5eccdcd3369e0a6f4ea5206cd191e8e18f6de` |

Both smoke boots, the complete installed qualification and both pressure profiles passed. Compiled dependency reuse remained effective. The 548-second comprehensive run on changed Rust source supports retaining the two-level cadence. Use `nix run .#qualify -- quick` for ordinary development acceptance and `nix flake check -L` for milestones, release and material changes listed in the [validation guidance](../AGENTS.md#validation).

Offline smoke recovery incurred an unnecessary stage-2 DHCP wait of approximately 30 seconds. Removing that wait is a small future fixture improvement.

Native Darwin, published stable Nixpkgs, public production-network and physical-system release qualification remained outstanding at Stage B acceptance.

### Timing capture procedure

For a comparable measurement on a native Linux KVM builder, run the comprehensive gate before realizing the quick subset on the same source. Use the Fish activity capture with the locked baseline and keep the evidence directory outside the checkout. The evaluations below identify the check and dependency derivations without building them. Stop on command failure. [A4 timing procedure](15-qualification-efficiency.md#one-maintainer-run-fish-native-linux-with-kvm)

```fish
set e (mktemp -d)
set native (uname -m)-linux
echo "Evidence in $e"
git rev-parse HEAD > "$e/commit"
git status --short --branch > "$e/status"
git diff --no-ext-diff --no-textconv --binary HEAD -- > "$e/checkout.patch"
sha256sum "$e/checkout.patch" flake.lock Cargo.lock > "$e/hashes"
nix flake metadata --no-write-lock-file --json . > "$e/flake.json"
nix --version > "$e/nix-version"
nix config show --json | jq 'with_entries(select(.key | IN("system","cores","max-jobs","system-features","builders","substituters")))' > "$e/builder.json"
set inventory 'cs: builtins.mapAttrs (_: c: { drv = c.drvPath; out = c.outPath; }) (cs // { release-deps = cs.peerunlock.cargoArtifacts; workspace-deps = cs.workspace-tests.cargoArtifacts; })'
nix eval --no-write-lock-file --option allow-import-from-derivation false --json ".#checks.$native" --apply "$inventory" > "$e/paths.json"
for out in (jq -r '.[].out' "$e/paths.json" | sort -u)
    if test -e "$out"
        echo "$out"
    end
end > "$e/present-before"

set started (date +%s)
nix flake check -L --log-format internal-json 2>&1 | awk '{print systime(), $0; fflush()}' > "$e/gate.activity"
set rc $pipestatus
printf 'nix=%s logger=%s wall_seconds=%s\n' $rc[1] $rc[2] (math (date +%s) - $started) | tee "$e/result"
```

Keep partial evidence on failure. After both statuses are zero, collect existing logs and builder intervals from that run.

```fish
nix path-info (jq -r 'del(."release-deps", ."workspace-deps") | .[].out' "$e/paths.json" | sort -u) > "$e/realized-checks"
jq -Rr 'capture("^(?<t>[0-9]+) @nix (?<json>.*)$") as $line | ($line.json | fromjson) as $e | select(($e.action == "start" and $e.type == 105) or $e.action == "stop") | [$line.t,$e.action,$e.id,$e.fields[0]] | @tsv' "$e/gate.activity" | awk -F '\t' '$2=="start" {begin[$3]=$1; drv[$3]=$4} $2=="stop" && ($3 in begin) {print $1-begin[$3], drv[$3]; delete begin[$3]; delete drv[$3]}' > "$e/build-seconds"
for c in (jq -r 'keys[]' "$e/paths.json")
    set drv (jq -r --arg c "$c" '.[$c].drv' "$e/paths.json")
    nix log "$drv" > "$e/$c.log" 2> "$e/$c.stderr"; or echo "Log unavailable for $c"
end
```

Record the shared production build once for both outputs, first-party compilation/linking, dependency artifact reuse or rebuilding, workspace harnesses/doctests, Clippy, smoke's two boots, runtime connectivity/unlock/cache drivers, and both installed drivers (including prior/current boots and the reserve run). Use the timestamped activity and the pre-run inventory to distinguish already-present outputs, substitutions and executed builders. A retrieved log alone can describe an older build. Record unavailable logs or timings explicitly and report gate wall time separately from overlapping builder intervals.

A successful full gate also realizes the quick checks. An optional subsequent `nix run .#qualify -- quick` demonstrates reuse. For package diagnosis use `nix build --no-write-lock-file --no-link -L .#peerunlock .#peerunlockd`. The full gate on the required native platforms and published stable baseline remains part of release qualification.
