<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/icons/logo-horizontal-on-dark.svg">
    <img alt="PeerUnlock" src="design/icons/logo-horizontal-on-light.svg" width="360">
  </picture>
</h1>

**Peer-to-peer remote disk unlocking at boot. No SSH, VPNs, port forwarding, or dedicated key servers.**

When a server restarts, you can check its status and enter its disk passphrase
from the desktop CLI or an enrolled Android phone before remote login is available.
The ordinary console prompt stays available if the network is down.

**[Desktop releases](https://github.com/peerunlock/peerunlock/releases) · [Android app](https://github.com/peerunlock/peerunlock-android) · [Android releases](https://github.com/peerunlock/peerunlock-android/releases) · [Quickstart](docs/guides/QUICKSTART.md)**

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
the configured disk open. Boot can still fail later. If the result is uncertain,
PeerUnlock reports that and never automatically resends the passphrase.

## Platform support

| Platform | Client | Server |
| --- | --- | --- |
| Linux x86_64 | Standalone | Qualified NixOS integration |
| Linux ARM64 | Standalone | Daemon available. Server integration unqualified. |
| Apple Silicon macOS | Standalone | — |
| Android (arm64-v8a and x86_64) | [Official app and system requirements](https://github.com/peerunlock/peerunlock-android) | — |

The qualified server uses a NixOS systemd initrd to unlock a directly backed
LUKS2 volume. [Server requirements](docs/guides/NIXOS.md) · [Platform limits](docs/releases/v0.1.0.md)

## Install and configure

1. **Install a client and create its identity.** On Android, follow the app’s
   [installation and verification instructions](https://github.com/peerunlock/peerunlock-android#download-and-install).
   On desktop, install with Nix below or verify your standalone archive against
   `SHA256SUMS`, then run `peerunlock init`.
   [Linux installation](docs/guides/LINUX.md) · [Apple Silicon installation](docs/guides/MACOS.md)
2. **Authorize the client on your server.** Verify the public ID shown by
   the app’s Identity screen or by `peerunlock id`. Add it to the server’s
   allowlist and deploy the boot entry for your LUKS2 volume with early
   networking enabled. Keep a known-good boot entry. [NixOS server setup](docs/guides/NIXOS.md)
3. **Enroll the server on your client.** Verify the server’s public ID at
   its console, then pin it with **Add server** on Android or `peerunlock pair`
   on desktop. Test a console unlock with networking disconnected before your
   first remote boot. [Quickstart](docs/guides/QUICKSTART.md)

PeerUnlock is experimental before v1.0.0. Match the desktop CLI or the Android
app’s bundled PeerUnlock library to the booted daemon release. Android v0.1.0
and [v0.2.1](https://github.com/peerunlock/peerunlock-android/releases/tag/v0.2.1)
bundle PeerUnlock v0.1.2. Keep the v0.1.2 daemon if you rely on either app.
The [v0.1.3 native release](docs/releases/v0.1.3.md) is separate from the app.

### Install with Nix

`github:peerunlock/peerunlock-nixos` is the recommended Nix interface for
published releases. To install the v0.1.2 client on Linux or Apple Silicon,
use the distribution's version tag.

```sh
nix profile add github:peerunlock/peerunlock-nixos/v0.1.2#peerunlock
peerunlock --version
```

Expect `peerunlock 0.1.2`. For a declarative installation, pin the same
distribution input on both machines. It provides the client package and a
NixOS module that selects the matching prebuilt daemon. [NixOS and Home Manager examples](https://github.com/peerunlock/peerunlock-nixos#install-with-nixos-or-home-manager) · [Server setup](docs/guides/NIXOS.md#import-the-module)

For development, use the application flake at `github:peerunlock/peerunlock/<revision>`
or run `nix shell .#peerunlock` from its checkout. Build the client and daemon
from the same source revision. [Development instructions](CONTRIBUTING.md)

## Security

The client checks the server's pinned identity before prompting and again
before sending the passphrase. The server checks each client's identity
against its allowlist before accepting requests.

By default, the client uses Iroh's public discovery service to find the server.
The peers can connect directly or through a public relay.
Both paths require end-to-end encryption. A relay can see connection metadata
or interrupt the connection, but it cannot read the passphrase.

```mermaid
flowchart LR
    client[Desktop CLI or Android app] <-->|Direct| server[Server initrd]
    client <--> relay[Public relay] <--> server
```

Hybrid X25519 and ML-KEM-768 key establishment protects against
harvest-now, decrypt-later attacks. Under the documented TLS and hybrid
assumptions, captured traffic stays confidential if either component remains secure.
Endpoint authentication uses classical Ed25519 signatures. Anyone who copies
the server's private identity can impersonate it. Unlock only a boot you
expect, since authentication alone cannot verify boot integrity.
[Threat model](docs/THREAT-MODEL.md)

## Learn more

- [User guides](docs/guides/README.md) collect the installation and recovery instructions.
- [Managing identities and connections](docs/guides/MANAGING-IDENTITIES.md) covers pairing, revoking a client, and connecting by address.
- [Troubleshooting](docs/guides/TROUBLESHOOTING.md) explains client messages and local recovery.
- [Protocol](docs/PROTOCOL.md) describes what the client and daemon exchange.
- [Security reporting](SECURITY.md) explains how to report a vulnerability privately.
- [Contributing](CONTRIBUTING.md) covers building and testing PeerUnlock.
- [Android native archive](review/40-mobile-client-library.md#build-and-consume-the-archive) documents the libraries and Kotlin bindings for app developers.
- [Roadmap](ROADMAP.md) describes the project’s scope and plans.

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE), at your option.

Unless explicitly stated otherwise, contributions intentionally submitted for inclusion are dual licensed under these same terms, without additional terms or conditions.
