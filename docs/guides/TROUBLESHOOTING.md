# Troubleshooting and local recovery

If you need the server now, use its normal console LUKS prompt. If the new entry cannot boot, select a known-good local recovery entry or use recovery media. Isolate an obsolete or vulnerable initrd from reachable networks before booting it. Keep the passphrase out of command lines, logs and support requests.

**Did you already submit a passphrase?** A lost reply, an interrupted app
or **Unconfirmed** can mean the disk is already open. Inspect the console,
mapping and normal login independently before deciding whether to try again.
Never automate a retry. [Desktop unlock results](#interpret-an-unlock-result)

**Lost a device or found an unexpected ID?** Stop and
[revoke or replace the identity](MANAGING-IDENTITIES.md#revoke-or-replace-an-identity).

## Cannot reach the disk prompt

First check whether normal login works. PeerUnlock stops during boot, so
**unreachable can mean the server has already started**. If it is still at
the disk prompt, compare the [client and booted daemon releases](README.md#matching-releases)
and check the network below. On Android, long-press the server and open
**Details** for diagnostics.

### Desktop status and errors

| Status or diagnostic | What to check |
| --- | --- |
| `unreachable` or `connection or request timed out` | At the server console, confirm it booted the intended generation and is still waiting at the disk prompt. A server that completed boot has stopped PeerUnlock. A timeout alone cannot distinguish that from a powered-off or disconnected host. |
| `server identity verification failed` | Compare the full ID in `peerunlock list` with the public ID of the protected server source at its console. For a direct connection, check the current stage-1 address and port. Stop on a mismatch. Re-enroll only after independently verifying an intentional replacement. |
| `unauthorized` | Run `peerunlock id` as the client user. Compare its ID with the authorized peers in the **booted** generation. After an allowlist change, install and boot the rebuilt initrd. |
| `required peer key exchange X25519MLKEM768 could not be verified` or `invalid or unsupported protocol response` | Check the client build and the daemon selected in the installed boot entry. Use [matching releases](README.md#matching-releases). |
| `not awaiting unlock` or `passphrase not submitted: no eligible remote unlock request` | The daemon has no request it can accept now. Check locally whether the disk is open, another agent has answered, or the remaining prompt belongs to another device. A previously answered request can still be visible. |
| `status unavailable` | The daemon cannot report reliable disk status. A networking-only daemon has no configured target. Check the selected mapping and the actual systemd password prompt. |

### Android status and errors

The age beside a status shows how long the app has observed that status.
Open **Details** for the time of the last completed check. **Last unlock**
shows a separate result and age that survive an app restart.

- **Unknown** or **Unreachable** — tap the row to refresh.
- **Successful** means the volume opened. **Verified** under **Biometric
  unlocking** means the app previously observed an unlock after submitting
  that saved passphrase. Check normal boot separately in both cases.
- **Client authorization failed** — compare the public ID under **Identity**
  with the allowlist in the booted entry. For **Server identity verification
  failed**, stop and check the server ID through a trusted channel.
- **No pending unlock** or **Unlock unavailable** — check the local prompt
  and the configured target. **Still locked** means another request appeared.
  Verify the target before a fresh attempt. The app removes a saved passphrase
  after a new request and offers manual entry.
- **Network session cleanup failed** — check any uncertain unlock independently
  first. If the app stalls, force stop PeerUnlock in Android settings and
  reopen it. Keep the app data intact. [App recovery and biometric settings](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock)

### Check the early boot network

Recover locally first. After logging in, inspect the early portion of this boot's journal.

```sh
sudo journalctl -b -o short-monotonic -u systemd-networkd -u systemd-resolved -u peerunlock
```

Look for the intended NIC, driver, carrier or Wi-Fi association, DHCP address, route, DNS and the daemon binding its UDP socket. Check for identity-loading or address-in-use failures. Compare the early clock with real time if TLS fails. Test the configuration that runs before disk unlock. [Initrd networking](NIXOS.md#bring-up-networking-before-root-mounts)

**Discovery or relay outage.** If the LAN or another routed UDP path works, try `peerunlock ping vault --direct-addr 192.0.2.10:61212` with your pinned alias and the server's actual stage-1 address. Otherwise use the console. Ordinary internet mode needs working discovery and outbound connectivity to the public services. [Direct-address commands](MANAGING-IDENTITIES.md#connect-to-a-known-address)

### Check the disk configuration

Check the target against the actual outer LUKS2 UUID, mapping name, ordinary passphrase request and supported crypttab options. The module can reject settings during a build, and the running backend also checks the helper and live request. Keep local unlocking available for configurations outside this profile. [Supported options and recovery](../NIXOS.md#runtime-option-compatibility-and-recovery)

## Interpret an unlock result

| Exit | CLI message or condition | What to do |
| --- | --- | --- |
| 0 | `Target unlocked.` | The daemon observed the configured mapping active. Another agent may have opened it. Check normal login, root mount and any swap independently. |
| 1 | Setup, connection, authorization or terminal failure before submission, or no eligible request | Read the diagnostic and correct the cause. Use the console if the client cannot obtain an eligible request. |
| 2 | Invalid command syntax | Use `peerunlock unlock --help`. Supply the alias or verified server ID. Enter the passphrase only at the prompt. |
| 4 | `Stale unlock request.`, `No eligible remote unlock request.` or `Local backend temporarily busy.` | The server rejected this submission. Another agent may be active or the request may have changed. Check status and the console before starting a fresh interaction. |
| 4 | `Local backend unavailable or operation failed.` or `Passphrase contains a NUL byte unsupported by this backend.` | Recover locally. For a backend error, inspect the initrd journal and the configured target. |
| 5 | `Unlock could not be confirmed.` | The daemon replied but could not establish the outcome. Inspect the mapping and boot at the console before any fresh interaction. |
| 5 | `No valid reply. Passphrase delivery and unlock are unconfirmed.` | The client lost the result after submission may have begun. **Do not resend automatically.** The target may already be open. Check the server independently. |
| 7 | `Another password request is pending.` | Systemd published a fresh request. A mistyped passphrase is one possible cause. Check which target is waiting before choosing whether to run a new interactive unlock. |

`status` has its own exits. **0** means all responses were valid (including `status unavailable`) or the store was empty. **1** means local setup failed or there were no valid responses to the queries. **2** means invalid syntax. **3** means some queries succeeded and others failed. The path column shows `direct`, `relay` or `-` when unavailable. [CLI behavior](../USER-FLOWS.md#2-unlocking)

## Local terminal, file or download problems

- **Terminal error.** For `standard input must be the foreground controlling terminal`, use a foreground terminal with readable stdin, or an SSH session with an allocated PTY on the client. Interactive stderr must use the same terminal node. Type 1–255 bytes at the hidden prompt. Pipes, background jobs and redirected input cannot supply the passphrase.
- **Identity or enrollment permission error.** Run the client as the owner who created the identity. Check the selected file, any XDG override and directory ancestry. The identity must be a user-owned regular file, mode 0600 or 0400. For an enrollment path containing symlinks, select the protected physical directory using `--enrollment-dir`. If a key is missing or damaged, use a protected verified backup or replace it deliberately. [File and directory requirements](../IDENTITIES.md)
- **Checksum failure or missing filename.** Stop before extraction or execution. Confirm that the archive, tag, platform and manifest belong to the same project release. Download both files again from the trusted source. If they still disagree, leave the executable unused.
- **Mac execution warning or missing executable bit.** After a successful checksum check, follow the [Apple Silicon instructions](MACOS.md#if-macos-blocks-the-first-run) for this executable.
