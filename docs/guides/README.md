# PeerUnlock user guides

PeerUnlock lets you type a LUKS passphrase on your desktop, laptop or Android phone while a NixOS server is waiting at its early-boot disk prompt. **Start with [Your first remote unlock](QUICKSTART.md)** if you have an encrypted server that you can already unlock at its console.

Command examples assume a POSIX-compatible shell, such as Bash or Zsh.

| To do this | Use this guide |
| --- | --- |
| Add PeerUnlock to an existing encrypted boot configuration | [NixOS server setup](NIXOS.md) |
| Install the desktop CLI | [With Nix](../../README.md#install-with-nix) or from a standalone archive for [Linux](LINUX.md) or [Apple Silicon macOS](MACOS.md) |
| Install the Android app, enroll a server and unlock | [Android user guide](https://github.com/peerunlock/peerunlock-android) |
| Pair another server, add or revoke a client, or connect by address | [Managing identities and connections](MANAGING-IDENTITIES.md) |
| Interpret a message or recover a locked machine | [Troubleshooting](TROUBLESHOOTING.md) |

## Qualified platforms

- **x86_64 NixOS server.** Installed EFI guests with encrypted root and swap and a physical server with encrypted root have completed remote unlock and independent console recovery. The installation guide uses a systemd initrd and stock systemd-boot. Generic Linux daemon installation is deferred.
- **Linux client.** Standalone x86_64 and aarch64 executables have run natively. ARM64 Linux qualification covers executable and host-side checks. Encrypted boot and physical ARM64 server deployment remain unqualified.
- **Apple Silicon client.** A standalone client has unlocked a physical NixOS server. Intel Macs are unsupported. Older macOS releases remain unqualified and notarization is deferred.
- **Android client.** The maintainer enrolled and unlocked two physical servers with the production-signed v0.1.0 app. [Android release](https://github.com/peerunlock/peerunlock-android/releases/tag/v0.1.0)

Match the booted daemon to the desktop CLI or the Android app’s bundled PeerUnlock library (v0.1.2 for Android v0.1.0). For development builds use the same source revision on both machines. The version string alone cannot distinguish historical development builds. [Platform qualification record](../../review/28-qualification-closure.md#platform-qualification-matrix)

## Who can see the passphrase?

You pin the server's public identity on your client. The server accepts requests only from clients whose public identities you have authorized. You enter the disk passphrase when you choose to unlock. PeerUnlock needs no LUKS passphrase in its configuration.

By default Iroh uses public services for discovery and connectivity. A connection can go directly between peers or through a public relay. You need neither a personal VPS nor a Tailscale account. Both the status check and the passphrase submission require end-to-end hybrid X25519 and ML-KEM-768 key establishment. Under the documented transport assumptions, a relay cannot decrypt the passphrase. Public services can observe connection metadata or become unavailable.

The endpoints authenticate with Ed25519, a classical signature scheme without post-quantum authentication. A stolen server private identity lets someone impersonate the enrolled server and ask for your passphrase. An authenticated connection cannot prove boot integrity. Unlock only a boot you expect, and keep independent local console recovery available. [Threat model](../THREAT-MODEL.md)
