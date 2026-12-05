# Managing identities and connections

Each laptop has a private client identity. Each server has a separate private early-boot identity. Two independent decisions control access. The laptop pins the server public ID under a local alias, and the server administrator allows the laptop public ID in the initrd. The LUKS passphrase belongs in neither configuration.

## Add a server to a laptop

On the laptop, `peerunlock id` shows the existing public ID. Run `peerunlock init` once for a new client. On the server, use the daemon's `id` command with the **same source path used at installation**, as shown in [server setup](NIXOS.md#prepare-the-private-identity-and-boot-storage). Exchange the full public IDs by a trusted channel such as the consoles. Discovery cannot verify an ID for you.

Choose an alias starting with a lowercase ASCII letter, with up to 32 lowercase letters, digits or hyphens in total. Here `vault` and `backup` are example names. At each `read`, paste the corresponding verified public ID and press Enter before continuing.

```sh
read -r server_id
peerunlock pair vault "$server_id"
read -r second_server_id
peerunlock pair backup "$second_server_id"
peerunlock list
```

Each `pair` changes only the local pins. A different ID for an existing alias requires explicit removal. To forget the local pin for `backup`, run `peerunlock unpair backup`. The server still has its own client allowlist.

The client private file is `$XDG_CONFIG_HOME/peerunlock/identity.key`, falling back to `$HOME/.config/peerunlock/identity.key`. The local pin table is `enrollment/servers.tsv` under the same PeerUnlock directory. Use `--identity-file PATH` to select a different private file and `--enrollment-dir DIR` to select a different pin directory. Changing the private file alone keeps the same pins. [Ownership, modes and backup](../IDENTITIES.md)

## Check a server or unlock it

| Command | What to look for |
| --- | --- |
| `peerunlock list` | Local alias and full server public ID. Works offline. |
| `peerunlock ping vault` | `Received Pong.` confirms an authenticated exchange. |
| `peerunlock status vault` | A pending disk request appears as `awaiting unlock`. |
| `peerunlock status` | One row per enrolled server, in alias order, with status and sampled path. |
| `peerunlock unlock vault` | Verify the displayed target, then type the LUKS passphrase once at the hidden prompt. |

Run `unlock` only for a boot you expect. A status check reserves no request. The client establishes a fresh authenticated connection to the same pinned identity for submission. A route shown for status can change. For the result and how to check that normal boot finished, see [the quickstart](QUICKSTART.md#test-recovery-then-try-a-remote-boot).

## Connect to a known address

When you know the server's numeric **initrd** IP and UDP port, supply them to any of the three network commands. Replace the documentation address below with the address assigned in stage 1 and adjust the default port if needed. A reachable direct UDP route in both directions is required.

```sh
peerunlock ping vault --direct-addr 192.0.2.10:61212
peerunlock status vault --direct-addr 192.0.2.10:61212
peerunlock unlock vault --direct-addr 192.0.2.10:61212
```

This uses the same pin, with public lookup and relay fallback disabled for that invocation. Quote an IPv6 socket address, for example `'[2001:db8::10]:61212'`. The default server also accepts direct connections. An administrator who configures `directOnly = true;` on the server must supply a reachable address to clients. [Listener options](../NIXOS.md#configure-udp-listeners)

## Authorize another laptop

On the new laptop, create its own identity and enroll the server. Verify the new client's public ID independently. Add a distinct label alongside the first in the server configuration. Substitute each laptop's actual verified public ID for its placeholder.

```nix
boot.initrd.services.peerunlock.authorizedPeers = {
  laptop = "FIRST_CLIENT_PUBLIC_ID";
  spare = "SECOND_CLIENT_PUBLIC_ID";
};
```

Rebuild and install the boot entry. The revised list takes effect when the server boots that initrd. Check the new laptop with `peerunlock ping vault` at the next disk prompt. [Install the boot entry](NIXOS.md#install-the-boot-entry)

## Revoke or replace an identity

- **Lost or compromised client.** Remove that client's entry from every affected server. For a replacement, create a fresh identity on a trusted laptop, verify its public ID and authorize it there. The enabled module needs at least one authorized client. Disable PeerUnlock if all access should be removed. Install and boot the revised configuration on each server. If replacing a key on the same trusted laptop, choose a fresh file, for example `peerunlock --identity-file "$HOME/.config/peerunlock/replacement.key" init`. Use that same `--identity-file` on subsequent `id`, `ping`, `status` and `unlock` commands.
- **Old boot generations.** A rebuild cannot revoke a client on a running old initrd, another bootable generation or a restored copy. Identify and retire or restrict entries, ESP copies and backups carrying the old allowlist. Keep a tested console recovery path throughout. Local `unpair` takes effect immediately on that laptop only.
- **Lost or compromised server identity.** Suspend remote submissions and use the local console. Generate a new dedicated seed on the trusted server using the [provisioning procedure](NIXOS.md#prepare-the-private-identity-and-boot-storage) with a **new protected filename**. Update `identityFile`, install and boot the new generation, and address copies holding the old seed. At the console verify the replacement public ID. On **every** laptop remove the old alias with `peerunlock unpair vault`, then run `read -r replacement_server_id`, paste the newly verified public ID and press Enter. Pair with `peerunlock pair vault "$replacement_server_id"` and check the pin with `peerunlock list`. If a passphrase may have been sent to an impersonator, treat it as exposed and use your local LUKS recovery and passphrase-change procedure.

An unexpected identity change is a reason to stop and check the server in person or via a trusted administrator. [Provisioning and rotation details](../NIXOS.md#rejected-installations-and-rotation)
