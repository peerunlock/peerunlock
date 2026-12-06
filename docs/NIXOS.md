# NixOS systemd initrd integration

PeerUnlock adds one optional password agent to an existing LUKS2 configuration. The isolated x86_64 Linux EFI fixture used NixOS `27.05pre-git (Axolotl)`, systemd 262.2 and stock systemd-boot 262.2 from nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2`. This revision always uses systemd in stage 1 and has removed `boot.initrd.systemd.enable`. The maintainer separately confirmed a comprehensive pass on published NixOS 26.11. Its exact revisions and guest versions are outstanding. [Baseline results](../review/05-encrypted-boot.md#nixpkgs-baselines)

On the locked baseline the maintainer qualified runtime secondary volumes, the module/image check and installed EFI boots. The two single-entry remote boots and the boot after incorrect-passphrase renewal returned exit 0. On the link-loss boot the driver disconnected the NIC when the local request was retired. The client exited 5 with an unknown outcome. The guest independently verified root mounted and swap active. The maintainer reported that local recovery reached `multi-user.target` with one console entry when the initrd identity was absent or malformed, when the backend failed, and when the network was disconnected. [Installed-boot qualification record](../review/05-encrypted-boot.md)

Those boot results predate the SEC-001 provisioning change. The maintainer qualified the corrected `identityFile` appender on the locked baseline with a fresh lab installation, an independent local console unlock and a production-network unlock. [SEC-001 closure record](../review/08-sec-001-provisioning.md)

A separate physical deployment before hybrid adoption demonstrated wireless initrd networking, remote unlocking and disconnected console recovery on one x86_64 NixOS 26.05 configuration with stock systemd-boot. It used the module's `package` override to select the static daemon built against PeerUnlock's locked Nixpkgs input. [Physical qualification record](../review/23-physical-deployment.md)

Pre-release development protocols are unstable. Deploy the client and rebuild the intended boot generation from the same PeerUnlock revision. Both static Linux executables embed the transport. After a transport security update, install the rebuilt client and boot the rebuilt initrd. Retained generations can still start the vulnerable listener on the network, including when the operator unlocks at the console. Use the independent console for historical generations, even if both binaries advertise `peerunlock/1`. Isolate a vulnerable rollback generation from reachable networks before booting it. The installed qualification fixture builds its prior and current generations with the same daemon, boots the retained entry after a failed publication, then boots the repaired generation.

A hybrid client rejects the classical handshake of a pre-adoption Ring-based
daemon before sending an application request. A hybrid daemon denies a
pre-adoption client stream credit. The enrolled Ed25519 identities continue
to identify the peers across the upgrade. [Transport contract](PROTOCOL.md#transport-and-trust)

## Configure one target

For a published release, pin `github:peerunlock/peerunlock-nixos` to the client's distribution tag and import `peerunlockDist.nixosModules.default`. The installation guide gives the host flake configuration for releases and source builds. [Import the module](guides/NIXOS.md#import-the-module)

The service is disabled by default. The following example enables it on an **ordinary separate initrd installed by NixOS systemd-boot**.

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

For a previously installed encrypted root and encrypted swap sharing a passphrase, the fixture uses ordinary NixOS settings of this form. Substitute the actual LUKS UUIDs from the two outer devices. The root filesystem, swap signature and a single ordinary passphrase slot on each disposable volume are prepared during installation.

```nix
boot.loader.systemd-boot.enable = true;
boot.initrd.luks.devices = {
  cryptroot = {
    device = "/dev/disk/by-uuid/<root-luks-uuid>";
    crypttabExtraOpts = [ "x-initrd.attach" "tries=3" "password-cache=yes" ];
  };
  cryptswap = {
    device = "/dev/disk/by-uuid/<swap-luks-uuid>";
    crypttabExtraOpts = [ "x-initrd.attach" "password-cache=yes" ];
  };
};
fileSystems."/" = { device = "/dev/mapper/cryptroot"; fsType = "ext4"; };
swapDevices = [ { device = "/dev/mapper/cryptswap"; } ];
```

The installed test uses this additional drop-in to order swap attach after root attach.

```nix
boot.initrd.systemd.services."systemd-cryptsetup@cryptswap" = {
  overrideStrategy = "asDropin";
  after = [ "systemd-cryptsetup@cryptroot.service" ];
};
```

This keeps the console on the root prompt across incorrect attempts. After root opens, systemd can reuse the cached passphrase for swap. The installed-boot result covers this root-first ordering. The separate `unlock-cache` runtime test exercises concurrent requests on secondary disks. The client submits to root only and reports only the state of that mapping.

Configure the intended NIC, driver, routes and addressing through the host's existing `boot.initrd.systemd.network` settings. Enable stage-1 networkd explicitly. Public discovery uses stage-1 resolved (the pinned networkd default). Public discovery and relay operation need working DNS, a clock suitable for TLS and outbound reachability to the public services. In that mode the service applies the existing resolved tmpfiles rule for `/etc/resolv.conf` without waiting for all local filesystems. PeerUnlock does not configure DHCP, interfaces, firewall rules or port forwarding. The default N0 preset uses the embedded WebPKI trust roots in the locked Iroh relay library for its TLS configuration, including the HTTPS publisher and resolver. No separately copied OS CA bundle is needed for that preset.

### Wireless networking in the initrd

The administrator configures wireless networking in the host's systemd initrd. For an out-of-tree driver, include the driver package built for the booted kernel and load the actual kernel module in stage 1. For example, the tested USB Realtek adapter used the `rtl8852bu` driver package and the kernel module name `8852bu`. The physical test server used `wpa_supplicant` for association and authentication, systemd-networkd for DHCP and systemd-resolved for DNS. Arrange for the supplicant and networkd to stop before switch-root.

Provision the supplicant configuration from a root-owned, access-restricted file outside Git and the Nix store. With stock systemd-boot and a separate initrd, pass its quoted source filename through `boot.initrd.secrets`. Use credentials dedicated to an isolated guest network to limit the access they grant if extracted from unencrypted boot storage. Keep the console password agent independent of wireless and PeerUnlock startup. Verify a manual boot before enabling PeerUnlock, then repeat the console unlock with PeerUnlock enabled and wireless disabled. For the Limine deployment, systemd supplies the supplicant configuration as an encrypted credential. [Intel AX101 and runtime credential setup](#tpm-backed-runtime-credentials-on-limine)

### Configure UDP listeners

After configuring the target, identity and authorized peers, choose the listeners independently of the connectivity mode. This enables the service with its networking defaults.

```nix
boot.initrd.services.peerunlock = {
  enable = true;
  listenPort = 61212;
  listenAddresses = [ "0.0.0.0" "::" ];
  directOnly = false;
};
```

The default mode uses N0 for direct authenticated QUIC, public discovery, publication and relay access. The client and daemon require Iroh relay protocol V3 or later. V3 binds the signed registration challenge to the canonical relay URL. A legacy-only relay cannot carry the connection. With `directOnly = true`, the daemon uses Minimal for direct authenticated QUIC. Clients can reach that listener over a LAN, a routed VPN or the public internet when a UDP route exists.

| Deployment | Server configuration | Enrolled client's command |
| --- | --- | --- |
| Ordinary internet | Use the defaults | `peerunlock unlock homeserver` |
| Working LAN during an internet outage | Use the same defaults. Obtain the current stage-1 IP locally. | `peerunlock unlock homeserver --direct-addr 192.0.2.10:61212` |
| Management address with public discovery | `listenAddresses = [ "192.0.2.10" ];` | `peerunlock status homeserver` |
| Isolated IPv6 network | `directOnly = true; listenAddresses = [ "fd12:3456::10" ]; listenPort = 62001;` | `peerunlock unlock homeserver --direct-addr '[fd12:3456::10]:62001'` |
| Existing VPN or subnet router | Use defaults or listen on the guest's routed management address. The initrd needs a working return route. | `peerunlock unlock homeserver --direct-addr 192.0.2.10:61212` from the connected client |

The corresponding `peerunlockd serve` options are `--listen-port PORT`, repeatable `--listen-address IP` and `--direct-only`. The first explicit address replaces both wildcard defaults. Supply one or two bare IP literals, at most one per family. Brackets belong around IPv6 in the **client** socket address only. Hostnames, interfaces, CIDR prefixes, zones, IPv6 link-local addresses, multicast, IPv4-mapped IPv6 and the IPv4 limited broadcast address are rejected. Port 0 lets the OS allocate each socket's port independently. The startup journal gives the actual sockets.

Wildcards can bind before DHCP. For a specific local address, have its stage-1 provider configure it before the daemon starts. An existing subnet router can route to an ordinary initrd LAN address without running VPN software in the initrd. Networkd startup alone does not establish address readiness.

The dual wildcard pair can operate on IPv4 alone if the kernel lacks IPv6. All restricted sets require every listed address, including IPv6-only. A port collision, even on IPv6 in the wildcard pair, fails startup. Choose another fixed port and update direct clients, or explicitly set port 0 for automatic allocation. An ordinary bind failure leaves the stock console prompt available. [Startup and recovery](#runtime-option-compatibility-and-recovery)

## Provision and enroll

Generate each identity once. On the provisioning host, outside Git, use a protected directory with trusted ancestry. For the appended-file example:

```sh
sudo install -d -m 0700 /etc/peerunlock
sudo peerunlockd --identity-file /etc/peerunlock/identity init
sudo peerunlockd --identity-file /etc/peerunlock/identity id
```

The private file is a 32-byte raw seed. Preserve root ownership and mode 0400 or 0600, including when transferring it over a trusted provisioning channel. Keep a protected backup. The two commands print only the public ID on stdout. On each client, run `peerunlock init` once, obtain its ID with `peerunlock id`, and verify the public IDs out of band in both directions. Enroll the verified server with `peerunlock pair homeserver <server-public-id>`. Only public client IDs belong in `authorizedPeers`. The module checks their canonical spelling and uniqueness. The daemon parses each as an Iroh endpoint ID before serving. [Identity format and rotation](IDENTITIES.md)

Choose **exactly one** identity source. The installed encrypted-boot test exercises `identityFile`. For `runtimeIdentityFile`, the module/image check validates the unit configuration and inspects the built initrd. The direct-boot smoke fixture exercised a disposable systemd-supplied credential on x86_64-linux. The maintainer also qualified a TPM-backed runtime identity on a NixOS 26.11 host with Limine Secure Boot. [Smoke fixture and acceptance](../review/16-quick-qualification.md)

- **Install-time append.** Supply a quoted, normalized absolute filename outside the store. Use a singly linked regular file, exactly 32 bytes, owned by root with mode 0400 or 0600. Every directory from the installation root through its parent must be a real root-owned directory without group or other write access. Symlinks anywhere in the name, hard-linked files and writable shared directories (including sticky ones) are rejected. Use a trusted local filesystem and keep root writers and provisioning jobs from changing the file, its ancestors or mounts during installation. Verify the public ID independently after moving or restoring a source.
- The incoming system's ordinary boot/switch check validates the opened source's metadata before the bootloader runs. Its Bootspec appender independently opens, validates and reads one pinned file, then writes a root-owned mode-0400 member directly at `/etc/peerunlock/identity` in the installed initrd. The generation's `append-initrd-secrets` link selects the same appender as Bootspec. Linux unpacks the file before PID 1 starts. It remains available for daemon restarts until switch-root. The same pathname on encrypted root can designate the administrator's persistent source. The base initrd and the appender in the store contain only public build inputs. Never read the seed in Nix or include it in the flake source. [Provisioning review](../review/08-sec-001-provisioning.md)
- Keep unrelated files and directories in `boot.initrd.secrets`. NixOS archives those entries with its configured compressor and copies them to their destinations in stage 1. Reserve the identity destination and its staging counterpart `/.initrd-secrets/etc/peerunlock/identity`, including their ancestors and descendants, against competing entries. Ordinary directories that contain disjoint files can coexist. Use unambiguous destinations without parent traversal. A build check inspects the actual public image, including uncompressed newc prepends, using the base image's compressor to decode its main archive. A custom compressor must name a single executable that also supports stream decompression with `-d`. The appender contributes an ordinary root-owned mode-0755 `/etc/peerunlock` directory and its one private file. An additional Bootspec initrd loaded *after* the managed image has no such build-time ownership check and is rejected in append mode. The module also rejects a generic source that names the seed or a containing directory directly. Administrators remain responsible for the actual sources and aliases in their unrelated archive trees.
- **External runtime provisioning.** `runtimeIdentityFile` names a protected file under `/run` already available in stage 1. For a producer service add its name to both `requires` and `after` on `boot.initrd.systemd.services.peerunlock`. The producer must be independent of encrypted root and able to finish before the startup deadline. The producer owns source permissions, lifetime and cleanup, including any files carried across switch-root in `/run`. For example, the following configuration tells systemd to load an externally supplied initrd credential named `peerunlock.identity`. Missing or malformed credentials leave remote service unavailable. [Systemd credential acquisition and lifetime](https://systemd.io/CREDENTIALS/)

```nix
boot.initrd.services.peerunlock.runtimeIdentityFile =
  "/run/credentials/peerunlock.service/identity";
boot.initrd.systemd.services.peerunlock.serviceConfig.LoadCredential =
  "identity:peerunlock.identity";
```

Do not use plaintext `SetCredential`, store-backed `contents`, path interpolation, or Nix-generated files for private keys. No disk passphrase or client private key belongs in an initrd. A plaintext identity appended to an ordinary unencrypted initrd can be extracted by a physical attacker and used to impersonate the server. Keeping it outside the Nix store does not establish hardware identity or boot integrity.

Protect every filesystem containing a bootable copy or backup **before** installation. For a VFAT ESP mounted directly at `/boot`, use a root-owned mount with restrictive file and directory masks.

```nix
fileSystems."/boot" = {
  device = "/dev/disk/by-uuid/<esp-filesystem-uuid>";
  fsType = "vfat";
  options = [ "uid=0" "gid=0" "fmask=0077" "dmask=0077" ];
};
```

Apply the same masks to the installer's first mount of the target ESP. For a separate boot partition, protect that mount and any additional copies too. FAT synthesizes owner and mode from mount options. A `chmod` on an installed FAT file cannot provide independent Unix access control. Verify the active options with `findmnt /boot`, resolve the `initrd` line of the installed loader entry and attempt to open that actual file and the source as an ordinary user. Send any read output to `/dev/null`. Restrict raw block-device access as well. These controls apply while the running OS mediates access. Reading an initrd with an appended plaintext identity still exposes that identity offline.

The pinned initrd propagates `/run` into stage 2. The append workflow needs no private file there. The daemon's mode-0600 `/run/peerunlockd.attempt` contains per-boot retirement metadata and must survive daemon restarts. With external provisioning, have the producer retire its own files. A unit credential managed through `LoadCredential` follows the service lifetime, while an ordinary file under `/run` can persist. [Pinned switch-root mount](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/system/boot/systemd/initrd.nix)

**Signed initrds, UKIs, Lanzaboote and other Secure Boot workflows** must use external runtime provisioning compatible with their signature and credential policies. Do not append bytes after signing. The append flag describes installer capability and cannot detect every external signing hook. The module has no signing hooks or TPM policy and does not require disabling Secure Boot. Qualify the actual credential delivery chain separately.

### TPM-backed runtime credentials on Limine

The maintainer qualified this optional configuration on NixOS 26.11 with Limine Secure Boot, systemd 262.2 and a working TPM2. Stock systemd-boot installations can continue to use the managed `identityFile` method without Secure Boot or a TPM. [Review 38 hardware results](../review/38-tpm-runtime-credentials.md#maintainer-confirmed-deployment)

**Provision on the trusted target.** Boot through the signed Limine loader with its configuration digest enrolled. Check Secure Boot enforcement and the expected signing authorities in the firmware event log. `systemd-analyze pcrs 7` shows the current measurement. The running host and the initrd credential consumers need the same PCR 7 value. [PCR inspection](https://github.com/systemd/systemd/blob/v262.2/man/systemd-analyze.xml#L1068-L1090)

Keep the dedicated 32-byte seed and optional complete supplicant configuration in a root-private directory on encrypted storage outside the flake. The example uses `/etc/peerunlock-private/`. For a new seed, use the identity initialization and public ID verification procedure above with the filename `server.seed` in that directory.

For migration, use source paths disjoint from any retained plaintext appender. **Encryption cannot undo previous plaintext exposure.** If an old initrd, ESP copy or backup may have exposed either secret, rotate it. Verify and re-enroll a replacement server ID on each client and revoke an exposed Wi-Fi credential on the network. [Historical appender migration](#upgrading-from-the-historical-appender)

From the directory containing the host Nix module, run the following as administrator. Omit the second encryption command on a wired host. Only encrypted outputs belong in `sealed/`. Make them readable by the evaluator and part of its input (tracked in the host repository for a Git-backed flake). [systemd-creds key and PCR options](https://github.com/systemd/systemd/blob/v262.2/man/systemd-creds.xml#L323-L418)

```sh
mkdir -p sealed
systemd-creds encrypt --with-key=tpm2 --tpm2-pcrs=7 --name=identity \
  /etc/peerunlock-private/server.seed sealed/identity.cred
systemd-creds encrypt --with-key=tpm2 --tpm2-pcrs=7 --name=wifi.conf \
  /etc/peerunlock-private/wpa_supplicant.conf sealed/wifi.cred
```

**Configure the initrd.** Keep the existing target, authorized client IDs, stage-1 network and console prompt. Replace `identityFile` with the runtime identity below and remove any plaintext `boot.initrd.secrets` entries for these credentials. NixOS includes the ciphertext in the initrd that Limine authenticates. At activation, systemd decrypts the named credential for the service. PeerUnlock opens the seed directly at its literal path under `/run`. The strict boot policy rejects null-key credentials. [Systemd credential boot policy](https://github.com/systemd/systemd/blob/v262.2/docs/CREDENTIALS.md#L285-L308)

```nix
boot.kernelParams = [ "systemd.credentials_boot_policy=strict" ];
boot.initrd.systemd.tpm2.enable = true;
boot.initrd.systemd.contents."/etc/credstore.encrypted/identity.cred".source =
  ./sealed/identity.cred;

boot.initrd.services.peerunlock.runtimeIdentityFile =
  "/run/credentials/peerunlock.service/identity";
boot.initrd.systemd.services.peerunlock = {
  requires = [ "dev-tpmrm0.device" ];
  after = [ "dev-tpmrm0.device" ];
  serviceConfig.LoadCredentialEncrypted =
    "identity:/etc/credstore.encrypted/identity.cred";
};
```

**For Wi-Fi**, adapt the existing initrd supplicant or add the unit below. Use the actual stage-1 interface name in place of `wlan0` throughout. Keep networkd addressing and DNS configured, and use a supplicant configuration with `update_config=0`. The `%d` specifier expands to this service’s credential directory. [Wireless setup](#wireless-networking-in-the-initrd) · [Systemd credential paths](https://github.com/systemd/systemd/blob/v262.2/man/systemd.exec.xml#L3955-L3983)

```nix
boot.initrd.systemd.contents."/etc/credstore.encrypted/wifi.cred".source =
  ./sealed/wifi.cred;
boot.initrd.systemd.storePaths = [ "${pkgs.wpa_supplicant}/bin/wpa_supplicant" ];
boot.initrd.systemd.services.initrd-wifi = {
  wantedBy = [ "initrd.target" ];
  requires = [ "dev-tpmrm0.device" "sys-subsystem-net-devices-wlan0.device" ];
  after = [ "dev-tpmrm0.device" "sys-subsystem-net-devices-wlan0.device" ];
  before = [ "initrd-switch-root.target" ];
  conflicts = [ "initrd-switch-root.target" ];
  unitConfig = { DefaultDependencies = false; JobTimeoutSec = "30s"; };
  serviceConfig = {
    LoadCredentialEncrypted = "wifi.conf:/etc/credstore.encrypted/wifi.cred";
    ExecStart = "${pkgs.wpa_supplicant}/bin/wpa_supplicant -i wlan0 -c %d/wifi.conf";
  };
};
```

On the tested **Intel AX101**, missing firmware prevented adapter initialization. Adding the firmware through `extraFirmwarePaths` resolved that failure. Adding `ccm` and `ctr` to the initrd kernel modules fixed the subsequent WPA pairwise key installation failure. The firmware path is relative to the firmware package’s `lib/firmware` directory. [NixOS firmware option](https://github.com/NixOS/nixpkgs/blob/dd3cfcafd3168dacca0c76edcb40f60247041ade/nixos/modules/system/boot/stage-1.nix#L127-L133)

```nix
boot.initrd.kernelModules = [ "iwlwifi" "iwlmvm" "ccm" "ctr" ];
boot.initrd.extraFirmwarePaths = [ "iwlwifi-so-a0-hr-b0-89.ucode" ];
```

Build and install the generation with the host’s normal signed boot update. Keep a known-good console entry. A credential failure disables its consumer while the independent local LUKS prompt remains available.

The same encrypted files worked across multiple signed updates on the tested host. If a firmware, signing authority or boot path change prevents release, unlock locally, verify the new policy and reseal from protected sources. PCR 7 binds release to the measured Secure Boot policy and authorities. Multiple images and later boot phases can satisfy it, and clients receive no attestation. [Policy and recovery](../review/38-tpm-runtime-credentials.md#updates-rollback-and-recovery)

## Optional ntfy boot notification

An independent initrd service can publish a message to an ntfy topic. Remote and console unlocking proceed even if the notification fails. Treat the alert as a cue to run `peerunlock status <enrolled-name>` from an authorized client. Only that exchange authenticates the pinned peer and checks whether an unlock request is pending. [PeerUnlock user flow](USER-FLOWS.md#2-unlocking)

Both provisioning alternatives use stage-1 networking, DNS and a clock suitable for TLS. Put these two lines in a root-only file at `/etc/peerunlock-private/ntfy.conf` on encrypted storage outside the flake. Substitute your topic URL and a token for a publisher with write access to that topic. [ntfy access tokens](https://docs.ntfy.sh/publish/#access-tokens)

```text
url = "https://ntfy.example.org/test-topic"
header = "Authorization: Bearer REPLACE_WITH_TEST_TOKEN"
```

### Ordinary initrd secret with stock systemd-boot

For a stock systemd-boot deployment with a separate initrd, use the quoted source filename below. NixOS appends the file at installation time. Anyone who can read the installed initrd or a backup can extract the topic URL and publisher token. Protect the boot partition and retained copies. [Boot storage protection](#provision-and-enroll)

```nix
boot.initrd.secrets."/etc/ntfy.conf" = "/etc/peerunlock-private/ntfy.conf";
boot.initrd.systemd.services.initrd-ntfy = {
  requires = [ "initrd-nixos-copy-secrets.service" ];
  after = [ "initrd-nixos-copy-secrets.service" ];
};
```

### TPM-encrypted notification credential

For a deployment using the TPM credential setup above, run this from the host module’s directory on the trusted target. Include only the ciphertext in the host flake inputs. [TPM provisioning](#tpm-backed-runtime-credentials-on-limine)

```sh
mkdir -p sealed
systemd-creds encrypt --with-key=tpm2 --tpm2-pcrs=7 --name=ntfy.conf \
  /etc/peerunlock-private/ntfy.conf sealed/ntfy.cred
```

```nix
boot.initrd.systemd.contents."/etc/credstore.encrypted/ntfy.cred".source = ./sealed/ntfy.cred;
boot.initrd.systemd.services.initrd-ntfy = {
  requires = [ "dev-tpmrm0.device" ];
  after = [ "dev-tpmrm0.device" ];
  serviceConfig.LoadCredentialEncrypted = "ntfy.conf:/etc/credstore.encrypted/ntfy.cred";
};
```

### Notification service

Combine one provisioning block above with the unit below and subscribe to the topic. For the ordinary secret, curl reads `/etc/ntfy.conf` directly as shown. For the TPM credential, replace `--config /etc/ntfy.conf` with `--config "$CREDENTIALS_DIRECTORY/ntfy.conf"`. The `Title` header intentionally discloses the configured hostname to the provider and subscribers. Omit that header to keep the hostname out of the message.

```nix
{ config, lib, pkgs, ... }:
let
  curl = lib.getExe pkgs.curl;
  caBundle = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
in
{
  boot.initrd.systemd = {
    storePaths = [ curl caBundle ];

    services.initrd-ntfy = {
      description = "Publish an early-boot notification";
      wantedBy = [ "initrd.target" ];
      unitConfig.DefaultDependencies = false;
      conflicts = [ "initrd-switch-root.target" "shutdown.target" ];
      before = [ "initrd-switch-root.target" "shutdown.target" ];
      serviceConfig = {
        Type = "simple";
        TimeoutStopSec = "1s";
      };
      script = ''
        delay=5
        while true; do
          if code=$(${curl} --disable --config /etc/ntfy.conf \
              --proto '=https' --cacert ${caBundle} --connect-timeout 5 --max-time 10 \
              --silent --output /dev/null --write-out '%{http_code}' \
              --header 'Title: ${config.networking.hostName}' \
              --header 'Tags: lock' \
              --data-binary 'Server booted.' \
              2>/dev/null) && [[ $code == 2[0-9][0-9] ]]; then
            exit 0
          fi
          /bin/sleep "$delay"
          delay=$((delay * 2))
          if (( delay > 60 )); then
            delay=60
          fi
        done
      '';
    };
  };
}
```

If power returns before upstream internet access, the service keeps posting over verified HTTPS until ntfy returns a completed 2xx response or the initrd shuts down. Each attempt has a 10-second timeout. Sleeps double from 5 seconds to a maximum of 60 seconds and continue at that interval indefinitely. A lost response can produce a duplicate. Systemd stops a pending request or sleep before switch-root. [Review 39 deployment results](../review/39-boot-notifications.md#maintainer-confirmed-results)

## Runtime, option compatibility and recovery

The distribution module defaults to the matching prebuilt daemon. The application source module defaults to a static musl daemon built with the importing configuration’s Nixpkgs. A standalone import of `nix/modules/peerunlock.nix` from the project tree obtains its Crane build library from the project's `flake.lock`. Override `package` with a compatible Linux derivation providing `bin/peerunlockd` if necessary. The initrd includes the selected daemon through `systemd.storePaths`, including the loader and libraries for a dynamic package override. The default daemon has no external runtime store references. The initrd still needs its normal systemd, cryptsetup, kernel facilities and provisioned identity. NixOS supplies cryptsetup's generator and launcher. The module adds the underlying executable from **the same** `boot.initrd.systemd.package`. The backend pins its inode and compares it to the publisher in procfs. Other packaging layouts require review. [Pinned LUKS module](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/system/boot/luksroot.nix)

Check the cryptsetup build used by the installed initrd. The project’s locked Nixpkgs selects 2.8.8 with a token-path patch. Upstream recommends 2.8.9 for all users. Its fixes include LUKS2 digest and reencryption metadata validation during ordinary activation of tampered media. Use a corrected host package (2.8.9 or equivalent vendor backports), rebuild the affected initrd and boot the corrected generation. Replacing only the PeerUnlock daemon leaves the host’s cryptsetup in place. The qualification results for the locked baseline cover unlocking behavior. [Pinned cryptsetup recipe](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/by-name/cr/cryptsetup/package.nix) · [Upstream security fixes](https://www.kernel.org/pub/linux/utils/cryptsetup/v2.8/v2.8.9-ReleaseNotes)

The service is wanted by `initrd.target`, with default unit dependencies disabled. It requires and orders after the raw by-UUID device. In append mode with other initrd secrets configured it also waits for their stock copy service. The service's mount namespace hides the seed from its copy operations, including access through symlinks. A missing seed does not prevent that service from handling unrelated entries. It orders after networkd and, when enabled, resolved. There is no wait for network-online, the cryptsetup service, the mapped device or root mount. Each start job and service start has a 30-second timeout. Endpoint binding has a separate 20-second budget. Networkd starting does not mean a particular address or relay is ready. Iroh can follow later network changes on a successfully bound endpoint. An ordinary nonzero application exit, including failure to load the configured identity or validate retirement history, leaves the service failed. Use the local console. Preserve the per-boot record.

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

The service conflicts with and is ordered before switch-root and shutdown. On SIGTERM it closes admission and gives accepted work up to one second to deliver a result, then cancels outstanding workers. Systemd enforces a four-second stop deadline. A verified open mapping returns CLI exit 0 and prints `Target unlocked.` The cause of the unlock and boot completion remain unknown to the client. A lost result after submission returns exit 5. Never infer success from silence or automatically resend.

### Root device times out at the LUKS prompt on NixOS 26.05

If a delayed unlock produces a device-job timeout for the decrypted filesystem UUID and dependent initrd filesystem targets fail, inspect `fileSystems."/".device`. For a root filesystem directly on LUKS, set it to `"/dev/mapper/<name>"`, using the mapping name from `boot.initrd.luks.devices.<name>`. Keep the outer LUKS UUID in that entry's `device` setting. On the physical test server, the warnings appeared after more than 90 seconds at the prompt. Changing the root filesystem to the mapper path resolved them. [NixOS 26.05 stage-1 release notes](https://github.com/NixOS/nixpkgs/blob/master/nixos/doc/manual/release-notes/rl-2605.section.md)

## Installation and rotation

For a new installation, mount the decrypted target root at `/mnt` and the restricted ESP at `/mnt/boot`. Generate or securely provision the dedicated identity at `/mnt/etc/peerunlock/identity` with the permissions above. Read its public ID with `peerunlockd --identity-file /mnt/etc/peerunlock/identity id` and compare it with the client's pin. Supply the verified public client IDs in the installed configuration. Use `identityFile = "/etc/peerunlock/identity"` because `nixos-install` runs the bootloader installer inside the target root. Build the configuration with public inputs alone. Run the normal `nixos-install` workflow for that configuration. The bootloader copies the pristine initrd into a temporary file on the boot filesystem. The appender emits the validated identity, and the loader syncs and renames the completed image before writing its entry. Boot from the installed EFI entry. [Pinned systemd-boot installer](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/system/boot/loader/systemd-boot/systemd-boot-builder.py)

### Upgrading from the historical appender

The first installation of this correction on an existing system needs preparation **before any bootloader update**. Each retained generation and specialisation has its own Bootspec and appender. A normal rebuild can invoke older recursive appenders first, including ones with different source paths. Booting an already installed entry and asking NixOS to reinstall a generation are different operations.

1. Verify an independent local console/LUKS recovery path and keep the known-good entry, kernel and installed initrd. Check generation retention and `boot.loader.systemd-boot.configurationLimit` for the system and every named system profile. A retained profile generation outside the loader's limit can lose its boot files. Keep independent bootable recovery media if retention is uncertain.
2. Inventory the generations in `/nix/var/nix/profiles/system-*-link` and `/nix/var/nix/profiles/system-profiles/*-link`. Inspect each `boot.json`, including its embedded specialisations, and the named `initrdSecrets` scripts/configurations for **all** historical PeerUnlock source names. This requires only public configuration. An older appender may refer to a different file or an entire directory.
3. On a trusted system, provision the verified seed at a **new, disjoint** protected pathname, for example `/etc/peerunlock-v2/seed`. Move the existing dedicated file when appropriate. Make every historical identity source pathname genuinely absent with trusted ancestry, and keep it absent throughout all rebuilds while those appenders remain eligible. Account for configuration management, mounts and other root writers. With a missing source the frozen stock copier fails before compression. For a non-default older image the loader keeps its already installed copy. If that image is missing it can install a pristine initrd lacking *all* that generation's appended secrets.
4. If an old source cannot safely be made absent, or its ownership cannot be established, use a fresh installation on separate media with an independent profile and boot filesystem, or explicitly retire the affected generations under administrator control **after** securing independent local recovery. Keep the original installation available for local recovery. The module never deletes generations. A rollback that runs an obsolete installation script reopens the old boundary. Choose the already installed recovery entry at boot if needed.
5. Boot the corrected generation, check its pin and verify independent local recovery before retiring rollback paths. Assess previous initrds, ESP copies and backups. Deletion cannot establish erasure. Rotate unrelated credentials when earlier unintended exposure is plausible. [Generation handling and limits](../review/08-sec-001-provisioning.md)

### Rejected installations and rotation

A rejected incoming source makes ordinary installation fail. Keep the previously installed entry selected, restore the intended file and its protected ancestry, verify its public ID, and retry the same installation. On a first installation, correct the source from the installer or independent recovery media. The system profile may already reference the unsuccessful candidate. The stock loader renames each completed image independently. It can update EFI files and prune entries outside its retention set before writing new images. Keep the known-good path in that set, and retain separate local recovery media during migration.

For an update, build and run the module check first. For an isolated test configuration, keep a known bootable generation, console access and independent LUKS recovery credentials. Run `nixos-rebuild build --flake .#testguest` before using `nixos-rebuild boot --flake .#testguest` **inside the intended disposable guest**. Verify the selected generation, local prompt and recovery before depending on remote unlocking. A failed credential or networking setup should leave the normal local agent usable. If the new generation fails, select the previous known-working generation in the boot menu, unlock locally and restore the previous configuration before reinstalling. Keep its kernel, initrd, ESP entry and corresponding protected source until recovery has been verified. [Qualification commands](../CONTRIBUTING.md#maintainer-qualification)

To revoke one client, remove its label and rebuild the boot entries. Other verified IDs remain authorized. To rotate a server, provision a new dedicated identity at a new protected path and explicitly verify and re-enroll the new public ID on every client. Keep protected source files needed by corrected generations, subject to the historical-appender migration above. Older boot entries, initrd copies and backups can retain old identities and allowlists. Retire or restrict those copies as part of revocation while retaining a tested local recovery path.


## Separate production-network acceptance

Use a disposable EFI VM or dedicated lab machine with independent console access, its own encrypted root and swap and newly enrolled test identities. Keep a working local boot generation. The maintainer completed this gate with two installed stock systemd-boot guests using installation-time identity append. Production discovery, relay-backed submission and console recovery worked across the lab runs. The observations do not qualify Limine, UKIs, signed boot configurations, TPM provisioning or other credential paths. [Manual production-network record](../review/06-production-network.md)

On a native x86_64 Linux KVM host, the [reusable maintainer lab](LAB.md) builds
and installs this guest and provides the LAN, cellular, relay and local-console
commands for collecting the acceptance record.

1. Confirm local recovery on the lab machine. Configure stage-1 NIC drivers, networkd, DHCP or static routing and resolved. Use the default UDP listeners and public discovery. Omit the client `--direct-addr` option. Inspect the initrd configuration for the intended uplink, default route and DNS resolver. Verify the RTC or other early time source is suitable for TLS after a cold power-on.
2. Put the client on a different internet connection, for example a cellular uplink. Use ordinary outbound internet access on both sides, with no VPN, dedicated gateway or PeerUnlock port-forwarding rule. Independently compare the server public ID on the protected source with the enrolled client pin.
3. Cold-boot the locked machine through its installed bootloader. From the independent client run `peerunlock status <alias>`. Record the authenticated pending state and reported path. If discovery or relay setup fails, use console recovery and inspect the initrd networkd, resolved and PeerUnlock journals for interface readiness, DHCP, DNS and endpoint binding. Verify the configured discovery and relay names resolve and that outbound HTTPS/TLS to the selected relay works from the early-boot network. Record the observed clock and failure before changing the configuration. Stage-2 connectivity alone cannot qualify these prerequisites.
4. Run `peerunlock unlock <alias>` once and enter the disposable passphrase at its hidden prompt. Record the actual exit and diagnostic. Obtain a verified-target exit 0 in at least one complete run. Confirm the decrypted root's backing UUID, a known root file, active encrypted swap in `/proc/swaps`, `multi-user.target` and daemon termination at the local console. After an unknown result, inspect the machine independently before deciding on a fresh interaction.
5. Record versions, network conditions, startup and outcome timings, interaction count and observed direct or relay path in the review. Include a run on a network pair that actually needs a relay and shows that path in early boot. For the relay-backed run, retain non-payload flow metadata during the submission or use lab network policy that permits the required discovery and relay connections while preventing a direct peer path. Status and submission use separate connections and can take different paths.

## Initrd resource qualification

The enabled initrd service requests memory accounting, a hard **64 MiB (67,108,864 byte)** ceiling, zero service swap and group killing on cgroup OOM. This bounds memory charged to the daemon on a supporting unified cgroup v2 hierarchy. The password agent and cryptsetup have separate cgroups. Copies in the client, kernel and other services follow their respective memory policies.

Systemd restarts the service after abnormal failures, including an unexpected fatal signal or service-local OOM, with a five-second delay. The 60-second rate window admits three starts, including the initial start. Two rapid recoveries can exhaust the remaining admissions. Slower failures can span several windows. After a rejected start, remote unlocking can remain unavailable until an explicit later start or another boot. Use the independent console agent. Explicit stop, shutdown and switch-root cancel scheduled recovery.

A restarted daemon loads the configured identity, allowlist, target and trusted per-boot history. A status ID obtained before restart can be stale. A retired local publication stays spent even if delivery was interrupted. An interrupted submission with no valid result returns CLI exit 5. Check the machine independently before making a fresh interactive attempt. [Retirement and outcomes](SYSTEMD.md#outcomes-and-recovery)

Administrators can override individual defaults with ordinary assignments under `boot.initrd.systemd.services.peerunlock.serviceConfig` and `unitConfig`. A change to the ceiling, startup limits, parent slice, restart policy or KDF needs fresh qualification. Verify the stage-1 leaf's `memory.max`, `memory.swap.max` and `memory.oom.group`, controller enablement and ancestor limits on the deployed kernel and initrd. An absent controller or interface leaves that configuration unqualified.

The maintainer verified enforcement of the 64 MiB ceiling and independent console recovery after a service-local OOM on two installed profiles, a 2 GiB guest with 32 MiB Argon2id and a 4 GiB guest with 1 GiB Argon2id. Four manual production-network boots passed with the exported policy. Their highest service peak through termination was 6,950,912 bytes (6.63 MiB). The complete initrd, keyslot settings and concurrent memory demand determine the recovery reserve. Targeted remote denial remains possible. [Stage B qualification results](../review/10-sec-002-containment.md#stage-b-qualification-results)
