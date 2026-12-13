<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/icons/logo-horizontal-on-dark.svg">
    <img alt="PeerUnlock" src="design/icons/logo-horizontal-on-light.svg" width="360">
  </picture>
</h1>

**Peer-to-peer remote disk unlocking at boot. No SSH, VPNs, port forwarding, or dedicated key servers.**

When a server restarts, you can check its status and enter its disk passphrase
from the desktop CLI or an enrolled Android phone before remote login is available.
Every unlock requires your approval. On eligible Android devices, you can
[use biometrics](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock)
to authorize each use of a saved passphrase.
The ordinary console prompt stays available if the network is down.

**[Quickstart](docs/guides/QUICKSTART.md) · [Desktop downloads](https://github.com/peerunlock/peerunlock/releases) · [Android app](https://github.com/peerunlock/peerunlock-android) · [Android downloads](https://github.com/peerunlock/peerunlock-android/releases)**

[NixOS server setup](docs/guides/NIXOS.md) · [Desktop installation](#install-and-configure) · [Security](#security) · [Troubleshooting](docs/guides/TROUBLESHOOTING.md) · [All guides](docs/guides/README.md)

## Unlock with the desktop CLI

Once you've paired a server (named `vault` here), check whether it's waiting
for a passphrase. The last column shows how the status check reached it.

```console
$ peerunlock status vault
vault	awaiting unlock	relay
$ peerunlock unlock vault
Unlock vault
Passphrase:
Target unlocked.
```

The terminal hides what you type. `Target unlocked.` means the daemon observed
the configured disk open. Check boot completion separately. An unreachable
server may already have finished booting. If delivery or the result is
uncertain, inspect the server independently before trying again. PeerUnlock
never automatically resends the passphrase. [Recovery](docs/guides/TROUBLESHOOTING.md)

## Platform support

PeerUnlock separates its platform-independent protocol and peer-to-peer
transport from each operating system's early-boot integration. The currently
qualified server runs x86_64 NixOS with a systemd initrd and a directly
backed LUKS2 volume.

| Platform | Client | Server |
| --- | --- | --- |
| Linux x86_64 | [Standalone CLI](docs/guides/LINUX.md) or [Nix](#install-with-nix) | [Qualified NixOS integration](docs/guides/NIXOS.md) |
| Linux ARM64 | [Standalone CLI](docs/guides/LINUX.md) or [Nix](#install-with-nix) | Daemon available. Server integration unqualified. |
| Apple Silicon macOS | [Standalone CLI](docs/guides/MACOS.md) or [Nix](#install-with-nix) | — |
| Android 11 or later (arm64-v8a and x86_64) | [Official app](https://github.com/peerunlock/peerunlock-android#download-and-install) | — |

## Install and configure

PeerUnlock is [experimental](SECURITY.md) before v1.0.0. Match the desktop
CLI or the Android app's **bundled native library** to the booted daemon
release. [Matching releases and platform limits](docs/guides/README.md#matching-releases) · [Upgrade and rollback](docs/guides/UPGRADING.md)

1. **Install a client and create its identity.** On desktop, install with
   [Nix](#install-with-nix) or verify the standalone archive for your platform
   against `SHA256SUMS`, then run `peerunlock init`. On Android,
   [verify and install the signed APK](https://github.com/peerunlock/peerunlock-android#download-and-install)
   and create an identity in the app.
2. **Authorize the client on your server.** Use a trusted channel to verify
   the public ID shown by `peerunlock id` or the app’s **Identity** screen.
   Add it to the server’s allowlist and [install the boot entry](docs/guides/NIXOS.md)
   with early networking enabled. Keep a known-good boot entry.
3. **Enroll the server on your client.** Verify the server’s public ID at
   its console, then pin it with **Add server** on Android or `peerunlock pair`
   on desktop. Test a console unlock with networking disconnected before your
   first remote boot. [Quickstart](docs/guides/QUICKSTART.md)

### Install with Nix

With flakes enabled, install the published desktop client from the official
[Nix distribution](https://github.com/peerunlock/peerunlock-nixos#install-the-client).

```sh
nix profile add github:peerunlock/peerunlock-nixos/v0.1.3#peerunlock
peerunlock --version
```

Expect `peerunlock 0.1.3`. Continue with [client enrollment](docs/guides/QUICKSTART.md#set-up-the-two-machines).
For declarative installs, see the
[NixOS and Home Manager examples](https://github.com/peerunlock/peerunlock-nixos#install-with-nixos-or-home-manager).

## Security

The client checks the server's pinned identity before prompting and again
before sending the passphrase. The server checks each client's identity
against its allowlist before accepting requests.

By default, peers use Iroh's public discovery and relay services. You
don't need to operate any dedicated infrastructure. Connections can be
direct or relayed. Both require end-to-end encryption with hybrid
post-quantum key establishment.

```mermaid
flowchart LR
    client[Desktop CLI or Android app] <-->|Direct| server[Server initrd]
    client <--> relay[Public relay] <--> server
```

Hybrid X25519 and ML-KEM-768 key establishment protects against
harvest-now, decrypt-later attacks. Under the [documented TLS and hybrid assumptions](docs/THREAT-MODEL.md),
recorded traffic stays confidential if either component remains secure.
Endpoint authentication uses classical Ed25519 signatures.

Public services can observe connection metadata or become unavailable.
A relay cannot read the passphrase. With a known, reachable UDP address,
you can [connect directly without discovery or relays](docs/guides/MANAGING-IDENTITIES.md#connect-to-a-known-address).

**Anyone who copies the server's private identity can impersonate it.**
The standard setup puts a plaintext copy in the initrd, readable offline
on unencrypted boot media. Authentication cannot prove boot integrity or
physical location. Unlock only a boot you expect.
[Revoke or replace an identity](docs/guides/MANAGING-IDENTITIES.md#revoke-or-replace-an-identity) · [Report a vulnerability](SECURITY.md)

## For developers

[Build and contribute](CONTRIBUTING.md) · [Protocol](docs/PROTOCOL.md) · [Roadmap](ROADMAP.md) · [Release notes](docs/releases/) · [Engineering and qualification records](review/)

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE), at your option.

Unless explicitly stated otherwise, contributions intentionally submitted for inclusion are dual licensed under these same terms, without additional terms or conditions.
