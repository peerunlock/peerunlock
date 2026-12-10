# Add PeerUnlock to a NixOS server

Start from a working x86_64 NixOS installation with a systemd initrd (the early boot environment), an ordinary LUKS2 passphrase prompt and independent console access. This example uses the managed `identityFile` method with stock EFI systemd-boot, a separate initrd and one mapping directly backed by a LUKS2 device. It works without Secure Boot or a TPM. Verify that you can already boot by entering the passphrase locally and retain a known-good boot entry and recovery media.

For a NixOS 26.11 host using Limine Secure Boot and TPM2, the maintainer qualified an optional runtime credential configuration. Follow the module import, target selection and client authorization steps here. Use the linked provisioning instructions in place of the identity append and plaintext Wi-Fi steps. [TPM-backed runtime credentials on Limine](../NIXOS.md#tpm-backed-runtime-credentials-on-limine)

**Check the host's cryptsetup before deployment.** Use cryptsetup 2.8.9 or a host package with equivalent security backports for LUKS2 metadata validation. Check the host's Nixpkgs package sources and the actual initrd systemd-cryptsetup helper and its linked libcryptsetup. A version check on a normal-system command alone cannot establish what runs before root mounts. The historical locked fixture used 2.8.8 with a relative-token-path patch. Updating the host packages requires rebuilding the initrd and booting the corrected generation. [Host package assessment](../../review/31-final-security-dependency-licensing.md#arm-compatibility-and-host-maintenance)

## Import the module

For a published release, use the official distribution flake, `github:peerunlock/peerunlock-nixos`. In your existing host flake, select the tag matching your desktop CLI or the Android app’s bundled PeerUnlock library. Keep your host's corrected Nixpkgs input.

```nix
inputs.peerunlockDist.url = "github:peerunlock/peerunlock-nixos/v0.1.2";
```

Add `peerunlockDist` to the flake's `outputs` arguments. Import its module alongside the existing server configuration. It selects the prebuilt daemon from the same release as the module. The host still provides the kernel, systemd and cryptsetup.

```nix
modules = [
  ./configuration.nix
  peerunlockDist.nixosModules.default
];
```

For a NixOS laptop managed in the same flake, add the following module to the **laptop's** `modules` list. Both machines then use the same distribution lock entry.

```nix
({ pkgs, ... }: {
  environment.systemPackages = [
    peerunlockDist.packages.${pkgs.stdenv.hostPlatform.system}.peerunlock
  ];
})
```

When migrating an existing server, replace the old module import and remove any explicit `boot.initrd.services.peerunlock.package` pointing to a source build. Keep the existing target, identity and authorized peers. For upgrades, select the new tag and run `nix flake update peerunlockDist` in the host flake. Deploy the matching client and boot the intended server generation. [Distribution updates and rollback](https://github.com/peerunlock/peerunlock-nixos#pin-update-and-roll-back)

For development, use `inputs.peerunlock.url = "github:peerunlock/peerunlock/REVISION";` with the full application commit used for the client. Import `peerunlock.nixosModules.default`. Its default daemon builds from source with the host's package set. To use the application's pinned package on this x86_64 server, set `boot.initrd.services.peerunlock.package = peerunlock.packages.x86_64-linux.peerunlockd;`. [Host compatibility](../SYSTEMD.md#host-compatibility)

## Prepare the private identity and boot storage

On the running server, work in your trusted host configuration flake. Build the daemon you just selected for its initrd. Replace the example configuration name `example` with your flake's host name. Keep the key on encrypted root, outside the checkout and the Nix store.

```sh
daemon_package=$(nix build --no-link --print-out-paths .#nixosConfigurations.example.config.boot.initrd.services.peerunlock.package)
sudo install -d -m 0700 /etc/peerunlock
sudo "$daemon_package/bin/peerunlockd" --identity-file /etc/peerunlock/identity init
sudo "$daemon_package/bin/peerunlockd" --identity-file /etc/peerunlock/identity id
```

Use `init` once. Both commands print the **public** server ID. Give that ID to each client user through a trusted channel for enrollment. Protect the **private** identity file and any backup. The installer requires a singly linked 32-byte regular file owned by root, mode 0400 or 0600. Every directory in its physical path must be root-owned and protected from group and other writes. Avoid symlinks. Keep the source and its path stable during installation.

The installer appends the seed directly to the bootable initrd outside the Nix store. **Anyone who can copy this initrd can impersonate the server.** Protect the mounted EFI System Partition (ESP), other boot copies, raw device access and backups. For a VFAT ESP mounted at `/boot`, include these mount options in its existing definition.

```nix
fileSystems."/boot".options = [ "uid=0" "gid=0" "fmask=0077" "dmask=0077" ];
```

Apply the restrictions to the **mounted** filesystem before installing a secret-bearing image. Check with `findmnt -no SOURCE,FSTYPE,OPTIONS /boot`. Mount permissions protect files while the OS controls access. The unencrypted ESP remains readable offline. After installation, confirm that an ordinary user cannot read the installed initrd or the source.

For signed initrds or UKIs, the append example is unsuitable. The module also accepts a single `runtimeIdentityFile` under `/run` supplied independently in stage 1. Its producer, ordering and credential protection are deployment-specific. A missing identity leaves remote unlock unavailable. See the technical guide for signed images, external provisioning or an upgrade from a historical PeerUnlock appender. [Provisioning options](../NIXOS.md#provision-and-enroll) · [Historical installations](../NIXOS.md#upgrading-from-the-historical-appender)

## Select the target and authorize the client

In your host configuration, identify the existing `boot.initrd.luks.devices` entry for root. Use its **mapping name** as `target`. Its `device` must name the outer LUKS device by canonical lowercase UUID, as `/dev/disk/by-uuid/<uuid>` or `UUID=<uuid>`. On the running server, `lsblk -o NAME,TYPE,FSTYPE,UUID,MOUNTPOINTS` shows the outer `crypto_LUKS` device and the filesystem inside it. Verify the outer UUID against the working boot configuration. Only one mapping may select that UUID.

This example assumes the existing mapping is named `cryptroot`. Replace `CLIENT_PUBLIC_ID` with the independently verified public ID from `peerunlock id` on desktop or the Identity screen on Android. The label `laptop` is for the administrator.

```nix
boot.initrd.services.peerunlock = {
  enable = true;
  target = "cryptroot";
  authorizedPeers.laptop = "CLIENT_PUBLIC_ID";
  identityFile = "/etc/peerunlock/identity";
};
```

Use a **quoted filename** for the server identity. Never import its contents into Nix or put a seed, a client private key, Wi-Fi credentials or a LUKS passphrase in the flake. Keep the normal console password agent enabled. The selected volume needs an attached LUKS2 header and ordinary passphrase acquisition. Key files, detached headers, stacked mappings and unreviewed crypttab options are outside this profile. [Supported device options](../NIXOS.md#runtime-option-compatibility-and-recovery)

**If you have encrypted swap**, the qualified guest had ext4 on `/dev/mapper/cryptroot` and a separate LUKS2 `cryptswap` with the same passphrase. A systemd drop-in ordered swap attach after root, and `password-cache=yes` let systemd temporarily reuse the passphrase. PeerUnlock submitted to root once and reported only that mapping. The physical deployment used encrypted root and zram swap. Keep your working storage arrangement. The technical guide gives the exact two-device configuration and ordering. [Root and swap example](../NIXOS.md#configure-one-target) · [Systemd cache policy](../SYSTEMD.md#cache-policy)

## Bring up networking before root mounts

For a wired VM with a virtio NIC and IPv4 DHCP, the following settings load the driver, bring up the link and enable early DNS. Merge them into the existing host configuration. For a physical NIC, use the module for that adapter and match its driver or interface name. Use the driver and interface information from the working host configuration. A working stage-2 network does not configure the initrd.

```nix
boot.initrd.kernelModules = [ "virtio_net" ];
boot.initrd.services.resolved.enable = true;
boot.initrd.systemd.network = {
  enable = true;
  networks."10-uplink" = {
    matchConfig.Driver = "virtio_net";
    networkConfig.DHCP = "ipv4";
  };
};
```

Default operation needs an address, route, working early DNS, a clock suitable for TLS and outbound access to discovery and relay services. The daemon listens on UDP 61212 by default. A direct connection can work on a reachable UDP path. The [direct-address example](MANAGING-IDENTITIES.md#connect-to-a-known-address) also works on a LAN during an internet outage.

**For Wi-Fi**, stage 1 additionally needs the adapter's driver and firmware, association and authentication before DHCP. The qualified physical machine used `wpa_supplicant`, networkd and resolved, with the supplicant and networkd stopping before switch-root. Provision the root-private supplicant file outside the flake and Nix store. For the stock systemd-boot append method, supply its quoted source filename through `boot.initrd.secrets`. Credentials copied to unencrypted boot media can be extracted offline. Use credentials scoped to an isolated network. Test association during early boot, then test console recovery on a separate boot with Wi-Fi disconnected. [Wireless setup](../NIXOS.md#wireless-networking-in-the-initrd)

## Install the boot entry

On the server, from **the host configuration flake**, replace `example` with its existing `nixosConfigurations` name. Build first, then install for the next boot after the build succeeds.

```sh
nixos-rebuild build --flake .#example
sudo nixos-rebuild boot --flake .#example
```

If installation fails, keep using the known-good entry, check the identity source and boot storage, and resolve the error before rebooting. On success, enroll the server on the client, then reboot into the new entry and test the normal console prompt with networking disconnected. The quickstart walks through both boots. [Enroll and test](QUICKSTART.md#set-up-the-two-machines)

## Disable PeerUnlock

Set `boot.initrd.services.peerunlock.enable = false;` in the host configuration. Leave the working LUKS devices and console password agent in place. Rebuild, install and boot the new entry as above. Confirm local unlocking works. Older boot entries can still run the daemon with their embedded identity and allowlist. Review usable generations, ESP copies and backups before retiring protected identity sources. Keep a tested local recovery path. [Revocation and rotation](MANAGING-IDENTITIES.md#revoke-or-replace-an-identity)
