# PeerUnlock

**Peer-to-peer remote disk unlocking at boot. No SSH, VPNs, port forwarding, or dedicated key servers.**

When a server restarts, its disk passphrase prompt can appear before remote
login is available. PeerUnlock lets you answer that prompt from your laptop
during boot, without SSH, a VPN, port forwarding or a dedicated key server.
The ordinary console prompt stays available if the network is down.

**[GitHub Releases](https://github.com/peerunlock/peerunlock/releases) · [Quickstart: Your first remote unlock](docs/guides/QUICKSTART.md)**

## Unlock from your laptop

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

The qualified server uses a NixOS systemd initrd to unlock a directly backed
LUKS2 volume. [Server requirements](docs/guides/NIXOS.md) · [Platform limits](docs/releases/v0.1.0.md)

## Install and configure

1. **Install the client on your laptop.** Choose your platform's standalone
   archive from a published GitHub release and verify it against `SHA256SUMS`.
   Both the Linux and Apple Silicon clients run without Nix.
   [Linux installation](docs/guides/LINUX.md) · [Apple Silicon installation](docs/guides/MACOS.md)
2. **Configure PeerUnlock on your encrypted server.** Set up early networking,
   select your LUKS2 volume and authorize your laptop's verified public ID.
   Keep a known-good boot entry. [NixOS server setup](docs/guides/NIXOS.md)
3. **Pair the machines and unlock remotely.** Pin the server ID you verified
   at its console. Test a console unlock with networking disconnected before
   trying your first remote boot. [Quickstart](docs/guides/QUICKSTART.md)

PeerUnlock is experimental, with no stable compatibility guarantee before
v1.0.0. Use matching client and server releases.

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
    laptop[Laptop] <-->|Direct| server[Server initrd]
    laptop <--> relay[Public relay] <--> server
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
- [Roadmap](ROADMAP.md) describes the project’s scope and plans.

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE), at your option.

Unless explicitly stated otherwise, contributions intentionally submitted for inclusion are dual licensed under these same terms, without additional terms or conditions.
