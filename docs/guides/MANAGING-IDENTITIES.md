# Managing identities and connections

Give each client its own private identity and each server a separate
early-boot identity. The server **authorizes** a client public ID. The
client **pins** the server public ID, saving it for comparison on every
connection. You need both steps and a [matching release](README.md#matching-releases).
Discovery cannot verify an ID for you.

## Add a server

1. Get your existing client public ID with `peerunlock id` or **Identity**
   on Android. Have the administrator verify it through a trusted channel
   and [authorize it on the new server](#authorize-another-client).
2. At the server console, check the daemon's `id` using the
   [configured identity source](NIXOS.md#prepare-the-private-identity-and-boot-storage).
   Compare the full public ID with the one you received.
3. [Enroll the verified server](QUICKSTART.md#3-enroll-the-server-on-the-client)
   under a new name, such as `backup`. Desktop names start with a lowercase
   ASCII letter and contain up to 32 lowercase ASCII letters, digits or
   hyphens. Check the saved ID, then check status at the next disk prompt.

Running `peerunlock unpair backup` or removing a server on Android only
changes the local enrollment. The server still authorizes that client.

## Authorize another client

Use the existing client identity or [create one on a new device](QUICKSTART.md#1-install-a-client-and-create-its-identity).
Verify the new public ID independently. Add it under a distinct label in the
existing server allowlist. Keep the other clients that should retain access.

```nix
boot.initrd.services.peerunlock.authorizedPeers = {
  laptop = "FIRST_CLIENT_PUBLIC_ID";
  phone = "SECOND_CLIENT_PUBLIC_ID";
};
```

Replace both placeholders with the verified IDs. [Install the boot entry](NIXOS.md#install-the-boot-entry)
and [enroll the server on the new device](QUICKSTART.md#3-enroll-the-server-on-the-client).
At the next boot into that entry, confirm the new client sees `awaiting unlock`
while the console is waiting for the passphrase.

## Check a server or unlock it

| Command | What to look for |
| --- | --- |
| `peerunlock list` | Local alias and full server public ID. Works offline. |
| `peerunlock ping vault` | `Received Pong.` confirms an authenticated exchange. |
| `peerunlock status vault` | A pending disk request appears as `awaiting unlock`. |
| `peerunlock status` | One row per enrolled server, in alias order, with status and sampled path. |
| `peerunlock unlock vault` | Verify the displayed target, then type the LUKS passphrase once at the hidden prompt. |

Run `unlock` only for a boot you expect. A status check reserves no request. The client establishes a fresh authenticated connection to the same pinned identity for submission. A route shown for status can change. For the result and how to check that normal boot finished, see [the quickstart](QUICKSTART.md#test-recovery-then-try-a-remote-boot).

## Revoke or replace an identity

**Stop remote unlocks on an unexpected identity change.** Use a trusted
console and verify what changed before sending another passphrase.

### Lost or compromised client

1. Remove its public ID from **every** affected server. If necessary,
   [authorize a replacement](#authorize-another-client) with a fresh identity
   on a trusted device. The enabled module requires at least one client.
   [Disable PeerUnlock](NIXOS.md#disable-peerunlock) to remove all access.
2. [Install and boot the revised entry](NIXOS.md#install-the-boot-entry).
   Check the deployed allowlist against the remaining verified IDs.
   A rebuild cannot change a running initrd.
3. [Restrict older copies](#secure-old-boot-entries) on each server.
   Revocation cannot invalidate a disk passphrase. If it may have been
   exposed, including through a compromised phone with a saved credential,
   follow your local LUKS passphrase-change procedure for every affected volume.

For a new identity on the same trusted desktop, select a fresh protected file
with `peerunlock --identity-file "$HOME/.config/peerunlock/replacement.key" init`.
Use that `--identity-file` with all subsequent commands. The existing server
pins remain in place.

For a [lost or compromised phone](https://github.com/peerunlock/peerunlock-android#troubleshooting-and-recovery),
revoke the old ID even if you can no longer access it.

### Lost or compromised server identity

1. On the trusted server, [provision a new identity](NIXOS.md#prepare-the-private-identity-and-boot-storage)
   at a **new protected filename**. Update `identityFile` or replace the
   [external credential](../NIXOS.md#provision-and-enroll). If boot media
   was exposed, address that exposure before installing the replacement.
2. Install and boot the new entry, verify local recovery and
   [secure old boot entries](#secure-old-boot-entries). Verify the new public
   ID at the console and share it through a trusted channel.
3. On **every desktop**, run `peerunlock unpair vault` for the affected
   alias and [pair the verified replacement](QUICKSTART.md#3-enroll-the-server-on-the-client).
   On **Android**, [replacing the pinned ID](https://github.com/peerunlock/peerunlock-android#troubleshooting-and-recovery)
   removes the saved passphrase. Compare the old and new IDs before
   replacement and confirm each new pin before using it.
4. If a passphrase might have reached an impersonator, treat it as exposed.
   Change it locally on all affected volumes and keep independent recovery.

### Secure old boot entries

Retire or restrict older generations, EFI partition copies and backups that
retain a revoked allowlist or private identity. Keep a tested local recovery
path. Some generations still need their original protected source file during
installation. [Rotation and retention details](../NIXOS.md#rejected-installations-and-rotation)

## Connect to a known address

When you know the server's numeric **initrd** IP and UDP port, supply them to any of the three network commands. Replace the documentation address below with the address assigned in stage 1 and adjust the default port if needed. A reachable direct UDP route in both directions is required.

```sh
peerunlock ping vault --direct-addr 192.0.2.10:61212
peerunlock status vault --direct-addr 192.0.2.10:61212
peerunlock unlock vault --direct-addr 192.0.2.10:61212
```

On Android, the [direct address](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock)
applies to the enrolled server until you clear it to restore discovery and relays.

The CLI uses the same pin, with public lookup and relay fallback disabled for that invocation. Quote an IPv6 socket address, for example `'[2001:db8::10]:61212'`. The default server also accepts direct connections. An administrator who configures `directOnly = true;` on the server must supply a reachable address to clients. [Listener options](../NIXOS.md#configure-udp-listeners)

## Desktop identity files

The client private file is `$XDG_CONFIG_HOME/peerunlock/identity.key`, falling
back to `$HOME/.config/peerunlock/identity.key`. The local pin table is
`enrollment/servers.tsv` under the same PeerUnlock directory. Use
`--identity-file PATH` for a different private file and `--enrollment-dir DIR`
for a different pin directory. Protect the files and any backups.
[Ownership, modes and backup](../IDENTITIES.md)
