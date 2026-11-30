# Milestone 4.1 production-network qualification

The maintainer manually qualified production Iroh discovery and relay-backed encrypted boot at PeerUnlock revision `8137bf280dba312e6ac18158f5d7361f910482aa`. Four remote boots and two independent local console recovery boots succeeded. This closed the functional production-network lab gate. At that milestone, functional implementation was frozen for the comprehensive security review.

## Installed systems and build baseline

- A physical x86_64 NixOS host on the home network ran the project's `lab` app with QEMU/KVM and user-mode networking. The maintainer installed two separate guests, one created with `--relay-only` and one created without it. A separate laptop ran the packaged client on the home network and on an independent cellular hotspot. Tailscale was disabled for the cellular runs.
- Both guests booted the installed disk through stock EFI systemd-boot and a separate initrd. Each installer generated a dedicated identity on encrypted root and provisioned it into the boot copy of the initrd through the module's `identityFile` append path. Each guest retained its own enrolled identity across repeated boots. [Lab guest configuration](../nix/lab/guest.nix)
- Each disk had separate LUKS2 root and swap partitions sharing a passphrase. PeerUnlock targeted the root password request. The swap cryptsetup unit followed root and used systemd's existing password cache. The results below concern actual installed systems and their device-mapper state.
- In the tested source, the packaged client and daemon take version `0.1.0` from the workspace. Cargo locks both `iroh` and `iroh-relay` to `1.5.0`. The default Nixpkgs input is `nixos-unstable` revision `78cc855faf4382e44b781c23bf9f456b924ef0e2`. The lab guest's `system.stateVersion = "26.05"` selects compatibility defaults. [Package definition](../nix/package.nix) · [Workspace](../Cargo.toml) · [Cargo lock](../Cargo.lock) · [Flake lock](../flake.lock)
- Exact running NixOS, systemd and EFI loader versions were not independently recorded for these manual boots. The earlier isolated EFI fixture recorded `27.05pre-git (Axolotl)`, systemd 262.2 and systemd-boot 262.2 on the locked baseline. Published NixOS 26.11 still requires its own qualification run. [Isolated baseline and runtime measurements](05-encrypted-boot.md#nixpkgs-baselines)

## Installer corrections

The initial installations exposed unreliable interactive passphrase prompting and invalid or empty input handling. The installer also lacked `nix-env` on the service PATH used by `nixos-install --system`. Both fixes and the QEMU diagnostic changes are in the tested revision.

- The installer checks that input and output use the foreground serial console and verifies that echo is off. It flushes queued input before each prompt and confirms the passphrase before partitioning. Empty, invalid or overlong entries prompt again. A mismatch restarts both entries. Cancellation restores terminal settings. [Installer](../nix/lab/install.py)
- The service supplies the installer's configured Nix package and `nixos-enter`. Each ISO build checks the evaluated service PATH, tools needed inside the target root, and boot installation tools including the initrd secret appender. [Installer service](../nix/lab/media.nix) · [Environment check](../nix/tests/lab-environment.py)
- The launcher keeps installer interaction on the serial terminal and writes QEMU stderr to the private `qemu.stderr.log` in the lab directory. Guest errors appear on the console. [Lab launcher](../nix/lab/lab.py)

The corrected installer completed both installations. The qualification required no changes to the production Rust implementation, wire protocol or unlocking backend.

## Remote unlock and independent boot verification

Every `status` reported `awaiting unlock`. Every `unlock` authenticated the enrolled server and returned the same diagnostic.

> Target observed unlocked. Which attempt unlocked it is unknown.

| Installed guest | Client network | Status path | Interactive unlock | Retirement history after boot |
| --- | --- | --- | ---: | --- |
| Relay-only | Home | `relay` | 6.08 s | 64 bytes |
| Relay-only | Cellular hotspot | `relay` | 6.18 s | 64 bytes |
| Unrestricted | Home | `relay` | 6.36 s | Unmeasured |
| Unrestricted | Cellular hotspot | `relay` | 5.73 s | 64 bytes |

On **each of the four boots**, the maintainer independently verified that root was mounted read-write from `/dev/mapper/cryptroot`, approximately 1007 MiB of encrypted swap was active through device mapper, `multi-user.target` was active, and no `peerunlockd` process survived. The client diagnostic establishes the configured mapping's observed state. Systemd supplies no causal acknowledgement for a particular passphrase. The stage-2 checks establish boot completion. Numerical client exit codes were not independently recorded.

Where measured, the 64-byte `/run/peerunlockd.attempt` is consistent with the 8-byte header and one 56-byte retired request. Retirement precedes final revalidation and delivery. File size alone cannot identify which input opened the mapping. [Backend result and retirement semantics](../docs/SYSTEMD.md#outcomes-and-recovery)

## Evidence for the submission path

The status path samples one connection. Within `unlock`, the client closes its own status connection before prompting, then opens a fresh authenticated connection to the same pin for submission. In unrestricted mode only the status path was observed. The submission path on each unrestricted boot is unknown.

On both relay-only boots the maintainer collected the boot journal and inspected the live `inet lab_relay` nftables table after boot. The output chain allowed loopback, IPv4 DHCP to the QEMU gateway or broadcast, and DNS to its resolver. It dropped all other outgoing UDP across IPv4 and IPv6. The input chain allowed loopback and the corresponding DHCP and DNS replies before its UDP drop rule. In the locked Iroh transport, direct peer paths use QUIC over UDP and the native relay carries encrypted packets over a TLS WebSocket on TCP. The rules allowed this TCP path. [Lab rules](../nix/lab/relay.nft)

| Live UDP drop counters | Home | Cellular |
| --- | ---: | ---: |
| Outgoing packets | 150 | 198 |
| Outgoing bytes | 121880 | 162078 |
| Incoming packets | 0 | 0 |

| Boot journal event (monotonic seconds) | Home | Cellular |
| --- | ---: | ---: |
| Relay filter installation completed | 1.796337 | 1.803557 |
| PeerUnlock endpoint bound | 2.005387 | 2.023308 |
| Root cipher setup | 75.503795 | 99.222728 |
| Root cryptsetup completed | 77.396571 | 101.172148 |
| Swap cryptsetup started | 77.404282 | 101.175727 |
| Swap cipher setup | 77.421629 | 101.193056 |
| Swap cryptsetup completed | 79.319046 | 103.106020 |
| PeerUnlock stop initiated | 79.364280 | 103.155816 |
| PeerUnlock stopped | 79.381121 | 103.171346 |
| Relay filter service stopped | 79.395270 | 103.185193 |

The filter was installed before PeerUnlock started, its service stayed active until after PeerUnlock stopped, and the rules remained present at post-boot inspection. The enforced exclusion of external peer UDP, journal ordering, outgoing drops and successful encrypted boots together provide strong evidence of relay-backed secret submission on both restricted runs. This inference uses neither packet capture nor direct instrumentation of the secret-bearing connection.

Relay-backed operation is an expected mode. Short exchanges may finish before Iroh establishes or migrates to a direct path. QEMU user-mode networking may also affect path selection. These runs did not isolate either effect or demonstrate direct production NAT traversal. The deterministic direct-address checks exercise a separate network configuration. End-to-end encryption and pinned peer authentication apply through a relay. Availability of the qualified workflow depends on production discovery and public relays, which can observe metadata or deny service.

## Independent local recovery

On a separate boot of each installation, the maintainer attached to the serial console, entered the LUKS passphrase locally and reached the normal system without remote submission. Both guests had encrypted root mounted, encrypted swap active, `multi-user.target` active and no surviving PeerUnlock daemon. On the unrestricted guest, `stat -c %s /run/peerunlockd.attempt` returned `8`, consistent with just the header and zero retired requests. History size was unmeasured on the relay-only local boot.

Attaching promptly made the LUKS prompt visible. A late attachment sometimes appeared blank, likely because the earlier prompt had already passed on the serial stream. During cellular testing the detached installed VMs survived disconnection of the controlling SSH session without tmux. The installer itself runs in the foreground. [Lab operating procedure](../docs/LAB.md)

## Timing and release limits

The four interactive unlock commands took approximately 5.7–6.4 seconds including human passphrase entry and command invocation overhead. They do not isolate network latency, protocol processing, relay overhead, cryptographic performance or LUKS key derivation. On the two restricted boots, the endpoint bound about two seconds into boot. That event measures local binding only. Production discovery and relay registration readiness were not timed. Root and swap each took about 1.9 seconds from cipher setup to cryptsetup completion. The PeerUnlock stop jobs took about 15–17 ms from initiation to completion. These observations describe the successful runs and set no performance or shutdown bound.

Qualification covers stock systemd-boot with the installation-time append path. External runtime identity delivery has module and image coverage only. Limine, UKIs, signed boot configurations and TPM-backed provisioning are outside this result. Physical access to the unencrypted initrd can expose the server key and enable impersonation. The pinned identity alone cannot attest to the machine or its boot state. [NixOS provisioning boundaries](../docs/NIXOS.md#provision-and-enroll)

At the close of Milestone 4.1, the remaining v0.1.0 gates included the adversarial security review, remediation and verification of release-blocking findings, qualification of published NixOS 26.11 and the release-time locked development baseline, and the final readiness assessment and release preparation. The roadmap tracks their current status. Physical deployment and qualification on the maintainer's intended server remain a separate confidence-building exercise. [Release roadmap](../ROADMAP.md#4-first-experimental-release)
