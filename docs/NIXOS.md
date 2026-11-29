# NixOS systemd initrd integration

PeerUnlock adds one optional password agent to an existing LUKS2 configuration. The baseline is nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2` with systemd 262.2. This revision always uses systemd in stage 1 and has removed `boot.initrd.systemd.enable`. The earlier VM qualification covered runtime secondary volumes. Full encrypted-root boot qualification remains pending for Milestone 3.2.

## Configure one target

Add PeerUnlock as a pinned input of your system flake and include `inputs.peerunlock.nixosModules.default` in the host's `nixosSystem.modules`. The service is disabled by default. For example, on an **ordinary separate initrd installed by NixOS systemd-boot**:

```nix
boot.initrd.services.peerunlock = {
  enable = true;
  target = "cryptroot";
  identityFile = "/etc/peerunlock/identity";
  authorizedPeers = {
    laptop = "<verified 64-character lowercase hex public ID>";
    spare = "<independently verified second client ID>";
  };
};
```

Use the existing attribute name in `boot.initrd.luks.devices`. Its `device` must be `/dev/disk/by-uuid/<uuid>` or `UUID=<uuid>` with a canonical lowercase UUID. Only one configured mapping may select that UUID. PeerUnlock checks the primary LUKS2 header at startup and the directly backed mapping at observation. A label, PARTUUID, guessed UUID, detached header or custom key acquisition needs a different integration. Keep the normal console password agent enabled. The module does not edit crypttab.

Configure the intended NIC, driver, routes and addressing through the host's existing `boot.initrd.systemd.network` settings. Enable stage-1 networkd explicitly. Production mode uses stage-1 resolved (the pinned networkd default), working DNS, a clock suitable for TLS, and outbound reachability to Iroh's discovery and relay services. At startup the service applies the existing resolved tmpfiles rule for `/etc/resolv.conf` without waiting for all local filesystems. PeerUnlock does not configure DHCP, interfaces, firewall rules or port forwarding. The default N0 preset uses the embedded WebPKI trust roots in the locked Iroh relay library for its TLS configuration, including the HTTPS publisher and resolver. No separately copied OS CA bundle is needed for that preset.

For an isolated test network, optional `directBind = "192.0.2.1:4477";` selects direct-only service. Provide the address before binding, or explicitly choose an IPv4 wildcard bind on the isolated guest and dial its assigned address with `--direct-addr`. Full handshakes, pins and independent authorization on both exchanges apply in either mode.

## Provision and enroll

Generate each identity once. On the provisioning host, outside Git, use a protected directory with trusted ancestry. For the appended-file example:

```sh
sudo install -d -m 0700 /etc/peerunlock
sudo peerunlockd --identity-file /etc/peerunlock/identity init
sudo peerunlockd --identity-file /etc/peerunlock/identity id
```

The private file is a 32-byte raw seed. Preserve root ownership and mode 0400 or 0600, including when transferring it over a trusted provisioning channel. Keep a protected backup. The two commands print only the public ID on stdout. On each client, run `peerunlock init` once, obtain its ID with `peerunlock id`, and verify the public IDs out of band in both directions. Enroll the verified server with `peerunlock pair homeserver <server-public-id>`. Only public client IDs belong in `authorizedPeers`. The module checks their canonical spelling and uniqueness. The daemon parses each as an Iroh endpoint ID before serving. [Identity format and rotation](IDENTITIES.md)

Choose **exactly one** identity source.

- **Install-time append.** `identityFile` is a quoted filename on the bootloader installation host. The module supplies that string to `boot.initrd.secrets` only when systemd-boot and its append capability are enabled. The installer copies it into a separate cpio archive at installation time. NixOS copies it to `/etc/peerunlock/identity` in stage 1 before the daemon loads it. Use an actual private regular file with restrictive mode. Path literals, interpolated store paths and traversal are unsupported. Never read the seed in Nix or add it to the flake source. The pinned generic fallback for loaders without append support puts secrets in the store. The module declines to configure that fallback. [Pinned appender](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/system/boot/stage-1.nix) · [Stage-1 copy service](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/system/boot/systemd/initrd-secrets.nix)
- **External runtime provisioning.** `runtimeIdentityFile` names a protected file under `/run` already available in stage 1. For a producer service add its name to both `requires` and `after` on `boot.initrd.systemd.services.peerunlock`. The producer must be independent of encrypted root and able to finish before the startup deadline. The producer owns source permissions, lifetime and cleanup, including any files carried across switch-root in `/run`. An externally provisioned systemd credential also works with the daemon's file interface. For example, given an initrd system credential named `peerunlock.identity`, configure the following instead of `identityFile`. Missing or malformed credentials leave remote service unavailable. [Systemd credential acquisition and lifetime](https://systemd.io/CREDENTIALS/)

```nix
boot.initrd.services.peerunlock.runtimeIdentityFile =
  "/run/credentials/peerunlock.service/identity";
boot.initrd.systemd.services.peerunlock.serviceConfig.LoadCredential =
  "identity:peerunlock.identity";
```

Do not use plaintext `SetCredential`, store-backed `contents`, path interpolation, or Nix-generated files for private keys. No disk passphrase or client private key belongs in an initrd. A plaintext identity appended to an ordinary unencrypted initrd can be extracted by a physical attacker and used to impersonate the server. Keeping it outside the Nix store does not establish hardware identity or boot integrity.

**Signed initrds, UKIs, Lanzaboote and other Secure Boot workflows** must use external runtime provisioning compatible with their signature and credential policies. Do not append bytes after signing. The append flag describes installer capability and cannot detect every external signing hook. The module has no signing hooks or TPM policy and does not require disabling Secure Boot. Qualify the actual credential delivery chain separately.

## Runtime, option compatibility and recovery

The package defaults to a build with the importing configuration's `pkgs`. Override `package` with a compatible Linux derivation providing `bin/peerunlockd` if necessary. The initrd copies that executable and its dynamic dependencies through `systemd.storePaths`. NixOS supplies cryptsetup's generator and launcher. The module adds the underlying executable from **the same** `boot.initrd.systemd.package`. The backend pins its inode and compares it to the publisher in procfs. Other packaging layouts require review. [Pinned LUKS module](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/system/boot/luksroot.nix)

The service is wanted by `initrd.target`, with default unit dependencies disabled. It requires and orders after the raw by-UUID device and, for appended identities, the copy service. It orders after networkd and, when enabled, resolved. There is no wait for network-online, the cryptsetup service, the mapped device or root mount. There is one start job with a 30-second job limit and a 30-second service start limit. Endpoint binding has a separate 20-second budget. Networkd starting does not mean a particular address or relay is ready. Iroh can follow later network changes on a successfully bound endpoint. A failed start has no automatic restart. Use the console, or manually start the service after correcting the cause within the same initrd. Preserve its per-boot record.

The daemon runs as root because systemd checks the password-agent sender's credentials. It reads the LUKS header, udev links, procfs process credentials, executable and descriptors, the Unix socket table and sysfs dm attributes. It writes a private file in `/run` and sends on the validated local socket. The unit sets `NoNewPrivileges=yes`, `UMask=0077` and `LimitCORE=0`. The daemon disables dumpability itself. It needs the initrd's device, process and network views. The normal console, cryptsetup and root mount have no requirement on PeerUnlock.

Supported live attach options are an empty string or any combination of the following, each key once:

| Option | Effect relevant to the backend |
| --- | --- |
| `luks` | Optional explicit type. The header and verified mapping must still be LUKS2. |
| `discard`, `no-read-workqueue`, `no-write-workqueue` | Preserve the administrator's dm-crypt I/O settings. |
| `x-initrd.attach`, `noauto` | Local activation/lifetime policy. An eligible live prompt is still required. |
| `tries=N`, `timeout=N` or `timeout=Ns` | Up to three decimal digits for tries and nine for seconds. Existing NixOS per-device `timeout` is a separate systemd job policy. |
| `password-cache=read-only` or a systemd boolean | Boolean spellings are yes/no, true/false, on/off, 1/0, y/n or t/f, case-insensitive. The administrator controls systemd's keyring policy. |

The module also accepts `x-systemd.device-timeout=N` or `Ns` (up to nine digits). The generator consumes this option to set the underlying device job timeout and removes it from the live attach arguments. Verification prompts, key files, token options, detached headers and other unreviewed options are rejected. A runtime override that changes the request or publisher must still pass the backend's checks. Systemd can reuse a submitted passphrase for another volume before or after validation. Separate LUKS root and swap sharing a passphrase are an intended deployment. PeerUnlock sends once to one selected request, has no passphrase cache, and reports only the selected mapping. [Request validation and cache behavior](SYSTEMD.md)

The service conflicts with and is ordered before switch-root and shutdown. On SIGTERM it closes admission and gives accepted work up to one second to deliver a result, then cancels outstanding workers. Systemd enforces a four-second stop deadline. A verified open mapping returns CLI exit 0 with an explicit unknown-cause message. A lost result after submission returns exit 5. Never infer success from silence or automatically resend.

## Installation and rotation

Build and run the module check first. For an isolated test configuration, keep a known bootable generation, console access and independent LUKS recovery credentials. Run `nixos-rebuild build --flake .#testguest` before using `nixos-rebuild boot --flake .#testguest` **inside the intended disposable guest**. Verify the selected generation, local prompt and recovery before depending on remote unlocking. A failed credential or networking setup should leave the normal local agent usable. Complete encrypted-root and root/swap boot testing belongs to Milestone 3.2. [Qualification commands](../CONTRIBUTING.md#maintainer-qualification)

To revoke one client, remove its label and rebuild the boot entries. Other verified IDs remain authorized. To rotate a server, provision a new dedicated identity at a new protected path and explicitly verify and re-enroll the new public ID on every client. Keep source files needed by installer rebuilds of older generations. Older boot entries, initrd copies and backups can retain old identities and allowlists. Retire or restrict those copies as part of revocation while retaining a tested local recovery path.
