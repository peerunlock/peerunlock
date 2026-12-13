# PeerUnlock: direction and roadmap

## What we want to build

An encrypted server should be easy to unlock remotely without having to weaken
its encryption or maintain a separate remote-access infrastructure.

PeerUnlock lets an administrator explicitly unlock a remote machine using a
trusted client, even when the machine has not yet finished booting. The client
and server establish an authenticated, encrypted connection, directly where
possible or through a relay when necessary. Disk unlocking secrets remain under
the administrator's control rather than being stored on a remote key server.

The first use case is simple: a home server reboots while its administrator is
away. From a laptop or phone on another network, the administrator can connect, enter
its LUKS passphrase and let it finish booting.

## Current priorities

**PeerUnlock v0.1.3 is in preparation.** The native release includes joinable
client shutdown and Iroh and Noq 1.7.0. Review 53 will cover Android adoption,
including handling failed shutdown and testing on devices.
[Release notes](docs/releases/v0.1.3.md) · [Review 52](review/52-v0.1.3-release.md)

**PeerUnlock Android v0.1.0 is released.** The maintainer installed the
production-signed APK on their primary phone, enrolled two physical NixOS
servers and unlocked both. The app uses the shared PeerUnlock v0.1.2 client.
[Android release](https://github.com/peerunlock/peerunlock-android/releases/tag/v0.1.0) · [PeerUnlock v0.1.2 release](https://github.com/peerunlock/peerunlock/releases/tag/v0.1.2)

**Review 40 is accepted.** The maintainer’s mobile archive build and root
flake checks passed. On a physical Android device the application completed
authenticated status and remote LUKS unlocking over Wi-Fi and cellular
against the lab. [Shared client and binding](review/40-mobile-client-library.md)

**Review 37 is closed.** The official distribution flake is the recommended
Nix interface for published releases. The maintainer migrated an existing
NixOS client and physical server to the distribution flake and confirmed
normal operation after both remote unlock and independent console unlock.
[Installation](README.md#install-with-nix) · [Review 37 closure](review/37-binary-distribution.md#final-closure)

**Review 38 is closed.** The maintainer qualified optional TPM2 + PCR 7 runtime credentials for the PeerUnlock identity and Wi-Fi configuration on NixOS 26.11 with Limine Secure Boot. Repeated remote LUKS unlocks and independent console unlocking succeeded. The same encrypted blobs worked across multiple signed generation updates without resealing. [Deployment guide](docs/NIXOS.md#tpm-backed-runtime-credentials-on-limine) · [Hardware evidence and limits](review/38-tpm-runtime-credentials.md#maintainer-confirmed-deployment)

**Review 39 is closed.** The maintainer confirmed ntfy delivery from the initrd on two physical NixOS servers. One used a TPM-encrypted notification credential. The second used stock systemd-boot and an ordinary initrd secret that curl read directly. [NixOS recipes](docs/NIXOS.md#optional-ntfy-boot-notification) · [Confirmed results](review/39-boot-notifications.md#maintainer-confirmed-results)

The following priorities guide development across future releases. The
[design principles](docs/PRINCIPLES.md) apply to all of them.

- **Build and security maintenance.** Retain locked `nixos-unstable` for
  reproducible development, native builds and qualification. Refresh the lock
  deliberately to adopt toolchain or security updates. Track the cryptsetup
  correction through publication on both unstable and NixOS 26.11.
  [Baseline procedure](CONTRIBUTING.md#qualify-a-nixpkgs-baseline)
- **Host compatibility.** Qualify published NixOS 26.11 independently against
  the supported systemd password request, LUKS2 target, kernel interfaces and
  early-boot configuration. Record the versions and configurations exercised.
  [Server contract](docs/SYSTEMD.md#host-compatibility)
- **Physical deployment.** Broaden physical hardware coverage beyond the
  two deployed servers and verify remote unlock and independent console recovery
  on each supported configuration.
- **Generic Linux servers.** Investigate Linux Mint's initramfs, installation and
  identity provisioning. Use remote unlock and independent console recovery
  to establish which parts of the NixOS host contract carry over.
- **Mobile clients.** Maintain the authenticated unlock transaction shared by the
  CLI and the official Android client. This repository supplies the native libraries and
  Kotlin bindings. The Android application owns storage, enrollment, UI and
  device qualification. iOS remains future work.
  [Client library and archive](review/40-mobile-client-library.md)

## MVP

v0.1.0 delivered the Rust CLI and Linux daemon, Iroh connectivity and LUKS
unlocking in a systemd-based NixOS initrd. The milestones below record the
qualification evidence and its limits.

### 1. Authenticated connectivity

- [x] Generate and persist client and server identities.
- [x] Pin verified server public IDs under local names and manage enrollment offline.
- [x] Establish an Iroh connection and enforce the server-side client allowlist.
- [x] Exchange a minimal ping/pong request without root privileges.
- [x] Exercise identity persistence, alias and explicit-ID dialing, unauthorized
      peers, wrong pins, direct loopback and worker saturation/recovery in Cargo.
- [x] Add a Linux NixOS package check for two guests on an isolated direct link.
- [x] Qualify both package builds and the two-VM connectivity test through
      the maintainer's Linux flake check.
- [x] Demonstrate direct public connectivity and controlled relay operation. The physical
      cellular status exchange sampled direct, and a relay-only fixture returned an
      authenticated Pong. A separate direct public Pong remains unmeasured.
      [Physical exchange](review/23-physical-deployment.md#delayed-unlock-from-an-independent-cellular-connection) · [Relay fixture](review/25-sec-006-007-transport-remediation.md#local-evidence)

### 2. Unlock protocol and local integration

- [x] Implement authenticated status queries with bounded CBOR frames and
      per-server errors. Exercise request lifetimes with a test backend.
- [x] The maintainer reported that `nix flake check` passed for Milestone 2.1.
      On Linux this gate covers both packages and the extended two-guest
      status and revocation test.
- [x] Connect status to a configured Linux systemd password request.
- [x] Implement bounded request-bound submission and typed results. Exercise
      serialized attempts, interruption and controlled observation results on loopback.
- [x] Accept an interactive passphrase without logging, persisting or passing it
      through arguments or environment variables.
- [x] The maintainer reported that `nix flake check` passed for Milestone 2.2
      with fixed-size unlock frames. See the [submission review](review/02-secure-passphrase-transmission.md).
- [x] Implement single-target systemd handoff and verification of the configured LUKS2 mapping.
- [x] Qualify runtime disk unlocking and systemd shared-password reuse in the two [VM checks](review/03-local-unlocking.md).
- [x] Verify incorrect-passphrase renewal, stale-request rejection and a local console unlock during a pending client interaction in an isolated VM.
- [x] Qualify the extended runtime VM cases for cryptsetup service failure, expired observation and network loss.

### 3. Early-boot integration

- [x] Provide an opt-in NixOS module for one existing initrd LUKS2 target, explicit authorization and an externally provisioned server identity.
- [x] Define optional device/network startup, fail-closed credential loading, pre-switch-root shutdown and a module/image qualification check. See the [integration review](review/04-initrd-integration.md).
- [x] Qualify the initrd module and image check, package builds and runtime VM regressions with the pinned Linux flake.
- [x] Test successful and unsuccessful encrypted-root boots, local recovery and single-entry root/swap passphrase reuse through systemd in the [installed encrypted NixOS VM check](review/05-encrypted-boot.md).

### 4. First experimental release

The first experimental release shipped within the platform limits recorded in
[review 28](review/28-qualification-closure.md). Its published tag, archives
and recovery receipt are recorded in [review 33](review/33-release-preparation.md).

- [x] **Milestone 4.1.** Qualify production discovery and relay-backed encrypted
      boot across networks. The maintainer completed LAN and cellular remote
      unlocks and independent console recovery on both installed lab guests.
      [Production-network qualification](review/06-production-network.md)
- [x] **Milestone 4.2.** Complete the project-wide adversarial security review,
      including the protocol and threat model against the implementation.
      [Historical findings](review/07-security-review.md)
- [x] **SEC-001 closed.** The maintainer qualified the corrected installation-time
      identity provisioning path with stock systemd-boot at `f8bc409`.
      [SEC-001 qualification](review/08-sec-001-provisioning.md)
- [x] **SEC-002 Stage B qualified** at `11c1627be55b206bbff86219431560ca8d02b61d`.
      The maintainer's root `nix flake check -L` verified the 64 MiB service ceiling,
      abnormal restart and independent local recovery on both installed profiles.
      Four production-network boots passed with the exported policy. Their highest
      service peak was 6.63 MiB. [Stage B qualification](review/10-sec-002-containment.md#stage-b-qualification-results)
- [x] **SEC-002 mitigated for experimental v0.1.0.** The maintainer accepted the
      residual risk of targeted denial of remote unlocking, clearing the release
      block. Track the Iroh address-map defect upstream.
      Retain production containment and abnormal-failure restart after correction.
      [Containment disposition](review/10-sec-002-containment.md)
- [x] **SEC-003 risk accepted for experimental v0.1.0.** Retain DNS and HTTPS/Pkarr
      discovery. The separate client availability risk is non-blocking and upstream
      correction is deferred. [Discovery disposition](review/10-sec-002-containment.md#upstream-and-sec-003)
- [x] **SEC-004 and SEC-005 closed.** The maintainer accepted the unlock rejection
      and terminal binding corrections after source review of
      `a8782f5802d4560fbac4c8065b7b8849fa6a76bf`. The previously reported
      root `nix flake check` passed and satisfies locked-baseline qualification
      for this remediation. [Remediation and qualification](review/11-sec-004-005-remediation.md)
- [x] Qualified the A4.2 direct-boot smoke and quick workflow on x86_64-linux.
      Quick passed both smoke boots in an overall 86.28 s wall time.
      The subsequent comprehensive `nix flake check -L` passed in 43.68 s.
      [A4.2 qualification](review/16-quick-qualification.md)
- [x] **Simplification Stage B accepted** after independent source review of
      `09f5eccdcd3369e0a6f4ea5206cd191e8e18f6de`. The maintainer qualified
      the implementation working tree before commit. All 14 applicable checks
      passed on locked x86_64 Linux in 548 seconds. Quick remains the ordinary
      development gate. [Stage B qualification](review/18-concurrency-and-protocol.md#maintainer-qualification-and-timing)
- [x] **Simplification Stage C accepted** after independent source review of
      `697f7171735a42693c4fac66e6a42c26d79b2e8b`. The maintainer qualified
      the implementation working tree before commit. The locked x86_64 Linux
      `nix flake check -L` passed all 14 applicable checks in 798.24 seconds.
      Both smoke boots passed. Manual unlock through verified boot took 29.514
      seconds less than in Stage B. Simplification also uncovered and corrected
      a cancellation-related passphrase exposure as additional SEC-005 hardening.
      [Stage C qualification](review/19-terminal-and-simulator.md#smoke-fixture-and-maintainer-qualification)
- [x] **Simplification Stage D accepted** after independent review of
      `cbd49e18bad916becfa5fea61e9cdf22efc3adbc`. The maintainer's
      comprehensive gate passed with the static musl defaults on locked
      x86_64 Linux in 555.38 seconds. [D6 qualification](review/20-static-linux-linking.md#d6-maintainer-qualification)
- [x] **Simplification milestone complete.** Stage E records the final
      inventory, accepted changes, macOS CI remediation and qualification
      limits. [Closure assessment](review/21-simplification-closure.md)
- [x] **Configurable UDP listeners and offline direct connectivity complete.** The default port is 61212.
      Keep N0 for ordinary internet access and select Minimal with `directOnly`. Defer mDNS and supplemental address hints
      until an actual user requirement justifies them. [Implementation record](review/22-network-listeners.md)
- [x] The locked x86_64-linux comprehensive gate passed after the listener bind-order correction.
      [Qualification record](review/22-network-listeners.md#evidence-and-acceptance)
- [x] The maintainer unlocked freshly installed labs over the public network without explicit
      address hints on both the unrestricted and relay-only boots. [Acceptance record](review/22-network-listeners.md#milestone-closure)
- [x] **Initial physical deployment complete.** The maintainer unlocked the physical
      test server remotely on NixOS 26.05 and independently at the local console
      with wireless networking disabled. This deployment is separate from
      the formal release gates. [Physical qualification record](review/23-physical-deployment.md)
- [x] **Final security and regression assessment complete.** The transport remediation
      closed SEC-006 and SEC-007 at `c397c2158e061ec848907b3f4371d2ecb5ee9774`.
      Independent source review, the locked x86_64 Linux comprehensive gate,
      installed binary inventories, hosted Ubuntu and macOS CI, and unrestricted
      and enforced relay-only public-network unlocks confirmed the corrected transport.
      No unresolved finding from the assessment blocks v0.1.0.
      [Final dispositions](review/24-final-security-assessment.md#final-disposition) · [Qualification evidence](review/25-sec-006-007-transport-remediation.md)
- [x] **Physical deployment migrated to the SEC-006/007 transport fixes.** The maintainer
      confirmed interactive remote unlocking and independent console LUKS unlocking
      with guest wireless disabled. [Migration record](review/23-physical-deployment.md#migration-to-the-corrected-transport)
- [x] **Hybrid experiment closed and adoption complete for experimental v0.1.0.**
      Direct and relayed peer connections require `X25519MLKEM768`. The maintainer
      verified hybrid status and submission on installed lab guests, including
      an enforced relay path, and independently verified offline console recovery.
      [Decision and qualification limits](review/26-hybrid-key-establishment.md)
- [x] Retain the locked `nixos-unstable` baseline, Iroh's canonical lowercase
      hexadecimal public IDs and the first-party NixOS module in this repository.
      [Baseline policy](CONTRIBUTING.md#qualify-a-nixpkgs-baseline) · [Public identities](docs/IDENTITIES.md) · [Integration scope](#platform-scope)
- [x] The maintainer confirmed comprehensive x86_64 Linux qualification on
      locked unstable and published NixOS 26.11. The exact run receipts are outstanding.
      [Baseline record](review/05-encrypted-boot.md#nixpkgs-baselines)
- [x] The maintainer migrated the physical server to the adopted hybrid build
      and confirmed remote and local unlocking. [Physical record](review/23-physical-deployment.md#migration-to-hybrid-transport)
- [x] Build and test all five candidate executables natively and run the downloaded
      archives on three fresh hosts. The maintainer exercised the standalone Apple
      Silicon CLI against the physical hybrid server with two authorized clients.
      ARM64 Linux encrypted boot and physical deployment remain accepted limits.
      [Qualification matrix](review/28-qualification-closure.md#platform-qualification-matrix)
- [x] Complete the dependency, advisory and licensing assessment. Ship
      platform-specific notices and retain the component inventories with the
      build evidence. [Assessment](review/31-final-security-dependency-licensing.md)
- [x] Publish installation, pairing, revocation and recovery guides, experimental
      limits and the matching-release policy. [User guides](docs/guides/README.md) · [Release notes](docs/releases/v0.1.0.md)
- [x] Qualify the release artifacts on the three native platforms. After
      manual recovery of the verified draft, confirm the public release ID,
      asset identities, sorted manifest and all five archive downloads.
      [Publication and recovery](review/33-release-preparation.md#final-publication-and-manual-recovery)

## Platform scope

The Iroh transport and Linux/systemd unlock backend are independent of
distribution-specific boot integration. Keeping the first-party NixOS module
in the PeerUnlock repository lets a backend change and its initrd integration
land together, share qualification and ship in the same release. The
distribution repository packages the published binaries and imports the
module from the matching application release. [Distribution repository](https://github.com/peerunlock/peerunlock-nixos)

| Platform | Priority |
| --- | --- |
| NixOS (systemd initrd) | Initial server target |
| Linux CLI and daemon | Both static musl programs qualified natively on x86_64 and aarch64. ARM64 Linux encrypted boot and physical-server qualification remain outstanding. |
| Apple Silicon macOS CLI | Standalone native CLI qualified on hosted Apple Silicon and a physical Apple Silicon laptop. Intel macOS is outside scope. |
| Windows CLI | Future work |
| Android via Termux | Possible best-effort use case |
| Native Android client | Native libraries target API 28 on arm64-v8a and x86_64. Check the app release for its Android requirements. The production-signed v0.1.0 APK unlocked two physical servers. |
| Native iOS client | Future work |
| Other Linux initramfs integrations | Future work |

Termux compatibility is not an MVP requirement. Keep shared code portable where
practical, but do not let additional platforms complicate the existing clients.

## Beyond the MVP

### Client architecture and applications

- Maintain the shared Rust client library and the separate UniFFI binding for
  Kotlin. The Android repository owns application packaging and device testing.
- Keep cancellation of individual Status calls independent of session
  retirement. Defer progressive retries, adaptive polling, further discovery
  latency optimization and native phase reporting indefinitely unless actual
  use demonstrates a need. [Latency investigation](review/51-connection-latency.md)
- Explore optional secure passphrase storage on Android with user authentication
  and explicit approval for each unlock. The released app uses manual entry.
- Add QR-based enrollment with independent verification of the server identity.
- Explore Android notification integration. An alert must leave the decision
  to unlock with the operator.
- Investigate Swift bindings for iOS. Mobile apps should use OS-protected
  client identity storage and require explicit user authorization for each
  unlock.
- Broaden macOS and Windows client support. Termux remains a possible
  best-effort environment. Consider a Go client only if there is actual demand
  and a suitable way to interoperate with Iroh.

### Terminal usability improvements

Backspace and DEL currently remove one byte each. Possible improvements include the following.

- Keep passphrase entry silent by default. Offer asterisks and visible deletion
  feedback as an opt-in. Seeing a mark appear or disappear confirms that the
  prompt received the keystroke, but someone watching or recording the terminal
  can infer passphrase length, typing cadence and corrections.
- Add Ctrl+U to clear the entire entry. Explore UTF-8-aware editing while
  preserving arbitrary passphrase bytes, including invalid UTF-8, without
  normalization or replacement.

Keep all feedback on the verified foreground terminal. Verify echo suppression
before prompting, zeroize secret buffers including deleted or cleared bytes,
and flush pending input while echo is still off, including on cancellation.
Restore and verify the saved terminal settings before submission. Preserve the
existing failure and cancellation behavior. [Terminal security guarantees](docs/THREAT-MODEL.md)

### Deployment hardening

Review 36 closed with recommendation B. Managed `identityFile` provisioning
remains supported with the stock NixOS systemd-boot installer and all SEC-001
protections. Managed Limine and Lanzaboote provisioning is deferred. Both
identity source interfaces retain their existing assertions. PeerUnlock will
not maintain a private installer, installer fork or Nixpkgs backport.
[SEC-001 qualification](review/08-sec-001-provisioning.md) · [Identity provisioning](docs/NIXOS.md#provision-and-enroll)

Review 38 used standard systemd credential loading with `runtimeIdentityFile`.
Managed systemd-boot provisioning remains available without a TPM or Secure
Boot. For stronger protection, future work can bind release to a specific
signed systemd-stub Unified Kernel Image (UKI) and authorize only its initrd
phase with a signed PCR 11 policy. This would narrow which images and boot
phases can recover the credential. A future UKI deployment would also need a
way to sign updates and handle rollback while preserving console recovery.
[Policy comparison](review/38-tpm-runtime-credentials.md#signed-ukis-and-the-upstream-decision)

**Upstream monitoring priorities**

- Nixpkgs corrections to the Limine Rust installer, especially provisioning
  failure handling and recovery. [Rust installer](https://github.com/NixOS/nixpkgs/pull/589509)
- Lanzaboote's credential provisioning policy and its handling of rotation
  across reinstalls. [Policy discussion](https://github.com/nix-community/lanzaboote/issues/590) · [Rotation report](https://github.com/nix-community/lanzaboote/issues/644)
- Native NixOS end-to-end boot security. [Nixpkgs tracking issue #549372](https://github.com/NixOS/nixpkgs/issues/549372)
- Upstream support for authorizing image measurements across updates and
  restricting credential release by boot phase. [Review 38 upstream assessment](review/38-tpm-runtime-credentials.md#signed-ukis-and-the-upstream-decision)

Remote attestation is a separate, longer-term research question about how a
client could verify evidence of hardware identity and boot state.

### Platform and storage integration

- Explore generic Linux daemon deployment and initramfs integrations beyond
  NixOS, beginning with the Linux Mint investigation. Debian and Ubuntu
  remain possible future targets.
  Future distribution VM fixtures should extend the existing qualification
  infrastructure and reuse common acceptance requirements where practical.
  Each fixture should exercise the distribution's own boot integration and
  systemd/cryptsetup behavior, verify remote unlock and independent console
  recovery, and confirm the initrd daemon is gone after switch-root.
- Investigate multiple independently unlocked encrypted volumes. Today
  PeerUnlock targets one volume, and systemd can reuse its passphrase for
  encrypted root and swap. Consider other storage backends only for concrete
  requirements. [Root and swap qualification](review/05-encrypted-boot.md)

### Connectivity and operations

- Explore optional authenticated post-boot presence and boot completion
  reporting. The initrd unlock result describes the configured disk target.
- Consider user-configurable or self-hosted discovery and relay services.
  Consider independent controls for public discovery and relay connectivity
  if direct-only mode proves insufficient.
- Defer supplemental address hints until needed. They should retain ordinary
  discovery as a fallback. Persistent per-enrollment networking preferences
  are another possible extension.
- Consider interface-specific binding or additional listeners per address
  family only for a demonstrated need. Revisit alternative transports only
  if Iroh no longer meets a demonstrated requirement.

### Deferred local discovery (mDNS)

mDNS could find local endpoints without public internet access. Predictable UDP
listeners and explicitly addressed direct connections already cover the
essential offline and routed-network cases. For v0.1.0, that convenience does
not justify additional dependencies, multicast exposure of endpoint information,
or the need to manage discovery state and handle multicast unavailability.

If a concrete need emerges, prefer the official Iroh companion implementation
over a custom discovery protocol. Server advertisements and client lookup should
each require a separate opt-in. Clients must still cryptographically verify the
pinned server identity on every connection.

### Deliberate non-goals

PeerUnlock leaves firewall and routing configuration to the administrator.
Existing routed networks and subnet routers can provide reachability. Remote
shells, arbitrary commands, file transfer, custom jump-host protocols and
traffic forwarding are outside the product scope. Other non-goals include
automatic enrollment of discovered endpoints, unattended release of LUKS
passphrases and mandatory project-operated discovery or relay infrastructure.
