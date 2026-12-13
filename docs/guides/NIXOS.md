# Add PeerUnlock to a NixOS server

Use this guide on an existing **x86_64 NixOS** host managed with flakes.
The standard setup uses a systemd initrd, stock EFI systemd-boot and a
separate, unsigned initrd. It requires neither Secure Boot nor a TPM.

## Before you start

- Confirm that you can unlock a directly backed LUKS2 root volume at the
  console. Keep that prompt enabled, a known-good boot entry and recovery
  media. Keep someone at the console for the first two boots.
- [Set up a client](QUICKSTART.md#1-install-a-client-and-create-its-identity)
  and verify its full public ID on that device or through a trusted channel.
- Check the host's Nixpkgs recipe and the libcryptsetup used by the initrd's
  systemd-cryptsetup helper. You need the **cryptsetup 2.8.9 security fixes**
  or equivalent backports. Checking the normal system's command alone is
  insufficient. [Host package requirements](../NIXOS.md#runtime-option-compatibility-and-recovery)
- **Decide whether you can protect the boot media.** This setup copies the
  server's private identity into the installed initrd. Anyone who can read
  it can impersonate the server, including by reading an unencrypted boot
  partition offline. For signed images or stronger protection, review
  [other provisioning options](#other-configurations) before proceeding.

For a version change, follow [upgrade and rollback](UPGRADING.md).

## Import the module

Add the [matching distribution tag](README.md#matching-releases) to the
server's existing `flake.nix`. Keep your host's own Nixpkgs input.

```nix
inputs.peerunlockDist.url = "github:peerunlock/peerunlock-nixos/v0.1.3";
```

Add `peerunlockDist` to the flake's `outputs` arguments and append its module
to the server's existing `modules` list. It selects the matching prebuilt
daemon. The host still provides the kernel, systemd and cryptsetup.

```nix
modules = [
  ./configuration.nix
  peerunlockDist.nixosModules.default
];
```

## Prepare the private identity and boot storage

On the running server, work in the trusted host flake directory. Replace `example`
throughout with your `nixosConfigurations` name. Fetch the selected package
and check that `peerunlockd --version` matches the client before using it.

```sh
daemon_package=$(nix build --no-link --print-out-paths .#nixosConfigurations.example.config.boot.initrd.services.peerunlock.package)
"$daemon_package/bin/peerunlockd" --version
```

Create a dedicated identity **once** on encrypted root, outside the checkout
and Nix store. For an existing identity, run only the `id` command with its
actual source filename.

```sh
sudo install -d -m 0700 /etc/peerunlock
sudo "$daemon_package/bin/peerunlockd" --identity-file /etc/peerunlock/identity init
sudo "$daemon_package/bin/peerunlockd" --identity-file /etc/peerunlock/identity id
```

Both `init` and `id` print the **public** server ID. Give that ID to each client
user through a trusted channel. Protect the **private** file and any backup.

The installer requires a singly linked 32-byte regular file owned by root,
mode 0400 or 0600. Every directory in its physical path must be root-owned
and protected from group and other writes. Symlinks are rejected. Keep the
source and its path stable during installation.

The installer appends the private identity outside the Nix store. Protect the mounted EFI System Partition (ESP), other boot copies, raw device access and backups. For a VFAT ESP mounted at `/boot`, include these mount options in its existing definition.

```nix
fileSystems."/boot".options = [ "uid=0" "gid=0" "fmask=0077" "dmask=0077" ];
```

Apply the restrictions to the **mounted** filesystem before installing a secret-bearing image. Check with `findmnt -no SOURCE,FSTYPE,OPTIONS /boot`. Mount permissions protect files while the OS controls access. The unencrypted ESP remains readable offline.

## Select the target and authorize the client

Find the existing `boot.initrd.luks.devices` entry for root. Use its
**mapping name** as `target`. Check the outer `crypto_LUKS` UUID with
`lsblk -o NAME,TYPE,FSTYPE,UUID,MOUNTPOINTS`. The filesystem inside it
has a different UUID. The entry's `device` must use `/dev/disk/by-uuid/<uuid>`
or `UUID=<uuid>` with the lowercase outer UUID. Only one mapping may select it.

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

## Bring up networking before root mounts

For a wired VM with a virtio NIC and IPv4 DHCP, the following settings load the driver, bring up the link and enable early DNS. Merge them into the existing host configuration.
On physical hardware, replace `virtio_net` in both settings with your
adapter's kernel module and driver respectively. Check the running host
for these names. The normal system’s network settings alone do not bring up
the initrd network.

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

Default operation needs an address, route, working early DNS, a clock suitable for TLS and outbound access to discovery and relay services. The daemon listens on UDP 61212 by default. A direct connection can work on a reachable UDP path. For a LAN without internet access, see [direct connections](MANAGING-IDENTITIES.md#connect-to-a-known-address).

## Install the boot entry

In the host flake directory, replace `example` with the same host name as
before. Run the second command only if the first succeeds.

```sh
nixos-rebuild build --flake .#example
sudo nixos-rebuild boot --flake .#example
```

If installation fails, check the identity source and boot storage. Verify
the known-good entry is intact and resolve the error before rebooting.

After installation, verify that an ordinary user cannot read the installed
initrd or identity source. [Check boot file access](../NIXOS.md#provision-and-enroll)

**For a new installation, [enroll the server](QUICKSTART.md#3-enroll-the-server-on-the-client)**
and test the new entry first with the network disconnected, then remotely.
Allowlist changes take effect when you boot the rebuilt entry.

## Other configurations

- [Wi-Fi before disk unlock](../NIXOS.md#wireless-networking-in-the-initrd) requires the driver, firmware and a protected network credential in early boot.
- [Direct-only connections](../NIXOS.md#configure-udp-listeners) require a known, reachable UDP address.
- [Encrypted root and swap](../NIXOS.md#encrypted-root-and-swap) can share a passphrase through systemd's temporary cache. PeerUnlock answers and reports only one mapping.
- [Signed images and external credentials](../NIXOS.md#provision-and-enroll) require `runtimeIdentityFile` in place of `identityFile`. Never append to a signed image. The tested [Limine Secure Boot and TPM2 setup](../NIXOS.md#tpm-backed-runtime-credentials-on-limine) is specific to NixOS 26.11. Other signing and provisioning chains need separate verification.

## Disable PeerUnlock

Set `boot.initrd.services.peerunlock.enable = false;` in the host configuration. Leave the working LUKS devices and console password agent in place. Rebuild, install and boot the new entry as above. Confirm local unlocking works. Older boot entries can still run the daemon with their embedded identity and allowlist. Review usable generations, ESP copies and backups before retiring protected identity sources. Keep a tested local recovery path. [Revocation and rotation](MANAGING-IDENTITIES.md#revoke-or-replace-an-identity)
