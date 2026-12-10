# User flows

The desktop CLI implements `init`, `id`, `pair`, `unpair`, `list`,
`ping <name-or-server-id>`, `status [name-or-server-id]` and `unlock <name-or-server-id>`. The daemon
implements `init`, `id` and `serve --authorized-peer CLIENT_ID`. For a runnable two-machine example,
see the [two-machine procedure](../CONTRIBUTING.md#ping-between-two-machines). The [NixOS initrd guide](NIXOS.md) covers early-boot setup. Post-boot presence remains future work. See the [systemd backend](SYSTEMD.md) for runtime disk unlocking.

PeerUnlock has two primary workflows: pair once, then unlock remotely when
needed. Use the desktop CLI or Android app with a LUKS-encrypted NixOS server
with a systemd initrd. The examples below use the CLI. For the phone workflow,
see [Android enrollment and unlocking](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock). See [the roadmap](../ROADMAP.md), [the protocol](PROTOCOL.md)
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

For a manually started daemon, repeat `--authorized-peer CLIENT_ID` for each verified client. In the initrd, set `boot.initrd.services.peerunlock.authorizedPeers` to a mapping of labels to verified public IDs. Rebuild the boot entry after changing the list. The module requires a target and a separately provisioned dedicated server identity. [NixOS configuration](NIXOS.md)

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

## 2. Unlocking

```sh
peerunlock unlock homeserver
peerunlock unlock "$server_id" --direct-addr 192.0.2.10:61212
```

Use the enrolled name alone for ordinary internet access. When the stage-1 IP and port are known, `--direct-addr` on ping, status or unlock selects direct UDP without public lookup or relay fallback. This also works through an existing routed VPN or subnet router. For IPv6, quote the socket address, for example `peerunlock status homeserver --direct-addr '[fd12:3456::10]:61212'`. Enrollment and the expected server ID are identical on either path. [Server options and examples](NIXOS.md#configure-udp-listeners)

The client resolves one target, verifies the server identity and the negotiated
`X25519MLKEM768` group, queries status and closes that connection. A failed
check stops the command before the prompt. An unconfigured daemon reports `status unavailable`, and the client exits before prompting. A locally configured systemd backend reports an eligible pending request.

Run `unlock` in the foreground on a local terminal or an SSH session with an
allocated PTY. After an awaiting response, the CLI verifies hidden input,
then displays the enrolled alias and passphrase prompt on the terminal supplying
stdin. An explicit ID is displayed as the first 12 and last 8 lowercase hex digits
of the authenticated ID, separated by three dots. Both connections use the full pin.

```text
$ peerunlock unlock home
Unlock home
Passphrase:
Target unlocked.
```

Redirecting stderr to a file or pipe captures diagnostics.
The prompt and its closing newline stay on the input terminal. Results still
use stdout or stderr according to the exit status.

Stdin must be readable and its foreground terminal node must allow reopening
for both reading and writing. The CLI uses that one open descriptor throughout
entry. Interactive stderr must use the same foreground device node. For
example, with stdin on a PTY slave, redirecting stderr to `/dev/tty` is
unsupported even if it reaches the same screen. A different terminal on stderr,
a PTY master on stdin, a background job or a detached process fails before
the prompt.

Enter 1–255 bytes. Spaces, tabs and non-UTF-8 bytes are preserved. Enter
(CR or LF) completes entry. Backspace or DEL removes one byte. Ctrl-C and
Ctrl-D cancel. An overlong entry is rejected in full. Pipes, redirected
files, arguments and environment variables cannot supply the passphrase.
On completion or cancellation the CLI restores the saved settings and flushes
pending input. A hangup during entry aborts submission. Loss of the terminal
or an uncatchable kill can prevent restoration.

The client dials the same verified ID again and checks the negotiated group
on this second connection before sending the passphrase. Successful hybrid
verification is silent on both connections. Changes to enrollment during
entry cannot redirect it. The daemon independently checks authorization and
the current request. Multiple clients may have seen the same ID. At most one
can submit an accepted attempt for it. Status and passphrase entry reserve
nothing. Another eligible submission can receive a busy rejection while the
daemon observes an earlier handoff. A fresh password request requires a new
invocation and fresh input. Cancellation after submission cannot recall an
attempt. If an outcome is unknown, check locally before deciding what to do.

| Unlock exit | Meaning |
| --- | --- |
| 0 | The daemon observed the configured target open. The cause and boot completion are unknown. |
| 1 | Before submission, status, authorization, input, setup or connection failed, or there was no eligible remote unlock request. |
| 2 | Invalid command syntax. |
| 4 | The server rejected the submission. Its message distinguishes a stale ID, no eligible remote request, temporary backend contention, local failure and a NUL byte unsupported by systemd. |
| 5 | An authenticated Unknown result prints `Unlock could not be confirmed.` If submission may have begun and the client lacks a valid result, it prints `No valid reply. Passphrase delivery and unlock are unconfirmed.` |
| 7 | A new password request is pending. Start a fresh interaction if appropriate. |

Exit 3 belongs to aggregate `status` when some queries succeed and others fail.

A copied server identity can impersonate the enrolled peer. Authentication alone
cannot establish physical safety or boot integrity. Keep local console recovery
available.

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
| not awaiting unlock | An available backend observed no submittable request. |
| status unavailable | The daemon lacks a reliable local observation. This includes an unconfigured backend. |
| unreachable / timed out | The client could not obtain a response. Machine state is unknown. |
| unauthorized | The authenticated daemon denied stream admission. |
| server identity verification failed | The client could not verify the expected server identity. |
| required peer key exchange X25519MLKEM768 could not be verified | The client rejected the connection before sending a request. Use matching client and daemon builds. |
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
| Incorrect passphrase | Systemd may issue a fresh prompt. The daemon reports the new request or an inconclusive outcome if the target remains locked. |
| Unreachable server | Report failure to reach the server; do not prompt for a secret. |
| Unauthorized client | Reject the request without accepting a secret. |
| Wrong server identity | Abort; never silently accept the new identity. |
| No eligible remote unlock request | Exit before prompting if seen at status, or report rejection if eligibility changed during entry. A retired publication can still be visible locally. |
| Direct connection unavailable | Use encrypted relay fallback when available. |
| Local or concurrent remote unlock | Report the observed target or request state. A verified mapping can result from an independent console answer. |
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
| `peerunlock unlock <name-or-server-id>` | Submit one interactive passphrase for the observed request. |
| `peerunlock status [name-or-server-id]` | Query one server or all enrollments for a pending request. |

| Implemented server command | Purpose |
| --- | --- |
| `peerunlockd init`, `peerunlockd id` | Create or display the server public identity. |
| `peerunlockd serve --authorized-peer <client-id>` | Handle authenticated requests with a startup allowlist. Add the three local [target options](SYSTEMD.md) to enable systemd submission. |


## 7. MVP boundary

The MVP succeeds when an administrator can enroll a NixOS server and Linux
client, reboot the encrypted server, connect from a separate network, enter a
passphrase interactively and confirm actual disk unlocking. No dedicated VPN,
SSH service or key server should be required. Local unlocking remains available.

Build and test authenticated connectivity first, then the unlock protocol, then
initrd integration. Post-boot presence, stored unlocking keys, iOS support,
Termux compatibility, additional discovery providers and alternate transports
are optional future work. They must not delay the core workflow.
