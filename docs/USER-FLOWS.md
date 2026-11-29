# User flows

Status: `init` and `id` are implemented for both binaries; see the
[identity reference](IDENTITIES.md) for storage, permissions
and `--identity-file`. The [README](../README.md#ping-between-two-machines)
describes the implemented `serve --authorized-peer` and `ping <server-id>` commands.
The remaining workflows, configuration and output below are
proposed behavior and illustrative interfaces.

PeerUnlock has two primary workflows: pair once, then unlock remotely when
needed. The first target is a Linux CLI and a LUKS-encrypted NixOS server with a
systemd initrd. See [the roadmap](../ROADMAP.md), [the protocol](PROTOCOL.md)
and [the threat model](THREAT-MODEL.md) for scope and security requirements.

## 1. Pairing

Pairing establishes mutual trust between a client and a server. It is performed
while the server is accessible through a trusted administrative channel, not
while it is waiting for disk decryption. Each device has its own persistent
cryptographic identity. Only public identities are exchanged; no LUKS
passphrases, private identity keys or addresses need to be exchanged.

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

For a NixOS installation, prefer declarative authorization. For example:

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

An imperative alternative for installations without declarative management
could be:

```sh
sudo peerunlockd authorize <client-public-id> --name laptop
```

These are alternative management approaches, not two mandatory steps. The MVP
should have one authoritative allowlist per installation. Imperative allowlist
management is optional if the NixOS integration already provides it.

### Enroll the server on the client

Verify the server's public identity through a trusted channel, then run:

```sh
peerunlock pair homeserver <server-public-id>
```

Example output:

```text
Server enrolled locally: homeserver
Endpoint ID: <server-public-id>
```

The local alias is a convenience, not a security identity. Enrollment pins the
server public key and does not imply that the server has authorized this client
or that the server is currently reachable. Do not silently replace an existing
pinned key or trust an identity returned by discovery. A duplicate alias with a
different identity requires explicit resolution.

There is no remote enrollment service in the initrd, no account registration
and no trust on first use. QR codes or pairing strings could simplify the
exchange later without changing the trust model.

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

## 2. Unlocking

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
NAME          ENDPOINT ID
homeserver    <server-public-id>
mediaserver   <server-public-id>
```

Status performs authenticated network requests. With no alias it checks enrolled
servers; with an alias it checks just that server. Requests must have bounded
timeouts so unreachable peers do not block the entire command indefinitely.

```text
$ peerunlock status
NAME          STATUS        CONNECTION
homeserver    Locked        Relay
mediaserver   Unreachable   -
```

| State | Meaning |
| --- | --- |
| Locked | Authenticated unlock daemon reports a pending request for the configured target. |
| Not awaiting unlock | Authenticated daemon reports no current pending request; this is not proof of successful boot. |
| Online (optional presence) | Authenticated post-boot presence service responds. |
| Unreachable | No authenticated response received within the timeout; actual machine state unknown. |
| Unauthorized | Authenticated server rejected the client, if this can be determined safely. |
| Identity mismatch | Remote identity could not be verified; do not send secrets. |

Direct or relay connectivity is informational and may change during a session.
Do not report cached state as current state or infer that an unreachable machine
is powered off or already unlocked. No public status or identity enumeration
interface is required.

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

## 6. Proposed command reference

| Client command | Purpose |
| --- | --- |
| `peerunlock init` | Initialize a persistent client identity. |
| `peerunlock id` | Display the client public identity. |
| `peerunlock pair <name> <id>` | Pin an explicitly verified server identity. |
| `peerunlock unpair <name>` | Remove local enrollment. |
| `peerunlock list` | List local enrollments without networking. |
| `peerunlock status [name]` | Check authenticated remote status. |
| `peerunlock unlock <name>` | Interactively unlock the configured target. |

| Server command | Purpose |
| --- | --- |
| `peerunlockd init` | Initialize a persistent server identity. |
| `peerunlockd id` | Display the server public identity. |
| `peerunlockd serve` | Run the early-boot unlock daemon. |
| `peerunlockd authorize <id> --name <name>` | Optional imperative authorization. |
| `peerunlockd revoke <id>` | Optional imperative revocation. |
| `peerunlockd list` | Optional display of authorized peers. |

The server service invocation and configuration for presence mode are deferred.
The names above are proposed UX, not a requirement to implement every management
command in the first release. Prefer declarative NixOS authorization initially.

## 7. MVP boundary

The MVP succeeds when an administrator can enroll a NixOS server and Linux
client, reboot the encrypted server, connect from a separate network, enter a
passphrase interactively and confirm actual disk unlocking. No dedicated VPN,
SSH service or key server should be required. Local unlocking remains available.

Build and test authenticated connectivity first, then the unlock protocol, then
initrd integration. Post-boot presence, stored unlocking keys, mobile clients,
Termux compatibility, additional discovery providers and alternate transports
are optional future work. They must not delay the core workflow.
