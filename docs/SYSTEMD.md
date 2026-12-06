# A systemd password agent for one LUKS2 volume

The optional Linux backend answers one explicitly configured, system-wide cryptsetup passphrase prompt. Local console agents continue to work. The maintainer’s Linux flake check passed both runtime VM tests with systemd 262.2. With caching enabled, one remote submission sufficed to open two disposable LUKS2 volumes. Both mappings yielded their expected plaintext. The exported initrd module also passed installed encrypted-root boot and local console recovery on the isolated test network. [NixOS integration](NIXOS.md)

## Host compatibility

The build lock identifies the toolchain used to make the daemon. Server
compatibility depends on the interfaces available in the booted initrd.

- The host's systemd password-agent interface publishes a live request and
  reply socket. The daemon must recognize the trusted systemd-cryptsetup
  process, its attach arguments and the file and socket it holds.
- The configured target is one directly backed LUKS2 mapping. The daemon uses
  the by-UUID block device, procfs, sysfs and device-mapper state to identify
  the recipient and observe the outcome.
- The distribution supplies the kernel, systemd, systemd-cryptsetup and
  libcryptsetup. The boot integration must start the agent with networking
  and its provisioned identity, and preserve an independent console unlock.
  Deployed initrds require cryptsetup 2.8.9 or equivalent security backports.

The qualified NixOS installation and identity provisioning paths are documented
with their tested versions. A new distribution or boot configuration needs its
own evidence. [NixOS integration](NIXOS.md) · [Backend assumptions and tested configurations](../review/29-systemd-backend-contract.md#evidence-and-scope)

## Configure a target

Use the same lowercase, canonical LUKS UUID and mapping name as the local cryptsetup operation. The executable argument is the absolute path to the trusted systemd helper installed on this machine. For example, with the public client ID and UUID supplied by the administrator:

```sh
peerunlockd serve --authorized-peer "$client_id" \
  --luks-uuid "$uuid" --mapping vault \
  --systemd-cryptsetup /usr/lib/systemd/systemd-cryptsetup
```

Supply the executable that actually owns the request. A distribution launcher may exec a different binary. The pinned nixpkgs systemd package launches `bin/systemd-cryptsetup` and runs `bin/.systemd-cryptsetup-wrapped`. The VM fixture pins that latter inode and checks it against the publisher's procfs executable. The daemon never guesses a wrapper target. [Pinned packaging and wrapper](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/os-specific/linux/systemd/default.nix#L678-L686)

All three target options are required together. Omitting them leaves authenticated status unavailable. The mapping starts with an ASCII letter or digit and contains up to 64 letters, digits, hyphens or underscores. The daemon pins the helper inode and the block node behind `/dev/disk/by-uuid/UUID`. At startup it reads the primary LUKS2 magic, version and UUID from the device. Header validation, keyslot processing and activation belong to cryptsetup. A missing device or a damaged primary header prevents startup of the configured daemon. Local systemd recovery remains available.

A corresponding crypttab entry is `vault UUID=<uuid> none luks`. The supported attach invocation uses the literal by-UUID path, a conventional empty key-file argument (empty, `none` or `-`) and an options argument, which may be empty. Optional flags are `luks`, `noauto`, `discard`, `no-read-workqueue`, `no-write-workqueue` and `x-initrd.attach`. The primary LUKS2 header check applies even when `luks` is absent. `tries=N` (up to three digits), `timeout=N` or `timeout=Ns` (seconds, up to nine digits), and one `password-cache=` policy are supported. Duplicate keys, verification prompts, detached headers, stacked/integrity mappings, alternative acquisition modes and other options fail closed. [Generated crypttab and supported values](NIXOS.md#runtime-option-compatibility-and-recovery)

Run the configured daemon with real and effective UID 0 in the trusted system environment. It needs read access to the device header, the requester's procfs files and descriptors, udev links, sysfs, and write access to its own per-boot record and the systemd datagram socket. Systemd checks sender credentials. The unconfigured networking mode remains available to ordinary users.

## Request recognition and delivery

The following request behavior was qualified with systemd **262.2** from Nixpkgs revision `78cc855faf4382e44b781c23bf9f456b924ef0e2`. Its password agent binds a random `sck.<hex>` socket at mode 0600 and writes a temporary request file. It publishes the complete mode-0644 file using a no-replace rename to `ask.<decimal>`, holds it open while waiting, then unlinks it and the socket. A retry creates a separate publication. Its machine ID is `cryptsetup:` followed by the C-escaped source argument. The supported by-UUID spelling needs no escaping. The socket spelling can include two slashes immediately before the basename in v262.2. The scanner retains that literal spelling for the kernel socket-table lookup. `NotAfter` is an absolute CLOCK_MONOTONIC deadline in microseconds, with zero for no deadline. [nixpkgs derivation](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/os-specific/linux/systemd/default.nix) · [cryptsetup](https://github.com/systemd/systemd/blob/v262.2/src/cryptsetup/cryptsetup.c) · [ask-password implementation](https://github.com/systemd/systemd/blob/v262.2/src/shared/ask-password-api.c)

Status and submission rescan the system request directory. There is no watcher or initial choice of the first prompt. The scanner pins file objects without following final symlinks. It checks directory, file and socket ownership, types and permissions, exact socket location, request section, unique required fields, monotonic expiry and unique matching candidate. It ignores display text and unknown fields. It verifies the publisher's root UIDs, process incarnation, executable inode and attach arguments. Its descriptors must include both the published file and the socket inode listed for that exact pathname in its Linux Unix-socket table. The request and socket filesystem inodes are distinct from the kernel socket descriptor inode.

Scans allow 256 directory entries, 8 KiB per request, 64 lines of at most 2048 bytes, 256 requester descriptors and 512 KiB of Unix socket table. Malformed files, ambiguity, inaccessible evidence and exhausted bounds can make remote unlocking unavailable. Use the normal local agent in that case.

The daemon pins the socket inode with Linux `O_PATH`, then connects an unbound, nonblocking Unix datagram socket through the pinned descriptor's procfs magic link. Revalidation after retiring the request checks the entire snapshot again. The original connected socket sends exactly one datagram containing `+` followed by the user's exact bytes and one string terminator, as in systemd's tty agent. NUL anywhere in the passphrase is rejected before encoding, since systemd splits NUL-separated password strings. The network protocol preserves NUL bytes. Cancellation never sends the systemd cancellation marker. A concurrent local answer, unlink, process exit or deadline can still intervene before systemd consumes the datagram. [Password-agent interface](https://systemd.io/PASSWORD_AGENTS/)

## Cache policy

The administrator chooses systemd's existing `password-cache=` policy. The pinned cryptsetup defaults to reading and pushing the cache. `no` disables both and `read-only` permits lookup. With caching enabled the receiving helper can push the agent's positive response to its kernel keyring under the shared cryptsetup key name **before** it tries the passphrase. Other participating requests can read it, including outstanding requests notified of the cache change. They can reuse a shared root/swap passphrase. An incorrect entry can also reach that cache. `AcceptCached` describes the current request's read flag. It gives no guarantee about subsequent writes.

The default cache timeout documented for this version is 2.5 minutes. The systemd environment, keyring permissions, timing, retry flags and local configuration govern availability and exposure. A cached passphrase extends its lifetime and may be tried for additional volumes. PeerUnlock neither reads nor populates the keyring and sends only to its configured request. Its result covers only its configured mapping. [Pinned crypttab documentation](https://github.com/systemd/systemd/blob/v262.2/man/crypttab.xml) · [Keyring and agent response code](https://github.com/systemd/systemd/blob/v262.2/src/shared/ask-password-api.c)

## Outcomes and recovery

For a positive device observation the mapping must be a block node with the expected dm name, LUKS2 dm UUID including the configured volume UUID, nonzero size, unsuspended state and exactly one slave with the configured source's major/minor. The daemon keeps the resolved mapping node and sysfs directory open and rechecks the mapping node after reading its attributes. Device reprovisioning requires stopping the backend and validating the new configuration. This is a point-in-time observation in a trusted kernel and udev environment. The interface supplies no per-reply acknowledgement or causal attribution. A fresh prompt establishes that another interaction is possible. Disappearance alone leaves the result unknown. See [protocol](PROTOCOL.md#acceptance-duplicates-and-results) and [CLI exits](USER-FLOWS.md#2-unlocking).

A nonblocking exclusive lock on the stable inode of `/run/peerunlockd.attempt` permits one configured daemon. It creates this root-owned mode-0600 file on the trusted per-boot tmpfs with an exclusive create and version header. Before revalidation and the single send it appends the request/socket numbers, requester PID and start ticks alongside their bitwise complement. No entry is overwritten. All consumed request and socket numbers stay blocked after restart or cancellation. A fresh publication from a different requester must also follow the last requester's exit.

A completed entry records retirement before handoff. It can outlive the requester or a failed final check. A submission with no eligible publication receives `NoPending`, including after restart. Contention for the backend mutex produces `Busy`. After acquiring the mutex the daemon validates the publication, ID and supported bytes before trying its single transaction permit. An eligible request also receives `Busy` if a previous remote handoff is still under observation. Both rejections leave the history and receive queue intact.

The accepting worker owns the permit through the final checks, one send and the bounded mapping/request observation. Each poll takes the backend mutex briefly. Other authorized peers can ping, check status and see a fresh publication. The console can answer throughout. A final result, timeout or aborted worker releases the permit before any response drain. Retirement stays effective across these boundaries.

The daemon dispatches to this backend when configured and returns unavailable
otherwise. Loopback network tests use a test-only backend with an acceptance
count, one permit and a controllable observation. Request recognition, durable
retirement and exact local delivery are exercised against the systemd tracker
and Unix datagram sockets. [Stage C review](../review/19-terminal-and-simulator.md)

An interrupted append either wrote nothing (no send started), left a partial record (remote service fails closed), or completed (the request stays retired whether or not a send followed). Malformed, duplicate, oversized and old-format files, including an existing empty file, fail closed. At 128 entries (7,176 bytes including the header) use the local agent for the rest of this boot. The file contains no secret. Its sole writer holds the lock throughout the daemon lifetime. No other process may truncate, unlink, replace or restore the file. The format checks accidental damage and partial writes under those assumptions. It cannot protect against root rolling back tmpfs. The kernel retains completed writes across process death within this boot. Reboot starts a fresh runtime filesystem. Never delete the record to make a retry possible.

Under the NixOS module's abnormal-failure restart policy, the next process locks the same inode, reloads the configured identity and allowlist, and issues a fresh ID for an eligible pending publication. A CLI waiting at its prompt can receive a stale rejection. A CLI that already began writing and loses the result exits 5 and does not resubmit. Use the independent console to establish the device state. Missing identity and corrupt history cause ordinary startup failure and leave remote unlocking unavailable. [Service limits and recovery](NIXOS.md#initrd-resource-qualification)
