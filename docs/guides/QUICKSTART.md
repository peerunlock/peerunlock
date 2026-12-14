# Your first remote unlock

Start with an [eligible server and client](README.md#qualified-platforms).
For a new server setup, allow two reboots with someone at the console.
**Before changing anything**, unlock locally and keep a known-good boot
entry, recovery media and independent LUKS recovery credentials available.

If someone else manages the server, do steps 1 and 3 on your device and ask
the administrator to do step 2 and arrange a test boot. Use a trusted channel
to compare the full public IDs in both directions, for example by reading them
directly from each device. Share only public IDs (64 lowercase hexadecimal
characters) for enrollment. Never send a private identity or passphrase to
the other person.

## Set up the two machines

### 1. Install a client and create its identity

Choose [matching releases](README.md#matching-releases). Each client needs
its own identity. Reuse it when adding another server.

**Desktop** — install with [Nix](https://github.com/peerunlock/peerunlock-nixos#install-the-client) or a
standalone archive for [Linux](LINUX.md) or [Apple Silicon macOS](MACOS.md).
In Bash or Zsh, as the user who will unlock the server, run `peerunlock init`
once. Run `peerunlock id` to display the same public ID again.

**Android** — [verify and install the signed APK](https://github.com/peerunlock/peerunlock-android#download-and-install)
from the matching app release. [Create a client identity](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock)
and copy its public ID.

### 2. Authorize the client on the server

Follow [NixOS server setup](NIXOS.md) through installing the boot entry.
The server gets its own identity. Add the verified **client** public ID to
the allowlist and give the **server** public ID to the client user.
For a configured server, [add the client](MANAGING-IDENTITIES.md#authorize-another-client)
without creating another server identity.

### 3. Enroll the server on the client

Verify the server public ID at the console or with the administrator.
Save it under a local name such as `vault`. This lets the client check the
server's identity every time it connects.

**Desktop** — run `read -r server_id`, paste the verified public ID and
press Enter. Then save the ID and list the enrolled servers.

```sh
peerunlock pair vault "$server_id"
peerunlock list
```

**Android** — [enroll the server](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock)
with the verified public ID.

Check the saved name and ID in `peerunlock list` or in the app. Saving the
ID works offline. The server will only answer an authorized client while
the early boot service is running.

## Test recovery, then try a remote boot

1. **Disconnect the server's network and boot the new entry.** Unlock at
   the normal console prompt and confirm the system starts. If that fails,
   use your known-good entry or recovery media. Fix local recovery before
   continuing.
2. Reconnect the network and reboot into the same entry. Leave the console
   disk prompt unanswered. Allow time for networking to start.
3. **Check the server and approve one unlock** using the instructions below.
   Stop if you see an unexpected server or boot.
4. **Check normal boot independently.** Log in at the console and confirm
   that `findmnt -no SOURCE,FSTYPE,OPTIONS /` shows the expected root mounted
   read-write. Check `cat /proc/swaps` for any configured swap and confirm
   `systemctl is-active multi-user.target` prints `active`.

## Unlock when the server restarts

**Desktop** — run `peerunlock status vault`. When you see `awaiting unlock`,
run `peerunlock unlock vault` in a foreground terminal. Check the displayed
name, type the LUKS passphrase at the hidden prompt and press Enter once.
Ctrl-C cancels during entry.

**Android** — when the app shows **Awaiting unlock**, check the server name
and [unlock with a passphrase](https://github.com/peerunlock/peerunlock-android#unlock-with-a-passphrase).
On eligible phones, [biometric unlocking](https://github.com/peerunlock/peerunlock-android#biometric-unlocking)
requires approval for each use of a saved passphrase. Any eligible strong
biometric enrolled on the phone can authorize it. Keep the passphrase
available independently of the phone.

`Target unlocked.` or a **Successful** result means the server observed
the configured volume open. Someone at the console could have opened it.
Check normal login separately. **If the result is uncertain, inspect the
server independently before any retry.** An unreachable server may already
have finished booting. [Troubleshooting and recovery](TROUBLESHOOTING.md)
