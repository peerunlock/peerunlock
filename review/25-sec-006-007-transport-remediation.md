# SEC-006 and SEC-007 transport remediation

**The maintainer reported that the locked x86_64 Linux comprehensive gate passed after the listener fixture correction.** SEC-006 still blocks v0.1.0 pending independent source review and the remaining qualification for SEC-006 and SEC-007. The installed transport inventories, hosted Linux and macOS CI, and unrestricted and enforced relay-only public-network unlocks are outstanding. The physical update follows review and qualification.

On 2026-12-03, HEAD was `5973db7a33562e9f8428d5c53d71c755cf2a854b`, equal to the assessment baseline and local `origin/main`. The only pre-existing change was the intent-to-add file `review/24-final-security-assessment.md` (SHA-256 `3ae9e1dd27a9cbc1241617704f54ab4717db93db2a1f80c50738b96b92a299c1`). The index contained no staged content changes.

## Applicability and correction

- **SEC-006, High.** Noq processes incoming traffic before PeerUnlock can authenticate or refuse a client. Both N0 and direct-only listeners used the affected noq-proto 1.5.0. In the released 1.6.0 source, a draining or drained connection discards further traffic before the error path can request an invalid state transition. Stateless reset retains its defined handling. The released crate includes the in-memory regression `tests::draining_connection_ignores_protocol_violation`. The fix is entirely upstream. The original daemon process failure and its systemd result were never observed in this work. [Noq advisory](https://github.com/n0-computer/noq/security/advisories/GHSA-58v7-prvq-5462) · [Upstream correction and test](https://github.com/n0-computer/noq/commit/2a568d2878)
- **SEC-007, Medium for PeerUnlock, High upstream.** Legacy relay registration could be displaced if an endpoint connected to a malicious relay. A peer-supplied or discovered relay URL on a public-mode dial is relevant. This threatens relayed reachability. PeerUnlock still authenticates each end-to-end QUIC connection independently. In 1.6.0 the signed V3 challenge covers the canonical URL dialed by the endpoint. The relay verifies against its configured URLs. Native TLS exporter authentication remains available. If it needs the challenge path under V3, that challenge is URL-bound. [Iroh advisory](https://github.com/n0-computer/iroh/security/advisories/GHSA-6c8f-xpqm-ff3v) · [Released handshake](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/protos/handshake.rs)
- **PeerUnlock policy.** The shared builder calls `min_relay_protocol_version(iroh::RelayProtocolVersion::V3)`. This covers the normal CLI, both daemon bind attempts and the relay-enabled fixtures. Iroh passes the minimum to the relay actor for home and remote relays, filters the offered versions and rejects a missing, unknown or lower selection before the challenge handshake. Upstream reports its public 1.x relays support V3. Setting the floor does not add a relay to Minimal. Numeric client routing and direct-only listeners still work without one. Application ALPN is `peerunlock/1`, with the same frames and result codes 0–7. [Shared builder](../crates/core/src/network.rs) · [CLI](../crates/cli/src/network.rs) · [Daemon](../crates/daemon/src/listeners.rs) · [Relay client](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/client.rs)

## Dependency and packaging review

| Released crate or lock edge | Before → after | Reason |
| --- | --- | --- |
| iroh, iroh-base, iroh-dns, iroh-relay | 1.5.0 → 1.6.0 each | Workspace Iroh requirement moves to 1.6.0 with the existing ring-only provider selection and default features disabled. Iroh requires the new companion versions. Base supplies URL canonicalization. |
| noq, noq-proto, noq-udp | 1.5.0 → 1.6.0 each | Iroh raises its requirements for all three. The released Noq source in the registry is revision `e7ccaf74afc63b29003f48c817cb6ac4260684a9`. The Iroh crates are from `9432590936f1bb9b7ad6d3933d5584c0da1478fd`. |
| netwatch, netdev | 0.20.2 → 0.20.3, 0.47.0 → 0.48.1 | Iroh requires the new socket sender API. Netwatch requires netdev 0.48.1. n0-watcher already met the new 1.0.1 minimum. |
| sorted-index-buffer | 0.2.1 → removed | Noq now owns the sent-packet map implementation. |
| iroh-relay → iroh-metrics | Edge removed | Relay server metrics are optional in the new manifest. Iroh still pulls iroh-metrics. The production trees use the relay client. |
| pin-project-lite, sha2 | 0.2.18 → 0.2.19, 0.11.2 → 0.11.3 | Approved patch replacements for two yanks. These include the pin-projection soundness and target-specific hashing corrections reviewed in the assessment. [Pin-project-lite release](https://github.com/taiki-e/pin-project-lite/releases/tag/v0.2.19) · [SHA-2 changelog](https://github.com/RustCrypto/hashes/blob/sha2-v0.11.3/sha2/CHANGELOG.md) |

The full lock diff consists of those version/checksum and edge changes. Locked packages went from 368 to 367, including four workspace crates. The only additional manifest edit declares the existing Tokio `net` and `io-util` features for the CLI regression. The six distinct direct external workspace dependencies are the same. No new crate, compiler provider, native library or runtime service is required on the supported targets. Netdev retains the macOS SystemConfiguration link. Cargo.lock SHA-256 is `c8b37b809dd58696fb278090b9e789949b2ff348d2a9b383719da37c3bef0ea3`. Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2` and Crane `95e62def851e9d650f0eab63cb4f59a3306e20bd` retain their original pins.

For each binary and target, counted unique external name/version pairs in `cargo tree --locked --offline --target TARGET -p PACKAGE -e normal,build` before and after the update. Direct means an immediate external dependency of that binary's package. Transitive excludes those direct packages even when they are reachable again. All eight inspected trees resolved exactly one version of each of the seven Iroh/Noq crates above, all 1.6.0. No affected noq-proto remained anywhere in the lock.

| Platform | CLI direct / transitive before → after | Daemon direct / transitive before → after |
| --- | --- | --- |
| x86_64 Linux musl and local GNU | 6 / 231 → 6 / 230 | 5 / 232 → 5 / 231 |
| aarch64 Linux musl | 6 / 230 → 6 / 229 | 5 / 231 → 5 / 230 |
| x86_64 Darwin | 6 / 243 → 6 / 241 | — |
| aarch64 Darwin | 6 / 242 → 6 / 240 | — |

Darwin additionally drops objc2-security from its active tree as netwatch stops enabling the default Objective-C SystemConfiguration bindings. Source resolution confirms the intended inputs. Installed evidence must come from the separate static CLI and daemon outputs of the shared Linux compilation. The existing Nix recipe checks the stripped static ELF files, decodes audit metadata and enforces zero external runtime references. Darwin retains its native client package. [Packaging](../nix/rust-builds.nix)

**Advisory snapshot, 2026-12-03 UTC.** Cargo-audit 0.22.2 scanned 367 packages against 1,596 RustSec advisories, with zero vulnerability matches. The database revision matched upstream HEAD (`95ffa3a6ea9f8b8b614bc6c85eff2937f9cc758b`). The only warning was unmaintained chrono 0.4.45, reached via Windows netwatch/WMI edges and absent from all inspected Linux and Darwin production trees. OSV returned only that advisory for all 363 external package/version pairs. Checked the publishers' GitHub advisory lists directly, including the two December 2 disclosures and their stated fixed versions. Crates.io reported the four advisory-related versions and both replacement patches unyanked. [RustSec snapshot](https://github.com/RustSec/advisory-db/commit/95ffa3a6ea9f8b8b614bc6c85eff2937f9cc758b) · [Chrono warning](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) · [OSV batch API](https://google.github.io/osv.dev/post-v1-querybatch/) · [Noq advisories](https://github.com/n0-computer/noq/security/advisories) · [Iroh advisories](https://github.com/n0-computer/iroh/security/advisories)

## Transport behavior and existing dispositions

Compared the published 1.5.0 and 1.6.0 crate sources against the application call sites. [Iroh release notes](https://github.com/n0-computer/iroh/releases/tag/v1.6.0) · [Noq source comparison](https://github.com/n0-computer/noq/compare/c7b87d5843c2335c8a15b21324fb4fce99572ed8...e7ccaf74afc63b29003f48c817cb6ac4260684a9)

- **Listener and authentication.** N0 and Minimal preset construction, pinned server ID, ALPN and authenticated incoming peer ID retain their semantics. NAT traversal may start before application admission. Required socket selection, IPv6-only binding, restricted-address rebinding and the limited IPv4 retry still use the selected address/port. The new netwatch sender reads the current UDP segmentation limit after a kernel fallback. No new listener or route source was introduced.
- **Resources and shutdown.** The daemon gives zero initial bidi/uni credit, disables application datagram reception and uses 1 KiB connection/stream receive windows. After allowlisting, it grants one bidi stream for one bounded exchange. Noq checks the entire offset span in `read_to_end` even when chunks arrive out of order, and releases buffered sends on reset. PeerUnlock uses checked-length exact reads and small bounded writes. Noq limits connection-ID replacement and caps the peer-influenced three-PTO contribution to close/idle timers at 60 seconds. This supplies no overall endpoint shutdown deadline. Iroh now uses Tokio time in the Noq runtime, stops preferring a removed home relay and drops datagrams for a full outbound relay queue so other relays can progress. Application deadlines, 32 workers, one-second shutdown grace, cancellation/join and subsequent endpoint close still apply. No worker ownership or systemd restart change was needed.
- **SEC-002.** Keyed hashing hardens remote-influenced map operations against collisions. The endpoint still owns address translations across worker and connection lifetimes, without a demonstrated cardinality or lifetime bound. Targeted denial remains an accepted residual risk. Retain the 64 MiB memory ceiling, zero service swap, group OOM kill and rate-limited `Restart=on-abnormal`. [Upstream map issue](https://github.com/n0-computer/iroh/issues/4293) · [Containment disposition](10-sec-002-containment.md)
- **SEC-003.** Review 07 rated it Medium. Review 09 reassessed it Low for this deployment, and the maintainer accepted the client availability risk. Native N0 still publishes and resolves through the existing services. The HTTPS/Pkarr reader still collects the response with `.bytes()` before signed-packet validation. The new DNS **server** request limits protect a different component. [Original report](07-security-review.md) · [Focused reassessment](09-sec-002-003-transport.md) · [Released client reader](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/address_lookup/pkarr.rs#L688)
- **SEC-001, SEC-004 and SEC-005 remain closed.** The update touches no provisioning, retirement ledger, delivery, observation or terminal code. Existing tests cover fail-closed identity handling, one accepted transaction, truthful outcomes, independent console recovery and terminal-bound secret entry. A pinned key still proves neither boot integrity nor physical identity. [Provisioning](08-sec-001-provisioning.md) · [Transaction and terminal dispositions](11-sec-004-005-remediation.md)

## Local evidence

| Layer | Result |
| --- | --- |
| PeerUnlock, x86_64 GNU/Linux, rustc 1.99.1 and Cargo 1.99.0 | Passed `cargo fmt --all -- --check`, `cargo build --locked --workspace --all-targets`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace` and `git diff --check`. The 75 distinct unit/integration tests and four compile-fail doctests include direct-only loopback, pin/ALPN/allowlist rejection, worker saturation and subsequent service, listener selection, cancellation, retirement and PTY tests. |
| PeerUnlock relay policy regression | A loopback listener observes the shared builder's WebSocket upgrade for a peer-supplied relay route. The only offered version was V3. Removing the floor in a disposable copy made the test fail with V3, V2 and V1 offered. The original fixture first captured a latency probe, then timed out with probes disabled. The final fixture dials a specific peer relay with an empty home relay map. [Regression](../crates/cli/tests/network.rs) |
| Released upstream crates, disposable copies with their own locks | The fixed noq-proto connection-state regression passed. With the iroh-relay `server` test feature, `client::tests::protocol_negotiation` passed against loopback servers, including successful V3 and rejection of a legacy-only server with a V3 minimum. All 17 handshake tests passed, including the URL mismatch and version mismatch cases. The Noq source provenance was verified against the published crate and upstream commit (the GitHub Release API lookup returned 404). [Negotiation test](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/client.rs#L719) |
| Authenticated relay data path | In a disposable workspace copy, started the upstream relay server on loopback with a configured URL and V3 minimum. Both shared-builder endpoints had empty direct socket lists and only this relay. The normal client verified the pinned server ID and received Pong from the real allowlisting daemon handler. The first fixture build used a struct literal for a non-exhaustive upstream config. Using its public default and setting the relay field passed. Server-only features and dependencies were confined to the disposable fixture. This exercised local HTTP/WebSocket relay transport and end-to-end QUIC with synthetic identities. Public TLS, discovery, enforced network policy and actual unlocks require the maintainer runs below. |
| Unprivileged Python fixtures | `python3 -B nix/tests/provisioning.py -v` passed 14/14 and `lab.py` passed 14/14. In the same directory, `resource-evidence.py` passed 7/8 with the real Unix queue check skipped (missing `ss`), and `qualify.py` passed 15/16 with the enrollment archive check skipped (missing GNU cpio). The Linux root checks provide those tools. |

Neither Nix level ran in the jail. Local validation used no privileged VM, encrypted device, physical server or adversarial public-network test. Previous qualification documents describe earlier binaries.

## Maintainer qualification

**First comprehensive run failed in the static x86_64 Linux workspace tests.** The daemon suite passed 36 of 37 tests. In `ipv6_only_and_same_port_across_families`, the last bind reported `EADDRINUSE`. The fixture took a port from an IPv6 probe, released it, and used it for two successive endpoints. It assumed that port would be available on both families immediately after endpoint shutdown. The log does not identify the socket that held it. The original test passed in 24 local GNU/Linux runs.

The corrected host fixture holds the collision probe open and lets the kernel allocate ports for each successful bind. It checks the exact IPv6-only and dual-loopback address sets and nonzero ports. The existing connectivity VM now starts the packaged daemon on both restricted addresses at one fixed port and checks both kernel sockets. The production listener still treats a collision as a startup error. [Host regression](../crates/daemon/src/network/tests.rs) · [Fixed-port guest check](../nix/tests/connectivity.nix)

On GNU/Linux, the corrected test passed 80/80 runs across eight concurrent processes with IPv6 enabled. The locked all-target workspace build, workspace tests, formatting, Clippy and diff checks passed. The local daemon bound both loopback addresses at UDP 4477 and returned authenticated direct Pong on each. The guest driver's Python syntax was checked locally.

**Comprehensive rerun passed.** The maintainer reported a successful `nix flake check -L` on the corrected working tree based on `5973db7a33562e9f8428d5c53d71c755cf2a854b`. The locked x86_64 Linux gate covers the static workspace tests, the fixed-port connectivity VM, two-guest direct connectivity, offline N0 encrypted-root unlocking, installed console recovery, cache modes, transaction ownership, retirement continuity across restart and both the 2 GiB and 4 GiB pressure profiles. This satisfies the comprehensive and quick qualification levels for this update. [Gate definitions](../flake.nix) · [Contributor workflow](../CONTRIBUTING.md)

**Installed transport inventories pending.** On the locked native x86_64 Linux KVM builder, use the reviewed checkout. The following Fish commands inspect both installed files. The inventory check requires each named crate exactly once at 1.6.0 and fails on a missing, duplicate or older version.

```fish
nix build -L --no-link .#peerunlock .#peerunlockd
set cli (nix eval --raw .#peerunlock.outPath)
set daemon (nix eval --raw .#peerunlockd.outPath)
function transport_inventory
    nix shell --inputs-from . nixpkgs#rust-audit-info -c rust-audit-info "$argv[1]" |
        nix shell --inputs-from . nixpkgs#jq -c jq -es '
          ["iroh","iroh-base","iroh-dns","iroh-relay","noq","noq-proto","noq-udp"] as $want |
          [.[].packages[] | select(.name as $n | $want | index($n)) | [.name,.version]] | sort |
          if . == ($want | map([.,"1.6.0"])) then . else error("unexpected transport inventory: \(.)") end'
end
transport_inventory "$cli/bin/peerunlock"
and transport_inventory "$daemon/bin/peerunlockd"
nix-store -q --references "$cli"
nix-store -q --references "$daemon"
```

Record both paths, decoded inventories and zero external references per output. The passing package checks verify ELF architecture, static linkage, runtime reference restrictions and the presence of audit metadata. The version-specific inspection above still needs maintainer confirmation for both executables.

**Hosted CI.** Once the reviewed revision has a hosted CI run, select its exact commit and verify both Ubuntu workspace and macOS client jobs report success. Record the run URL, job conclusions and SHA.

```fish
set rev (git rev-parse HEAD)
set run_id (gh run list --workflow ci.yml --commit "$rev" --limit 1 --json databaseId --jq '.[0].databaseId // empty')
if test -n "$run_id"
    gh run watch "$run_id" --exit-status
    and gh run view "$run_id" --json headSha,url,jobs --jq '{headSha,url,jobs:[.jobs[]|{name,conclusion}]}'
else
    echo "CI evidence pending for $rev" >&2
end
```

**Public network.** Use matching updated builds for the client and each installed lab. Starting an old lab reuses its old initrd. For fresh installations on the KVM host, choose unused state directories and substitute the independently verified lab client public ID. On the independent client, use the updated CLI in the lab guide's `pu` function and pair the two fresh aliases with independently checked server IDs. Keep real IDs and receipts private. [Creation, pairing and evidence commands](../docs/LAB.md#listener-milestone-acceptance)

```fish
# Independent client, using the lab guide's existing client_lab directory and pu function
nix build -L .#peerunlock --out-link "$client_lab/package"
pu id
# KVM host, from the same reviewed checkout
set labs "$HOME/.local/state/peerunlock/sec006-007"
nix run .#lab -- --state "$labs/open" create --authorized-peer VERIFIED_CLIENT_HEX
nix run .#lab -- --state "$labs/relay" create --relay-only --authorized-peer VERIFIED_CLIENT_HEX
# After verifying the two server IDs, pair the aliases on the client as in the lab guide.
nix run .#lab -- --state "$labs/open" start
# Independent client, ordinary boot
pu status updated-lab
pu unlock updated-lab
echo $status
# Verify stage 2 at the console and power off the first guest.
# KVM host
nix run .#lab -- --state "$labs/relay" start
# Independent client, enforced relay-only boot
pu status updated-relay-lab
pu unlock updated-relay-lab
echo $status
```

On each boot require authenticated pending status, one interactive submission, its result and exit status, then independent evidence of the mounted encrypted root, active swap, one retirement and daemon cleanup. On the restricted boot verify relay status, dual-stack filter installation **before** daemon startup, rules and counters across submission. Status and submission use separate connections. On the unrestricted boot record only the path actually observed. Use normal operator traffic on the public relays.

## Physical deployment after review and qualification

1. In the private deployment configuration, point the existing PeerUnlock package override at the reviewed source and locked static daemon. Install the matching, inventory-checked CLI on the enrolled client. Retain both identities, the server pin, the allowlist, the LUKS target/keyslots and the existing guest wireless credentials. Compare public IDs against the existing enrollment.
2. With a working console available, build and install a **new boot generation** using the existing installation-time identity provisioning. Verify that its boot entry and initrd select the corrected daemon. Inventory the retained entries and specialisations privately. Each old initrd still embeds its original listener when booted. Keep any vulnerable rollback boot isolated from reachable networks and recover at the console. Generation removal and credential revocation are separate maintainer decisions.
3. Boot the updated generation. From the matching client, verify pending status and perform a single interactive remote unlock through the enrolled alias. Verify the active mapping, mounted read-write root, stage-2 startup and daemon exit on the physical server. On a separate cold boot of that same generation with wireless unavailable, verify an independent local console unlock. Record the revision, generation and the two outcomes privately before updating the qualification disposition. [Existing physical configuration and evidence](23-physical-deployment.md)
