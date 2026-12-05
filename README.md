# PeerUnlock

PeerUnlock lets you unlock a LUKS-encrypted server during boot from your laptop,
without SSH, a VPN, port forwarding, or a personal key server.

If your server restarts while you're away, it can sit at the disk passphrase
prompt before its usual remote login service starts. PeerUnlock runs in the
NixOS early boot environment (the initrd) and lets you answer that prompt from
another network. You decide when to enter the passphrase. The ordinary console
prompt stays available if the network is down.

**[Quickstart: Your first remote unlock](docs/guides/QUICKSTART.md)**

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

| Platform | Executables | Server integration |
| --- | --- | --- |
| x86_64 Linux | Client and daemon | Qualified on NixOS with LUKS2 root, stock EFI systemd-boot and a separate systemd initrd |
| ARM64 Linux | Client and daemon | Server integration has not been qualified |
| Apple Silicon macOS | Client only | — |

ARM64 Linux guests that report a Neoverse V1, V2 or V3 CPU must expose SHA3
instructions. [Linux CPU requirements](docs/guides/LINUX.md)

## Install and configure

**v0.1.0 is experimental.** Keep a known-good boot entry and test a local
console unlock before relying on remote access.

1. On your laptop, run `nix shell .#peerunlock` from a trusted checkout to
   put the client on your PATH for that shell. The installation guides also
   explain how to verify and install standalone archives once v0.1.0 is published.
   [Linux installation](docs/guides/LINUX.md) · [Apple Silicon installation](docs/guides/MACOS.md)
2. Create a separate identity on each machine and verify the public IDs at
   their respective consoles. On the server, configure early networking, select
   the existing LUKS2 volume, and authorize your laptop's public ID. Use the
   same PeerUnlock revision on your laptop and in the booted initrd.
   [NixOS server setup](docs/guides/NIXOS.md)
3. Pin the verified server ID on your laptop, then test a console boot with
   networking disconnected before you try a remote unlock.
   [Pairing and first boot](docs/guides/QUICKSTART.md)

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

The peers establish session keys using hybrid X25519 and ML-KEM-768.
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

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE), at your option.

Unless explicitly stated otherwise, contributions intentionally submitted for inclusion are dual licensed under these same terms, without additional terms or conditions.
