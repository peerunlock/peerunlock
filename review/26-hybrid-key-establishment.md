# Hybrid key establishment before v0.1.0

**Decision for experimental v0.1.0.** The maintainer adopted mandatory X25519MLKEM768 on every PeerUnlock application connection, direct or relayed, to protect recorded sessions against future passive decryption. Public infrastructure TLS may negotiate a classical group. The minimum relay protocol remains V3. Endpoint authentication remains Ed25519. Post-quantum authentication, boot integrity and hardware authenticity are outside this decision.

The adopted implementation is `8515ae57f584f9bc2955b01ccc6b46fd4d19f0e9`, following the previously accepted Ring baseline `cb3aeae3745593d7599dd843b7ffd3a4b3fbfe2a`. This closure update began with a clean working tree at HEAD `54d0ab9b9dc6fcd2b9b9a02055d80b8802da0d82`, the implementation’s documentation-only successor. Use matching client and daemon builds.

## Security objective

A recorded disk passphrase can remain valuable for years. A passive observer who records an authenticated session today could recover it later if classical key establishment becomes tractable. The hybrid group combines ephemeral X25519 and ML-KEM-768 in TLS 1.3. Its intended confidentiality benefit holds if at least one component continues to protect the session secret, under the assumptions of the hybrid construction and TLS. The motivation assumes no practical break of the accepted transport today. [Iroh's investigation](https://www.iroh.computer/blog/iroh-post-quantum-handshakes) · [Rustls hybrid group](https://docs.rs/crate/rustls/0.23.46/source/src/crypto/aws_lc_rs/pq/mod.rs)

Authentication still uses Ed25519 raw public keys. A future active attacker able to forge those signatures could impersonate a pinned server, negotiate a perfectly valid hybrid connection and receive the operator's passphrase. Someone who extracts the server private identity from a stolen boot image can already impersonate that server. Hardware identity, boot integrity and physical custody require independent assurances. [PeerUnlock threat model](../docs/THREAT-MODEL.md) · [Iroh identity verifier](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/tls/verifier.rs)

## Pinned implementation

Inspected the registry sources selected by Cargo.lock. Iroh 1.6.0 is revision `9432590936f1bb9b7ad6d3933d5584c0da1478fd`, Noq 1.6.0 is `e7ccaf74afc63b29003f48c817cb6ac4260684a9` and Rustls 0.23.46 is `f04804fa13341a9b1dc02b5d1dd8a746f2c4b7fb`.

| Consumer | Effect of the endpoint provider |
| --- | --- |
| Peer QUIC, direct or relayed | Iroh builds both peer TLS configs with the same provider, its raw-key verifiers and TLS 1.3 only. Its QUIC token key also takes an AEAD from the provider. The per-dial transport options and server-config builder expose QUIC parameters. Neither exposes a separate peer key-exchange offer. [Endpoint construction](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/endpoint.rs) · [TLS config](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/tls.rs) · [Server builder](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/endpoint/quic.rs) |
| Public relay TLS | Iroh also passes the provider to the CA-verified TLS client config. The relay client uses that config for its outer HTTPS/WebSocket connection. A classical outer connection can carry hybrid end-to-end QUIC packets. [CA config](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/tls.rs) · [Relay client](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/client.rs) |
| Native DNS and HTTPS/Pkarr | N0 installs the Pkarr publisher, HTTPS resolver and DNS lookup. Both Pkarr builders clone the endpoint's CA TLS config into Reqwest. The system-default DNS resolver receives it for DNS-over-TLS/HTTPS. Ordinary DNS over UDP/TCP performs no TLS key exchange. Discovery results provide routes to a separately authenticated peer. [N0 preset](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/endpoint/presets.rs) · [Pkarr](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/address_lookup/pkarr.rs) · [DNS resolver](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-dns/src/dns.rs) |
| Relay V3 authentication | On native TLS, the client can sign exporter-derived material from the relay connection. If the relay requests a challenge, the V3 Ed25519 signature binds the challenge to the canonical relay URL. The V3 minimum applies to home and remote relays. Relay registration supplies no evidence about the group negotiated by the end-to-end peers. [V3 handshake](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/protos/handshake.rs) · [SEC-006/007 review](25-sec-006-007-transport-remediation.md) |

The upstream preference example explicitly orders the groups. The hybrid-only example removes classical groups endpoint-wide, disables relays and warns about infrastructure compatibility. The candidate follows the first example for the offer, then checks every peer selection. Both N0 and direct-only Minimal receive the explicit provider after the preset is applied. Iroh's supported after-handshake hook can also reject a peer. The candidate checks in the application admission paths so the daemon keeps its allowlist first and the client can report a group-specific error. [Preference example](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/examples/prefer-pq-key-exchange.rs) · [Hybrid-only example](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/examples/pq-only-key-exchange.rs)

## Admission and resumption

1. The shared builder selects non-FIPS AWS-LC and offers X25519MLKEM768, X25519, P-256 and P-384 in that order. A regression inspects the resulting endpoint provider. [Shared configuration and regression](../crates/core/src/network.rs)
2. The client awaits Iroh's authenticated dial for the pinned endpoint ID. A numeric hint changes only routing. The daemon awaits the incoming handshake and compares the authenticated client ID against its allowlist. The shared group checker takes Iroh's completed `Connection` type. Calling `handshake_data()` on that connection reads the live Noq crypto session. The checked downcast to `noq::crypto::rustls::HandshakeData` and exact enum equality with `NamedGroup::X25519MLKEM768` (0x11ec) happen locally. Missing data, another concrete type, an absent group or any other group fails closed. [Iroh connection](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/endpoint/connection.rs) · [Noq live read](https://docs.rs/crate/noq/1.6.0/source/src/connection.rs) · [Noq Rustls adapter](https://docs.rs/crate/noq-proto/1.6.0/source/src/crypto/rustls.rs)
3. Ping, status and submission take a checked client connection. Its private constructor boundary lets the Rust type system distinguish checked connections from raw Iroh handles. Unlock checks status before prompting and opens and checks a fresh submission connection after terminal restoration. A successful result prints the two locally observed group names. The daemon denies an insufficient connection before its one bidi-stream grant, request decoding, backend access or retirement. Initial bidi and uni credit remain zero, application datagram reception is disabled, and all production stream operations use completed handshakes. Existing 32-worker admission, deadlines and transaction ownership apply. ALPN remains `peerunlock/1` and the secret request remains 282 bytes including its length prefix. [Client](../crates/cli/src/network.rs) · [Unlock interaction](../crates/cli/src/main.rs) · [Daemon admission](../crates/daemon/src/network.rs)
4. Iroh caches client tickets per synthetic server name derived from the endpoint ID. Rustls restores the peer identity from the authenticated session on resumption and verifies the new transcript with Finished. Resumption does not repeat the Ed25519 certificate signatures. PeerUnlock still checks the current daemon allowlist on every connection. For peer TLS 1.3 the client offers only PSK with fresh key exchange. It requires the ServerHello key share, completes the actual selected group and mixes that secret into the handshake schedule even with a PSK. If the server selects just the classical component, Rustls records that component. The server matches the chosen group to the actual share and calls `start_and_complete` on full and resumed paths. Its PSK acceptance requires `psk_dhe`. Noq asks Rustls for the completed connection's group name on each call. A cached offer hint only influences which share the client initially generates. TLS 1.2 resumption semantics are inapplicable to Iroh peer QUIC. [Rustls client](https://docs.rs/crate/rustls/0.23.46/source/src/client/tls13.rs) · [ClientHello modes](https://docs.rs/crate/rustls/0.23.46/source/src/client/hs.rs) · [Rustls server](https://docs.rs/crate/rustls/0.23.46/source/src/server/tls13.rs) · [Group accessor](https://docs.rs/crate/rustls/0.23.46/source/src/common_state.rs)
5. Keep resumption. Noq's metadata omits handshake kind, but the live group has the required meaning in both TLS 1.3 paths. The regression proves an accepted resumption with Iroh's test-side `into_0rtt()` and `ZeroRttStatus::Accepted`, reads no early stream and sends no early application data. It checks both IDs and both groups after completion. Iroh's `max_tls_tickets(0)` controls the outgoing peer cache only. It is unnecessary here and would not disable incoming resumption by other clients. Reinspect the group source, resumed key schedule and zero-credit guarantee on transport updates.

## Regression evidence

| Exercise | Observation on x86_64 GNU/Linux |
| --- | --- |
| Direct, synthetic peers | Authenticated Ping/Pong, status and independent fixed-frame submission passed. A fresh and a confirmed resumed connection each reported X25519MLKEM768 on both sides. Missing metadata, a wrong dynamic type, and absent, unknown, X25519 and standalone ML-KEM group values failed the check. [Core tests](../crates/core/src/network.rs) |
| Client downgrade | An actual CLI on a foreground PTY met an X25519-only server with the correct identity. On status rejection the terminal received no prompt or input. A second case used a hybrid status connection, then accepted the submission dial with a classical config on the same listener, identity and ALPN. The terminal was restored, the client reported that the passphrase was not submitted, and the server saw no application stream or retry. [PTY tests](../crates/cli/tests/unlock.rs) |
| Daemon downgrade | A raw X25519-only client in the daemon's allowlist completed authentication and received an empty denial before it could open a stream. The simulated backend retained the same pending request and recorded zero acceptances. Retirement is downstream of the unreachable backend acceptance path. Existing wrong-pin, unauthorized-client, interrupted exchange, single-owner and durable-retirement regressions ran. [Daemon tests](../crates/daemon/src/network/tests.rs) |
| Classical infrastructure | In a disposable copy, enabled the released relay server/test facilities. Both candidate endpoints trusted only the fixture certificate, had **zero direct sockets**, and used a loopback HTTPS relay with a classical-only Ring server config and a V3 floor. The checked client got Pong through the real allowlisting daemon handler, reported the relay path and read X25519MLKEM768 on the peer connection. The server-only Ring feature lives in the temporary fixture. The existing V3-only WebSocket offer test also passed. The public lab runs are recorded below. [Upstream test TLS](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/server/testing.rs) |
| Mutation | In a disposable copy, accepting any known group made the daemon credit assertion and the client's no-application-stream assertion fail. Sharing Cargo artifacts between checkouts initially mixed checked and mutant binaries. The mutation rerun selected the mutant CLI explicitly. Final candidate validation used a fresh, separate target directory. |
| Wrong ALPN | The original client-alert test timed out, including three isolated repeats. With the larger hybrid ClientHello the accepting endpoint returned TLS `no_application_protocol` (120), while the dialer had received no error at 25 s in a diagnostic run. The production connect deadline is 20 s. The regression now requires the exact server-side rejection, prohibits a successful hybrid dial, and retains the exact client-visible alert check for a classical ClientHello. A subsequent valid Ping succeeds. Incompatible ALPN can therefore surface as a timeout. No change to production MTU, timeouts or ALPN. |

## Dependency, packaging and advisory review

The only new direct production declaration is Noq with defaults off and `rustls-aws-lc-rs` enabled in core. Noq publicly re-exports both its Rustls and the concrete handshake type. The two binary crates use Noq directly only in tests. Iroh selects `tls-aws-lc-rs` with defaults off. Each inspected production tree had one Rustls 0.23.46 and one copy each of Iroh and Noq 1.6.0. The lock grew from 367 to 374 packages with no existing version upgrades. Nixpkgs and Crane retain the accepted pins. [Workspace](../Cargo.toml) · [Cargo lock](../Cargo.lock) · [Noq re-exports](https://docs.rs/crate/noq/1.6.0/source/src/lib.rs)

- Added runtime crates are aws-lc-rs 1.19.0 and aws-lc-sys 0.47.0. The latter vendors AWS-LC **5.12.0**, native revision `cd481c207e38f06aeb5766f4a1cdfce10a4c0af8`. Added build crates are cmake 0.1.58, dunce 1.0.5, fs_extra 1.3.0, jobserver 0.1.35 (parallel cc) and pkg-config 0.3.34. Ring 0.17.14 remains in the lock through rustls-webpki's optional dependency. Ring and getrandom 0.2.17 dropped from all inspected production target trees. Target trees include both musl architectures, native x86_64 GNU/Linux and the x86_64/aarch64 Darwin CLI. CLI normal/build package counts including first-party crates were 239 → 244 on x86_64 Linux, 238 → 243 on aarch64 musl, 250 → 255 on x86_64 Darwin and 249 → 254 on aarch64 Darwin.
- The native build uses the target C compiler, assembler and archiver. The sys crate supplies platform source lists, assembly and pregenerated Rust bindings for these targets. The native GNU build linked the version-prefixed static libcrypto using the cc build path, with no CMake executable on PATH. The cmake **crate** is a build dependency. Bindgen/libclang, external Go/Perl source generation and a FIPS module were unnecessary for that build. The prebuilt NASM feature concerns Windows. The supported musl and Darwin paths have source/binding coverage. Actual target compilation, linker behavior and native execution need their own builders. The existing Crane toolchain and per-target compiler settings are used without adding an unconditional build tool. [Pinned build script](https://docs.rs/crate/aws-lc-sys/0.47.0/source/builder/main.rs) · [Native builder](https://docs.rs/crate/aws-lc-sys/0.47.0/source/builder/cc_builder.rs)
- Each optimized GNU executable contained 1,308 defined text/read-only symbols matching the AWS-LC native prefix and zero matching the Ring prefix. Each baseline executable had 112 matching Ring and zero AWS-LC. On Linux the package now inspects each linked executable before stripping, requiring native AWS-LC definitions and rejecting Ring definitions. Post-fixup inspection decodes each installed audit inventory, requires the two non-FIPS AWS-LC runtime crates, rejects aws-lc-fips-sys at runtime and verifies the static ELF architecture, absence of an interpreter, shared dependencies and DWARF. Nix enforces the per-output store-reference allowlist. One shared compilation still supplies two independently installable executables. [Inspection](../tools/inspect-linux-linking.sh) · [Nix outputs](../nix/rust-builds.nix)
- The first maintainer x86_64 musl run reached the inventory predicate, printed `false` and stopped the shared package build. The dependent initrd fixture produced no measurement. Reproduced the failed predicate on **both** local GNU executables built with the pinned cargo-auditable 0.7.7 and decoded with rust-audit-info 0.5.4. Both recorded aws-lc-rs 1.19.0, aws-lc-sys 0.47.0 and ring 0.17.14 at runtime. The sole recorded Ring parent was rustls-webpki 0.103.17. The stable Cargo metadata used by the collector includes that optional edge with webpki features `alloc,aws-lc-rs,std`. The frozen production trees for both musl targets omit Ring and both audited GNU binaries have zero defined Ring symbols. The corrected package gate checks the linked provider separately and preserves the original embedded inventory, including the optional entry. The maintainer subsequently completed the corrected x86_64 musl package and initrd comparison. [Pinned audit collector](https://docs.rs/crate/cargo-auditable/0.7.7/source/src/collect_audit_data.rs) · [webpki feature manifest](https://docs.rs/crate/rustls-webpki/0.103.17/source/Cargo.toml)
- Refreshed `cargo audit` (0.22.2, database `9afcb8773b18`, 1,597 advisories) scanned all 374 locked packages. Zero vulnerability findings and the previously recorded unmaintained chrono 0.4.45 warning, absent from the production trees inspected. Also compared the published upstream advisory lists for AWS-LC, aws-lc-rs, Rustls, webpki, Iroh and Noq against the selected versions. AWS-LC's padded-decryption advisory is fixed by native 5.7.0 and sys 0.45.0 on this line. Rustls 0.23.46 contains the authenticated KX-hint correction. SEC-006/007 retain the reviewed 1.6.0 fixes. These checks are dated 2026-12-03. [AWS-LC](https://github.com/aws/aws-lc/security/advisories) · [Bindings](https://github.com/aws/aws-lc-rs/security/advisories) · [Rustls hint advisory](https://github.com/rustls/rustls/security/advisories/GHSA-w44r-93j7-qv28) · [webpki](https://github.com/rustls/webpki/security/advisories) · [Iroh](https://github.com/n0-computer/iroh/security/advisories) · [Noq](https://github.com/n0-computer/noq/security/advisories) · [RustSec warning](https://rustsec.org/advisories/RUSTSEC-2026-0543.html)
- The bindings declare ISC AND (Apache-2.0 OR ISC). Redistribution must also account for the bundled AWS-LC code and its composite license, including Apache, ISC, MIT and BSD terms, notices and attributions for the applicable upstream code and assembly. Retain the sys crate LICENSE, native revision and linked inventory alongside the existing musl, Rust and trust-root obligations. Cargo-auditable identifies crates, while the sys crate's manifest identifies the vendored native revision. [Binding license](https://docs.rs/crate/aws-lc-rs/1.19.0/source/LICENSE) · [Native component licenses](https://docs.rs/crate/aws-lc-sys/0.47.0/source/LICENSE)

## Matched measurements

These are local **optimized GNU/Linux** executables built with the same Cargo 1.99.0, rustc 1.99.1 and release settings. A disposable caller used the normal client connection and Ping functions against a separate, unprivileged production daemon with a synthetic allowlist, direct loopback and an unconfigured backend. Two runs per build in baseline/candidate/candidate/baseline order used two runtime threads per process. Each run timed 31 fresh-client-endpoint dials to one running daemon, excluding endpoint construction and the subsequent Pong. It then held 32 authorized Pongs concurrently, following the existing saturation fixture. The extra dial was refused. RSS samples are for the daemon process alone.

| Measurement | Accepted Ring | Hybrid candidate |
| --- | ---: | ---: |
| CLI executable bytes | 18,191,632 | 20,471,040 (+2,279,408) |
| Daemon executable bytes | 18,115,968 | 20,386,224 (+2,270,256) |
| Full dial median, µs, runs 1 / 2 | 812 / 727 | 1,061 / 1,336 |
| Full dial maximum, µs, runs 1 / 2 | 1,308 / 1,302 | 66,024 / 60,789 |
| Daemon RSS at bind, KiB | 12,704 / 13,152 | 13,084 / 13,312 |
| Daemon RSS after sequential Pongs, KiB | 17,268 / 17,572 | 19,032 / 19,048 |
| Daemon RSS with 32 workers held, KiB | 19,236 / 19,840 | 21,412 / 21,244 |
| Daemon user + system CPU ticks added during the 32 exchanges (100 ticks/s) | 2 / 3 | 3 / 4 |
| Wall time to 32 Pongs, ms | 1,013 / 1,006 | 38 / 38 |

The small loopback samples include transport scheduling and occasional long dials. The variation, especially the baseline batch duration, precludes attributing a batch speedup to the candidate. The matched release builds reused compiled dependencies. A separate first build of the candidate workspace into an empty Cargo target took 1 min 43 s with cached registry sources, including the unoptimized all-target tests. The maintainer’s x86_64 Linux comparison completed the installed static package checks and produced the following compressed initrd sizes.

| Build | Enabled (bytes) | Disabled (bytes) | PeerUnlock contribution (bytes) |
| --- | ---: | ---: | ---: |
| Accepted Ring | 39,172,499 | 32,674,891 | 6,497,608 |
| Hybrid candidate | 39,954,598 | 32,674,891 | 7,279,707 |

The disabled images had the same byte count. The candidate added **782,099 bytes (0.746 MiB)** over Ring, a **12.04%** increase in PeerUnlock’s compressed contribution and a **2.00%** increase in the complete enabled image. The supplied summary contains the initrd sizes only. Initial static build time, installed executable and recursive closure sizes and native Darwin results remain to be recorded.

The hybrid share carries 1,216 client bytes and 1,120 server bytes, versus 32 each for X25519, before TLS/QUIC overhead and the additional classical offer. This increases Initial flight size and introduces native key generation, encapsulation and decapsulation before the daemon can authorize an application request. The 32-worker cap limits application concurrency. Packet processing, transport queues and endpoint maps have other lifetimes. Neither the ordinary peaks nor the authorized saturation measurements bound a hostile workload. SEC-002's residual availability risk persists. Require numerical ordinary headroom, zero OOM/limit events, zero service swap and functioning independent console recovery under the existing 64 MiB ceiling and rate-limited abnormal restart. [Rustls share lengths](https://docs.rs/crate/rustls/0.23.46/source/src/crypto/aws_lc_rs/pq/mod.rs) · [SEC-002 disposition and pressure fixtures](10-sec-002-containment.md)

## Original maintainer public-discovery boots

The maintainer reported successful unlocks on both the unrestricted and relay-configured labs. The client addressed each enrolled server by alias without an address hint. On **each boot**, the unlock command verified X25519MLKEM768 from the authenticated status connection and independently from the submission connection. Both clients observed the target unlocked and reported that which attempt unlocked it was unknown.

The standalone status command reported a relay path on both boots. The unrestricted submission path was unmeasured. On the restricted boot, the journal showed filter installation complete at 1.750 s, before the daemon started at 1.956 s. The daemon stopped at 72.259 s and the filter unit stopped at 72.262 s. The installed nftables `inet` input and output chains blocked non-loopback peer UDP on both address families throughout the exchange. The only external UDP exceptions were the lab’s IPv4 DHCP and DNS traffic. The post-boot table retained those rules and counted 205 outbound datagrams dropped (131,060 bytes) and zero inbound drops. With direct QUIC blocked throughout the verified hybrid exchange, the submission used the relay.

On the relay guest, the root mount was writable ext4 on the active LUKS2 cryptroot mapping, and the separate LUKS2 cryptswap mapping appeared in the active swap list. The guest reached multi-user.target and its encrypted-root marker matched the authenticated relay-lab server ID. The 64-byte history recorded one retirement. The initrd service was inactive. The checks found no daemon process, UDP socket on the listening port or daemon-owned TCP socket. The maintainer confirmed that both backing LUKS UUIDs matched the relay lab manifest, completing that boot’s guest verification. The original unrestricted boot lacked a post-boot guest receipt. [Lab verification](../docs/LAB.md)

| Candidate boot | Service cgroup peak at stop (bytes) | Headroom under 64 MiB (bytes) | Sampled peak daemon RSS (KiB) | Samples |
| --- | ---: | ---: | ---: | ---: |
| Unrestricted | 3,424,256 | 63,684,608 | 14,708 | 173 |
| Relay-configured | 3,473,408 | 63,635,456 | 14,488 | 598 |

Both ordinary resource policy checks passed on Linux 6.18.65 with systemd 262.2, cgroup v2 and two vCPUs. Each daemon exited successfully with zero restarts, zero service swap allowance and zero final memory-limit or OOM events. The observer reported no evidence gaps, with a median sampling interval of 120 ms and a longest interval of 140 ms on each boot. The minimum headroom for this original pair of public-network boots was 60.69 MiB.

## Additional maintainer boots of the installed unrestricted guest

The host manifest recorded `relayOnly=false` and source revision `8515ae57f584f9bc2955b01ccc6b46fd4d19f0e9`. On both boots, the LUKS UUIDs of the root and swap backing partitions matched the manifest.

- **Unrestricted remote boot.** The client saw authenticated pending status. The unlock command independently verified X25519MLKEM768 on its status and submission connections and exited 0. It reported the target observed unlocked, with the causal attempt unknown. A separate status command sampled a relay path. The submission route was unmeasured. The guest reached `multi-user.target` with writable ext4 on the expected LUKS2 cryptroot mapping, active encrypted cryptswap and a root marker matching the authenticated server. The 64-byte history recorded one retirement.
- **Disconnected console recovery.** The maintainer booted the same guest offline and unlocked it at the local console. It reached `multi-user.target` with the same writable encrypted root, active encrypted swap and matching marker. The 8-byte history recorded zero remote retirements.

After each boot the service was inactive, and the process and socket checks found no remaining daemon or PeerUnlock-owned socket. Both resource-policy checks exited 0. Each boot had zero restarts, zero service swap allowance, zero final memory-limit or OOM events and no reported evidence gaps.

| Additional boot | Service cgroup peak at stop (bytes) | Headroom under 64 MiB (bytes) | Sampled peak daemon RSS (KiB) | Samples |
| --- | ---: | ---: | ---: | ---: |
| Unrestricted remote | 3,330,048 | 63,778,816 | 14,580 | 276 |
| Disconnected console | 4,681,728 | 62,427,136 | 12,580 | 149 |

**Executable provenance for these boots.** On both boots the maintainer measured the same SHA-256 for the installed stage-2 `peerunlockd` executable, `2174c89f42280a12da35f3aa48cea87c5acbf578248628f74626a90cb4b52e0f`. The running initrd process had no separate hash measurement.

The remote client wrapper used `nix run .#peerunlock`. After that run the maintainer resolved the static x86_64 Linux CLI from a clean checkout at `54d0ab9b9dc6fcd2b9b9a02055d80b8802da0d82` and measured SHA-256 `b6388ea1a299477c1553ecd4d71a277c1974dd203ffdbe33eca00374284bf067`. This post-run receipt cannot independently establish that the checkout and flake inputs were unchanged since invocation.

## Maintainer experiment procedure

**Installed comparison on native Linux.** From the candidate working tree, use the existing flake at both revisions. Keep the same builder, architecture and lock, record cache substitutions and elapsed times, and distinguish an initial dependency compilation from a restored Crane archive. Save the candidate diff digest with the two executable hashes. The prior checkout gets its own Ring-aware inspection script.

Run the comparison from Fish. It stops at the first failure and prints the directory containing any partial results. After both builds finish it prints one table with the Ring and candidate initrd measurements and their difference, then the path to the saved `initrd-comparison.txt`. The same directory retains both fixture outputs, decoded inventories, executable hashes and the candidate diff digest. [Comparison script](../tools/compare-hybrid-builds.sh)

```fish
bash tools/compare-hybrid-builds.sh
```

The last column gives the size of enabling PeerUnlock on each checkout. Its final row gives the change in that contribution in bytes. Each installed executable must pass its own static, architecture, DWARF and inventory checks, with zero external runtime store references. For initial build requirements inspect `nix derivation show .#peerunlock` and `nix log .#peerunlock`, plus `nix log .#peerunlock.cargoArtifacts` for the dependency-only compile. Record the target compiler, assembler, build tools, substitution state and any native build failure. The executable and package checks are independently invokable with `nix build -L --no-link .#peerunlock` and `nix build -L --no-link .#peerunlockd`.

**Focused qualification passed on the locked Linux baseline.** The maintainer reported success for all four commands below. Linux quick includes both static packages, formatting, Clippy, workspace tests, the qualification driver checks and encrypted-root smoke. The individual workspace and smoke commands select checks already included in quick. The separate two-guest connectivity check exercised authenticated direct Ping/Pong and status, wrong-server identity rejection, and denial of unauthorized and revoked clients. [Quick selection](../nix/tools/qualify.sh) · [Connectivity fixture](../nix/tests/connectivity.nix)

The smoke fixture exercised two boots of disposable encrypted volumes. A direct remote unlock reached a writable encrypted root and active encrypted swap with one retirement. The second boot reached the same state through console recovery with the network disconnected and zero new retirements. [Smoke fixture](../nix/tests/smoke.py)

```fish
nix run .#qualify -- quick
nix run .#qualify -- check connectivity locked-unstable
nix run .#qualify -- check workspace-tests locked-unstable
nix run .#qualify -- check smoke locked-unstable
```

**Public discovery, relay-only and resources.** Use fresh disposable measurement labs on the x86_64 KVM host, using the candidate source for the lab installer as well as for the client. Establish the laptop's lab-only `pu` function and identity, and independently verify each public ID as in the lab instructions. On the host set `client_id` to that verified public client ID. Installation and boots are interactive. An optional matched Ring comparison uses separate baseline state directories for the ordinary cgroup and RSS measurements. [Lab enrollment, network controls and guest verification](../docs/LAB.md) · [Resource observer](../nix/tests/resource-summary.py)

```fish
mkdir -p -m 700 "$HOME/.local/state/peerunlock"
set lab_parent (mktemp -d "$HOME/.local/state/peerunlock/hybrid-XXXXXXXX")
set ordinary "$lab_parent/ordinary"
set relay "$lab_parent/relay"
nix run .#lab -- --state "$ordinary" create --measure-resources --authorized-peer "$client_id"
nix run .#lab -- --state "$relay" create --relay-only --measure-resources --authorized-peer "$client_id"
nix run .#lab -- --state "$ordinary" start
# After the unrestricted run and guest poweroff
nix run .#lab -- --state "$relay" start
nix run .#lab -- --state "$relay" status --network
```

On the separate client, after pairing the two verified server IDs to the indicated aliases, perform each group of commands during its corresponding boot, without address hints.

```fish
pu ping hybrid-lab
pu status hybrid-lab
pu unlock hybrid-lab

pu ping hybrid-relay
pu status hybrid-relay
pu unlock hybrid-relay
```

Require the actual unlock receipt `Verified peer key exchange for status (X25519MLKEM768) and submission (X25519MLKEM768).` on **both candidate boots**. It reports the two per-connection metadata reads. Also require pending status, a valid unlock result and independent root/swap and stage-2 verification. For the restricted boot retain the relay path, effective dual-stack UDP filter and counters, and journal ordering through daemon stop. A standalone status path describes only that sampled connection. Preserve group names, binary hashes, sanitized outcomes and measurements. Keep identities, prompts, session keys and payloads out of published evidence.

In the guest after each remote boot run `lab-resource-summary --check-policy` and retain the service stop peak, sampled `rss_kib`, headroom, event counters, sampling gaps and policy result from that boot. Repeat a disconnected console-only boot. For the optional matched installed direct measurements, run the existing command from each checkout in turn with native KVM and a disk-backed temporary directory. For the deterministic worker saturation/recovery behavior use the existing test below. Record authenticated sample sizes and conditions alongside any resource data. [Qualification infrastructure](../CONTRIBUTING.md#collect-initrd-resource-evidence)

```fish
nix run .#qualify -- measure locked-unstable
cargo test --locked -p peerunlockd --bin peerunlockd full_worker_pool_refuses_connections_then_recovers
```

## Local implementation validation

On GNU/Linux, `cargo fmt --all -- --check`, `cargo build --locked --workspace --all-targets`, `cargo test --locked --workspace`, `cargo clippy --locked --workspace --all-targets -- -D warnings` and `git diff --check` passed. The workspace ran 78 distinct unit/integration tests and four compile-fail doctests. The full/resumed metadata, client PTY downgrade and daemon credit regressions each passed ten additional runs in the isolated candidate target. Unprivileged Python fixtures passed 14/14 provisioning, 14/14 lab, 7/8 resource evidence (socket-queue test skipped without ss) and 15/16 qualification driver (archive test skipped without cpio). Cargo audit and target-tree results are above. Nix, privileged VMs, public discovery, public relays, physical systems and encrypted devices were outside this run.

The packaging correction was checked on the two audited GNU executables before stripping. The native-symbol check accepted both and rejected a Ring-only baseline binary and a candidate fixture carrying an additional Ring definition. The installed inspection accepted both real audit payloads on synthetic static ELF files, including fully stripped copies. It rejected missing or corrupt inventories, each missing runtime AWS-LC crate, a runtime FIPS entry and a dynamically linked ELF. The documented command ran under Fish 4.2.1 with offline Nix command fixtures. Both completed measurements and the correct difference appeared together at the end and matched the saved file. A failed package or fixture stopped before reading its counts. Missing or malformed counts also stopped the comparison. The maintainer’s completed x86_64 musl comparison is recorded above.

## Experiment closure

The hybrid experiment is closed. The maintainer accepts the wrong-ALPN diagnostic for this decision. The server rejects the incompatible protocol, but the client can report a timeout. The installed boots support retaining the current resource controls for ordinary operation. SEC-002’s residual availability risk under hostile load still applies. A matched installed Ring resource comparison remains optional.

Final comprehensive qualification, qualification against published NixOS 26.11, native aarch64 Linux/musl qualification, native Darwin packaging and applicable macOS operation remain open. Physical deployment of the hybrid build and release preparation are separate work. Release preparation includes the bundled AWS-LC native licensing, notices and attribution described above.
