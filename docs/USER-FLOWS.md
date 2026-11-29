# User flows

The client implements `init`, `id`, `pair`, `unpair`, `list`,
`ping <name-or-server-id>` and `status [name-or-server-id]`. The daemon
implements `init`, `id` and `serve --authorized-peer CLIENT_ID`. For a runnable two-machine example,
see the [README](../README.md#ping-between-two-machines). Early boot,
unlock and presence below describe future behavior.

PeerUnlock has two primary workflows: pair once, then unlock remotely when
needed. The first target is a Linux CLI and a LUKS-encrypted NixOS server with a
systemd initrd. See [the roadmap](../ROADMAP.md), [the protocol](PROTOCOL.md)
and [the threat model](THREAT-MODEL.md) for scope and security requirements.

## 1. Pairing

Enrollment pins a server public ID on the client. Independently, the server's
administrator authorizes client public IDs. Verify both public IDs through a
trusted out-of-band administrative channel. Private identity keys and disk
secrets stay on their respective machines.

### Create the server identity

On the running server:

```sh
sudo peerunlockd init
sudo peerunlockd id
```

The server identity must persist across boots and be made available to the
initrd. Identity generation must be explicit and must not silently overwrite
an existing identity. The public ID should be easy to copy.

The daemon must support loading an externally provisioned identity. A plaintext
file-based identity is sufficient for initial development but may be extracted
by an attacker with physical access to the boot environment. Hardware-backed
credential storage is recommended where available.

If the configured identity cannot be loaded, remote unlocking must remain
unavailable. Local console unlocking must continue to work.

### Create the client identity

On the laptop:

```sh
peerunlock init
peerunlock id
```

A client identity can be used to pair with multiple servers. Its private key
remains on the client, in a user-private configuration location with restrictive
permissions. Initialization is needed only once per client installation.

### Authorize the client on the server

Today, start `peerunlockd serve --authorized-peer CLIENT_ID`, repeating the
option for each verified client. Restart with the revised list to revoke a
client. The future NixOS module will provide persistent declarative authorization:

```nix
# Proposed module interface
boot.initrd.services.peerunlock = {
  enable = true;
  authorizedPeers = {
    laptop = "<client-public-id>";
  };
};
```

Rebuild the system and its initrd so the authorization takes effect. Configure
server identity provisioning separately; do not put secret key material into
Nix expressions or the Nix store. The actual module and provisioning interface
remain to be designed.

### Enroll the server on the client

Verify the server's public identity through a trusted channel, then run:

```sh
peerunlock pair homeserver <server-public-id>
```

Pairing is local and works offline, even before client identity initialization.
Aliases match `[a-z][a-z0-9-]{0,31}`. Repeating a pair with the same pin
succeeds. A different ID requires explicit removal and re-enrollment.

Use `peerunlock ping homeserver` to authenticate the pinned ID and exchange
Ping/Pong. An explicit verified ID can also be supplied to `ping` in hex or
base32. An unknown name fails locally. Discovery supplies reachability only.

The default pin file is `$XDG_CONFIG_HOME/peerunlock/enrollment/servers.tsv`
(or `$HOME/.config/peerunlock/enrollment/servers.tsv`). Use `--enrollment-dir`
to select a different directory. Selecting another `--identity-file` uses
the same pins. See [identity and enrollment storage](IDENTITIES.md).

### Revocation and rotation

- Removing a server from a client with `peerunlock unpair homeserver` removes
  only that client's local enrollment. It does not revoke server authorization.
- To revoke a lost client, remove its public ID from the server allowlist and
  deploy the updated configuration to all boot environments that remain usable.
- Rotating a server identity requires explicit re-enrollment on each client.
- Rotating a client identity requires authorizing the replacement and revoking
  the old identity on each server.
- Older NixOS generations or copied initrds may retain stale allowlists; updating
  the current configuration does not revoke credentials in those copies.
- Keep local console access and LUKS recovery credentials available.

## 2. Unlocking (proposed)

The server starts networking and the unlock daemon during early boot. Its
configured LUKS target remains locked until an authorized administrator supplies
an appropriate passphrase. The local console prompt remains available.

From another network, the administrator runs:

```sh
peerunlock unlock homeserver
```

Example successful interaction:

```text
Connecting to homeserver...
Enrolled peer identity verified.
Connected via relay (end-to-end encrypted).
Server is waiting for disk decryption.

LUKS passphrase:
Disk successfully unlocked.
Boot may now continue.
```

The client resolves the pinned endpoint using Iroh and connects directly or
through a relay as available. Discovery is not a source of trust. The client
verifies the pinned server identity and the server authorizes the client
identity before processing application requests. The client obtains the current
unlock request before prompting for a passphrase.

Passphrase input is interactive and hidden. The passphrase is never supplied as
an argument, passed through an environment variable, logged, saved or cached.
It is sent over the authenticated, encrypted connection for the current pending
request. The daemon delivers it to the local unlocking mechanism, without
allowing the client to select arbitrary devices, paths or commands.

The daemon must verify the actual configured device's unlock result before
reporting success. Delivery to a password agent, disappearance of a request or a
lost connection is not sufficient evidence of successful decryption. The
unlock-mode daemon terminates before switching root. The result might not reach
the client if boot advances first; this is an unknown result, not a success.

If an unprotected server identity has been copied, an impersonator may
successfully authenticate as the enrolled peer. Identity verification
alone does not eliminate this risk.

Unlock success is not confirmation that the whole operating system finished
booting. An optional post-boot presence service could provide that additional
signal (see below).

An authenticated server identity is not proof of its physical location or boot
integrity. Do not submit a passphrase to a machine suspected to be stolen or
compromised. Secure Boot does not make an initrd identity secret.

## 3. Listing servers and checking status

Listing is a local operation and works without network access:

```text
$ peerunlock list
homeserver	<server-public-id>
mediaserver	<server-public-id>
```

Use `peerunlock status homeserver` for an enrolled server, or supply an
explicit verified endpoint ID. With no argument, status queries all pins and
prints the results in alias order. An empty store prints `No enrolled servers.`
without loading a client identity. Status never prompts for a passphrase.

```text
$ peerunlock status
homeserver	status unavailable	direct
mediaserver	connection or request timed out	-
```

| Status or error | Meaning |
| --- | --- |
| awaiting unlock | The authenticated daemon reports a current local request. |
| not awaiting unlock | An available backend observed no pending request. |
| status unavailable | The daemon lacks a reliable local observation. This is the normal daemon's response today. |
| unreachable / timed out | The client could not obtain a response. Machine state is unknown. |
| unauthorized | The authenticated daemon denied stream admission. |
| server identity verification failed | The client could not verify the expected server identity. |
| invalid or unsupported protocol response | Peer protocol negotiation or the response encoding, type or completion failed validation. |
| interrupted / authenticated connection failed | The exchange ended without a valid response or a more specific diagnosis. |

At most four queries run concurrently. Bind and dial each allow 20 seconds.
The request and response share a 5-second exchange deadline on each side.
The path column samples Iroh's selected path after a valid response. A dash
means a path observation is unavailable. Status supplies no post-boot or
verified disk state.

Exit codes are 0 for all valid responses or an empty store, 1 for local failure
or no valid responses, 2 for argument-parser errors and 3 for mixed results.
An authenticated `status unavailable` counts as a valid response.

## 4. Failure and recovery

| Situation | Expected behavior |
| --- | --- |
| Incorrect passphrase | Report a confirmed failure; allow a fresh interactive attempt subject to limits. |
| Unreachable server | Report failure to reach the server; do not prompt for a secret. |
| Unauthorized client | Reject the request without accepting a secret. |
| Wrong server identity | Abort; never silently accept the new identity. |
| No pending unlock request | Do not prompt for a passphrase. |
| Direct connection unavailable | Use encrypted relay fallback when available. |
| Local or concurrent remote unlock | Recheck the target/request; do not claim this attempt unlocked it without evidence. |
| Disconnect after submission | Report unlock result unknown; do not automatically resend the passphrase. |
| Already online (presence enabled) | Report no remote unlock available; do not prompt for a secret. |
| Remote unlocking unavailable | Preserve normal local console unlocking and recovery. |

Use bounded requests, serialized unlock attempts, and request-specific state to
prevent stale submissions. Keep diagnostic output free of secrets. Cancellation
before secret submission must not initiate an unlock. Cancellation after submission
does not guarantee that an in-progress unlock attempt will stop. If the result cannot
be determined, report it as unknown. See the protocol document for detailed wire
semantics as they are specified.

## 5. Optional post-boot presence

This is a proposed extension, not an MVP acceptance criterion. An initrd-only
daemon cannot distinguish a running machine from one that is powered off or
otherwise unreachable once the daemon stops. An optional presence service
provides positive evidence of reachability after normal boot.

### Operating modes

| | Unlock mode | Presence mode |
| --- | --- | --- |
| Lifecycle | Early boot, in initrd | Normal system, after a defined boot milestone |
| Identity | Persistent server identity | Same enrolled server identity |
| Authorization | Explicit client allowlist | Same authorization policy |
| Operations | Status and configured disk unlock | Status only |
| Privileges | Only what local unlocking requires | Unprivileged, no disk-unlock or password-agent access |
| Default | Enabled when remote unlock configured | Disabled; opt-in |

The unlock instance must stop before the presence instance starts. Do not run
two live instances sharing an identity. Provide the normal-system service with
its own restricted access to the identity; do not copy the client's private key
or any LUKS secret. Presence mode must have no usable unlock handler, and must
reject unlock requests without consuming a secret payload. It must not expose a
shell, arbitrary commands, file access or forwarding. Use only the shared code
needed for authenticated status requests.

The existing status protocol should be able to express that no unlock operation
is available, leaving room for an online/presence state. Detailed capability and
version semantics should be defined in the protocol specification before
implementation. Presence support should not complicate the initrd daemon.

Example status with presence enabled:

```text
$ peerunlock status
NAME          STATUS        CONNECTION
homeserver    Locked        Relay
mediaserver   Online        Direct
backupserver  Unreachable   -
```

Example invocation against the running server:

```text
$ peerunlock unlock mediaserver
Server identity verified.
Server is online. No remote unlock required.
```

Example NixOS configuration (proposed, not implemented):

```nix
services.peerunlock.presence.enable = true;
```

The boot milestone should be defined by service ordering and documented; Online
means the authenticated presence service is reachable, not that every service
is healthy. Because the same boot-visible identity is used, it is not proof of
physical safety, boot integrity or remote attestation.

A later convenience option could be `peerunlock unlock homeserver --wait`,
which waits for an authenticated presence response from the same server after
an unlock attempt, with a bounded timeout. If presence is observed but the
unlock result was lost, report those facts separately. A presence timeout is
not evidence that decryption failed. This option is meaningful only for servers
with presence enabled and does not belong in the initial MVP.

Sharing an identity between unlock and presence modes extends the
identity's exposure to the normal running system. The presence service
must protect its identity material, and compromise of that identity
must be treated as compromise of the server's unlocking identity.

The identity-sharing design should be reviewed before implementing
presence mode.

## 6. Command reference

| Implemented client command | Purpose |
| --- | --- |
| `peerunlock init`, `peerunlock id` | Create or display the client public identity. |
| `peerunlock pair <name> <server-id>` | Pin an independently verified server identity. |
| `peerunlock unpair <name>` | Remove one local enrollment. |
| `peerunlock list` | List enrollments offline in alias order. |
| `peerunlock ping <name-or-server-id>` | Authenticate the expected server and request Pong. |
| `peerunlock status [name-or-server-id]` | Query one server or all enrollments for a pending request. |

| Implemented server command | Purpose |
| --- | --- |
| `peerunlockd init`, `peerunlockd id` | Create or display the server public identity. |
| `peerunlockd serve --authorized-peer <client-id>` | Serve Ping and status with an explicit startup allowlist. |

`unlock` is a future client command.

## 7. MVP boundary

The MVP succeeds when an administrator can enroll a NixOS server and Linux
client, reboot the encrypted server, connect from a separate network, enter a
passphrase interactively and confirm actual disk unlocking. No dedicated VPN,
SSH service or key server should be required. Local unlocking remains available.

Build and test authenticated connectivity first, then the unlock protocol, then
initrd integration. Post-boot presence, stored unlocking keys, mobile clients,
Termux compatibility, additional discovery providers and alternate transports
are optional future work. They must not delay the core workflow.
