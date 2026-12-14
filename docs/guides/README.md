# PeerUnlock user guides

[Start with your first remote unlock](QUICKSTART.md) if you already unlock
your encrypted NixOS server at its console. For an existing deployment, pick
the task you need below.

The POSIX shell examples assume Bash or a compatible shell.

| I want to… | Guide |
| --- | --- |
| Set up a server | [NixOS server setup](NIXOS.md) |
| Install just the desktop client | [Nix](https://github.com/peerunlock/peerunlock-nixos#install-the-client) · [Linux archive](LINUX.md) · [Apple Silicon archive](MACOS.md) |
| Install the Android app | [Download and install](https://github.com/peerunlock/peerunlock-android#download-and-install) · [Verify the signing identity](https://github.com/peerunlock/peerunlock-android#verify-the-signing-identity) · [Enroll and unlock](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock) |
| Add another device | [Authorize a client](MANAGING-IDENTITIES.md#authorize-another-client) · [Enroll a server](MANAGING-IDENTITIES.md#add-a-server) |
| Update or revert an installation | [Upgrade and roll back](UPGRADING.md) |
| Recover from a failed unlock | [Troubleshooting and local recovery](TROUBLESHOOTING.md) |
| Respond to a lost device or exposed key | [Revoke or replace an identity](MANAGING-IDENTITIES.md#revoke-or-replace-an-identity) |

## Matching releases

Use this set for a new installation. For an existing server, ask the
administrator which daemon release is in the **booted** entry.

| Component | Release | What to use |
| --- | --- | --- |
| PeerUnlock | [v0.1.3 downloads](https://github.com/peerunlock/peerunlock/releases/tag/v0.1.3) | Desktop CLI and server daemon from the same release |
| peerunlock-nixos | [v0.1.3 distribution](https://github.com/peerunlock/peerunlock-nixos/tree/v0.1.3) | Prebuilt packages and the matching NixOS module |
| PeerUnlock for Android | [v0.2.2 downloads](https://github.com/peerunlock/peerunlock-android/releases/tag/v0.2.2) | Signed APK with bundled native library **0.1.3** |

The Android app has its own version number. Match `mobile_library_version`
in the app release's `build.json` to the daemon. The `peerunlock-mobile`
archive in the desktop release is for app developers. If your devices use
different native releases, use the console until you can update them together.

## Qualified platforms

- **Server** — x86_64 NixOS with a systemd initrd and one directly backed
  LUKS2 mapping that asks for a passphrase. The standard guide covers stock
  EFI systemd-boot with a separate initrd. The optional Limine setup below
  has a narrower scope. An ARM64 daemon package exists, but ARM64 encrypted
  boot and generic Linux server installations remain unqualified.
- **Desktop** — Linux x86_64 and ARM64, or Apple Silicon macOS. Check the
  [Linux CPU limits](LINUX.md) and [macOS requirements](MACOS.md).
- **Android** — Android 11 (API 30) or later, `arm64-v8a` or `x86_64`,
  including for manual passphrase entry.

## Advanced setup and security

- [Direct connections without discovery or relays](MANAGING-IDENTITIES.md#connect-to-a-known-address) · [Wi-Fi in early boot](../NIXOS.md#wireless-networking-in-the-initrd)
- [Encrypted swap](../NIXOS.md#encrypted-root-and-swap) · [Boot notifications](../NIXOS.md#optional-ntfy-boot-notification)
- [External identities](../NIXOS.md#provision-and-enroll) · [Limine Secure Boot and TPM2 on NixOS 26.11](../NIXOS.md#tpm-backed-runtime-credentials-on-limine)
- [Security overview](../../README.md#security) · [Threat model](../THREAT-MODEL.md) · [Technical NixOS reference](../NIXOS.md)
