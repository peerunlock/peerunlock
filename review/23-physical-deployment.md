# First physical deployment qualification

The maintainer verified remote unlocking and independent console recovery on the physical test server at PeerUnlock revision `c130391a7a1006c190bbff796602bc9c415ed6fc`. Deployment required no PeerUnlock production changes. This manual qualification covers the NixOS 26.05 configuration described here. Broader platform and release qualification remain separate.

## Tested configuration

- **Platform.** x86_64, NixOS 26.05 revision `0dc498b`, systemd 260.5, Linux 6.12.118 and stock systemd-boot.
- **Storage.** A single LUKS-encrypted ext4 root and zram swap. Before enabling PeerUnlock, the maintainer independently verified the LUKS passphrase and completed a manual boot using the console.
- **Wireless.** The systemd initrd loaded `8852bu` from the existing out-of-tree `rtl8852bu` driver package for the USB Realtek adapter. It ran `wpa_supplicant`, systemd-networkd and systemd-resolved. The bootloader's initrd secret mechanism supplied the root-owned supplicant configuration from outside Git and the Nix store. Association and authentication on the isolated wireless network completed about 30 seconds after kernel startup. DHCP completed about one second later. The supplicant and networkd stopped before switch-root.
- **PeerUnlock.** The module's `package` override selected the accepted static daemon built against PeerUnlock's own locked Nixpkgs input. The dedicated server identity used `identityFile`. Networking used the defaults for public discovery, relay connectivity and IPv4 and IPv6 wildcard listeners on UDP 61212.

During the initial wireless-only boot, waiting more than 90 seconds at the LUKS prompt caused the decrypted filesystem UUID device job to time out. Dependent initrd filesystem targets failed, but manual unlocking still completed boot. Changing the root filesystem's device reference to its corresponding mapper path resolved the warnings. [NixOS deployment troubleshooting](../docs/NIXOS.md#root-device-times-out-at-the-luks-prompt-on-nixos-2605)

## Physical acceptance

### Isolated wireless networking

The laptop connected using an enrolled server alias without explicit address hints. Authenticated status reported `awaiting unlock` via `relay`. Interactive unlocking returned `ObservedUnlocked`, indicating that the daemon observed the configured mapping open. On the physical test server, the maintainer independently verified both wildcard UDP sockets on port 61212, the encrypted root mounted read-write, an active `multi-user.target` and successful daemon termination. The 64-byte retirement history recorded one retirement.

### Delayed unlock from an independent cellular connection

The physical test server remained locked for approximately 6–7 minutes. From an independent cellular connection, the laptop received authenticated status of `awaiting unlock` via `direct`, demonstrating direct public-network connectivity for that exchange. The first passphrase submission returned this diagnostic.

> A new password request is pending. Start a fresh unlock interaction.

The maintainer reported a possible mistype. The diagnostic establishes only that a new request was pending. The maintainer started a second authenticated interaction and received `ObservedUnlocked`. The 120-byte retirement history confirmed two distinct retirements. Status and submission use separate connections, and the transport used by each submission was not independently identified.

### Disconnected console recovery

With PeerUnlock enabled and the isolated wireless network disabled, the maintainer unlocked the physical test server at the local console without public connectivity.

## Boot credential exposure

With this provisioning method, the guest wireless credentials and dedicated server identity are readable from unencrypted boot storage. The EFI System Partition mount options `fmask=0077,dmask=0077` restrict ordinary unprivileged access through the running OS. Physical access still permits offline extraction. Guest-network isolation limits what exposed wireless credentials can reach. It leaves the credentials readable, and a copied server identity can impersonate the enrolled server.

Secure Boot, signed UKIs and TPM-backed credential provisioning were outside this qualification's scope. Any future TPM protection for boot credentials must preserve explicit LUKS unlocking and must not unlock the disk automatically. PeerUnlock provides no remote attestation.

## Migration to the corrected transport

The maintainer migrated the same physical NixOS server to `c397c2158e061ec848907b3f4371d2ecb5ee9774` using the existing deployment procedure. Two maintainer-confirmed boots qualified the corrected transport on this server.

- **Remote unlock.** Interactive remote unlocking succeeded.
- **Disconnected recovery.** With the guest wireless network disabled, independent LUKS unlocking succeeded at the local console.

The route observations, retirement measurements and service checks above belong to the original qualification at `c130391`. [Transport remediation and qualification](25-sec-006-007-transport-remediation.md)

Each retained boot generation still uses the daemon embedded in its own initrd. Older generations may therefore start an affected static transport even after a corrected generation is installed. Keep vulnerable rollback generations off reachable networks whenever possible and use the local console for recovery.

## Migration to hybrid transport

The maintainer confirmed migration of the physical server to the adopted hybrid transport, with successful remote and local unlocking. The exact deployed revision was unreported. The earlier sections retain the network conditions and measurements of their respective deployments. [Hybrid transport decision](26-hybrid-key-establishment.md#experiment-closure)

The maintainer configured two distinct authorized client keys for a Linux laptop and an Apple Silicon Mac. The Mac authenticated and completed an interactive unlock of the physical server with both keys present. Status sampled relay, and the unlock command verified hybrid key establishment on both connections. It exited 0 after observing the target open, with the causal attempt unknown. The submission route and stage-2 boot lacked independent observations for this interaction. This deployment supplements the automated allowlist tests. Its scope is one Mac interaction with both keys configured. [Manual Mac qualification](28-qualification-closure.md#maintainers-standalone-and-physical-observations)
