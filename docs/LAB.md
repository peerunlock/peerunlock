# Encrypted-boot maintainer lab

The optional `lab` app installs a disposable NixOS guest for manual PeerUnlock qualification. The host needs native x86_64 Linux, flakes, user access to KVM, an accurate clock, outbound internet, and a local filesystem supporting flock and Unix sockets. Use an interactive terminal, or SSH with a tty (`ssh -t`). The laptop running the client must be able to change networks independently of the host.

Defaults are two vCPUs, 4096 MiB RAM and one sparse 24 GiB qcow2 disk. Allow additional host RAM and disk space for Nix builds, the installer ISO and closures. The disk can grow to its configured capacity. Peak build space and install time are unmeasured. Only one VM runs at a time per lab. QEMU, OVMF, Python, Nix and the serial client come from the app's selected Nixpkgs. No host network setup, libvirt, port forwarding, VPN or host NixOS rebuild is required.

**Use a new disposable passphrase and lab-only identities.** Anyone who can read the unsigned ESP can extract the server identity and impersonate the guest. Anyone with access to the host account or serial socket controls the VM. User-mode NAT allows outbound access to the host and reachable LAN services. Keep sensitive data off this guest.

## Create and enroll

1. On the **client laptop**, build the CLI from the checkout under test. These Fish commands keep the lab identity and pins separate. Repeat on another laptop for an additional independently authorized identity.

   ```fish
   mkdir -p -m 700 "$HOME/.local/state/peerunlock-client-lab"
   set -g client_lab "$HOME/.local/state/peerunlock-client-lab"
   nix build .#peerunlock --out-link "$client_lab/package"
   function pu
       "$client_lab/package/bin/peerunlock" --identity-file "$client_lab/identity" --enrollment-dir "$client_lab/pins" $argv
   end
   pu init
   pu id
   ```

   For an existing disposable key use `pu id`. Compare the printed **public** ID over a trusted channel with the value used on the host. Keep the private file on its originating laptop. Re-establish the variable and function when opening another Fish session.

   On a Linux laptop without Nix, copy `bin/peerunlock` from the builder's CLI output for the laptop's architecture. Compare its SHA-256 with the builder's digest before pairing. Use the copy's absolute path in the `pu` function and run the interactive commands in a foreground terminal.

2. On the **KVM host**, from the Git flake checkout, build the lab and both production packages. Use comprehensive qualification for this boot and production-network work.

   ```fish
   nix flake check -L
   nix build --no-link -L .#lab .#peerunlockd .#peerunlock
   nix run .#lab -- --help
   nix run .#lab -- create --authorized-peer VERIFIED_CLIENT_HEX
   ```

   Replace placeholders with public IDs. Repeat `--authorized-peer SECOND_HEX` on the same creation command for another client. Add `--cpus 4 --memory-mib 6144 --disk-gib 32` to change resources. To exercise the relay gate throughout the same LAN and cellular sequence, add **`--relay-only` at creation**. Alternatively, keep the ordinary lab and create a second lab with the restricted configuration.

   ```fish
   nix run .#lab -- --state "$HOME/.local/state/peerunlock/relay-lab" create --relay-only --authorized-peer VERIFIED_CLIENT_HEX
   ```

   Supply the same `--state ABSOLUTE_DIRECTORY` **before the subcommand** for every operation on that lab. The default is `$XDG_STATE_HOME/peerunlock/lab`, falling back to `~/.local/state/peerunlock/lab`. Use a new directory outside all Git checkouts. A pre-existing directory, even empty, blocks creation.

3. Keep the creation session attached while the ISO builds and boots. Wait for the **PeerUnlock lab installer** banner and the **New disposable LUKS passphrase** prompt before typing. The installer discards queued input before each prompt. Enter 1–255 UTF-8 bytes without NUL and wait for the confirmation prompt before typing the passphrase again. Both entries are hidden. The installer prompts again on invalid or empty input. A mismatch restarts both entries. Ctrl-C or Ctrl-D during entry cancels installation before partitioning. After confirmation the installer feeds cryptsetup through stdin, then releases its in-memory copy. Remember the passphrase for later boots.

   The offline ISO contains the prebuilt NixOS system and the same static musl daemon selected by the normal Linux package. It has no NIC or host filesystem share. The guest installer checks the serial-numbered virtio disk, size, blank signatures, holders and mounts before partitioning. It creates a 512 MiB ESP, ext4 on LUKS2 root and a separate 1 GiB LUKS2 swap partition sharing the passphrase. It generates the identity directly on encrypted root in `/etc/peerunlock/identity`. Stock `nixos-install --system` uses the installed generation’s PeerUnlock appender. Inside the target root it validates the single protected 32-byte file before adding it to the boot copy of the initrd. A rejected installation stops before the public-ID receipt. The ESP uses root-only VFAT masks. Only the public ID crosses the installer's completion port after unmount and cryptsetup close. Creation prints the ID and pairing command. [Installation contract and older lab images](NIXOS.md#upgrading-from-the-historical-appender)

   The maintainer qualified the corrected appender on a fresh lab installation with separate local console and production-network unlocks. [SEC-001 qualification](../review/08-sec-001-provisioning.md)

   If installation stops before returning a public ID, the lab is incomplete. A failure after `mkfs` leaves a partitioned image. For another `create` with the corrected installer, select a fresh `--state` directory or explicitly destroy the stopped incomplete lab using its UUID from `status`.

4. **Verify the pin and local recovery** on the trusted host before sending any remote passphrase. Cold-boot and attach promptly to see the stock root password prompt.

   ```fish
   nix run .#lab -- start
   nix run .#lab -- console
   ```

   Enter the passphrase at the cryptroot prompt. A late attachment can appear blank until more output arrives. The serial socket has no replay, so the earlier prompt was likely missed. Leave the input untouched until a prompt is visible. For a recovery run, attach immediately after `start` on a fresh boot. Root opens first. The generated swap unit starts after root and reads systemd's normal password cache. Stage 2 automatically logs root in on the local console. There is no SSH service. At the guest prompt run the following commands.

   ```sh
   peerunlockd --identity-file /etc/peerunlock/identity id
   cat /encrypted-root-marker
   systemctl poweroff
   ```

   Both IDs must match the installation output. Communicate the independently checked ID to the laptop. On the laptop run `pu pair lab VERIFIED_SERVER_HEX` and `pu list`. A separately installed relay lab has its own identity and needs its own verified alias, for example `relay-lab`. Keep the existing pin on repeated boots.

## Operate the installed disk

| Host command after `nix run .#lab --` | Behavior |
| --- | --- |
| `start` | Start a detached KVM process. OVMF loads the installed systemd-boot entry from disk. The installer and host store are absent. |
| `start --offline` | Cold-boot the same installed disk without a virtual NIC for independent console recovery. The next ordinary start restores networking. |
| `console` | Attach to the private serial socket. Ctrl-] detaches. Reconnect over a new SSH terminal. Use one attachment at a time. Serial output has no saved transcript. |
| `status` | Show the directory, lab UUID, incomplete/ready state, QEMU state and installed public ID when ready. |
| `status --network` | On a running guest, also show the current QEMU user-mode NAT flow table without payloads. |
| `stop` | Send an ACPI power-button request and wait up to 30 seconds. From a stage-2 console, `systemctl poweroff` also works. |
| `stop --force` | Cut virtual power through QMP if the guest is still locked or unresponsive. Unsynced writes can be lost. |
| `destroy --confirm LAB_UUID` | Remove the stopped lab. Read the UUID and directory from `status` before confirming. |

The launcher uses a new session with no terminal for installed boots. In the cellular runs the installed guest stayed up when the controlling SSH session disconnected. The maintainer could reconnect and attach without tmux. Keep `create` attached through installation. On hosts configured to kill all user processes on the last logout, run installed boots from an existing persistent user session. A new `start` always cold-boots the same installed disk, firmware and variables. It performs no guest build. A new installation or changed allowlist requires an explicit new lab.

If QEMU fails to start, inspect `qemu.stderr.log` in the directory shown by `lab status`. Each QEMU launch replaces the contents of this owner-only file with emulator stderr. The guest serial stream goes directly to the creation terminal or the installed guest's serial socket. Guest installer errors appear on the attached console.

The private state directory holds `disk.qcow2`, `code.fd`, `vars.fd`, the guest module and relay rules, `lab.json`, and an install receipt renamed to `server-id` only after successful installer exit. The manifest records both Git revisions and immutable input store paths, public allowlist, volume UUIDs, resources, mode and file identities. In new manifests, `inputs.peerunlockSource` identifies the public files needed to evaluate the installer, its daemon, module and optional observer. The launcher supplies the pinned build library through `inputs.craneSource`. The launcher and enrollment template have their own store paths. From the directory printed by `status`, run `cat lab.json guest.nix relay.nft` to collect the revisions and configuration. A dirty Git revision identifies the parent commit. Retain the local patch outside the state directory to reproduce edits after store GC. An input override on the initial `nix run` selects the baseline for both the installer and exported daemon package. For example use `nix run --no-write-lock-file --override-input nixpkgs github:NixOS/nixpkgs/FULL_SHA .#lab -- create --authorized-peer VERIFIED_CLIENT_HEX`.

Operations lock the directory. QEMU inherits the locked disk descriptor and opens that file as a standalone qcow2 image with backing disabled. The serial and QMP sockets are local. Management checks the QMP peer UID and VM UUID. Creation failure leaves an incomplete lab for explicit disposal. A concurrent foreground install reports a busy operation. Destruction checks the directory, manifest, file identities, types, links, private modes and complete filename inventory before unlinking fixed names. Leave evidence files **outside** the lab directory. A moved, copied, damaged or mixed directory requires manual inspection. A stray socket after an emulator crash blocks start and destruction. Check its owner and confirm it has no listener with `ss -xlpn` before removing that specific stale socket. For disposal, run `nix run .#lab -- destroy --confirm LAB_UUID` on the host and `pu unpair lab` on the laptop. Destruction unlinks the VM files. Copies, snapshots and backups retain extractable identities.

## Listener milestone acceptance

Use one unrestricted boot and one enforced relay-only boot from a separate internet-connected client. Reuse enrolled installations that contain the **daemon and initrd from the checkout under test**. Starting an older lab boots its saved disk. If needed, use the existing creation and verified enrollment procedure above with separate state directories.

On the KVM host, start the appropriate installation. On the laptop, substitute its verified alias for `lab` or `relay-lab`. Keep the root console prompt unanswered.

```fish
# KVM host, first installation
nix run .#lab -- start
# Client laptop
pu status lab
pu unlock lab
echo $status

# KVM host, second installation
nix run .#lab -- --state "$HOME/.local/state/peerunlock/relay-lab" start
# Client laptop
pu status relay-lab
pu unlock relay-lab
echo $status
```

Require authenticated pending status, one interactive submission and independent stage-2 root, swap, retirement and service-cleanup evidence on each boot. Collect the stage-1 `Bound UDP sockets` journal line and confirm port 61212. On the enforced boot require relay status, filter-before-daemon journal ordering, installed dual-stack rules and counters. The detailed evidence commands are in steps 3 and 4 below. Keep pins, boot IDs and raw logs in the private run record. Publish the outcome, revisions and sampled path. An unrestricted status may report relay. This milestone requires two public boots in total.

## Manual network qualification

1. Keep the host on the lab LAN. Start the installed guest. Record UTC time on the host immediately before `start` and on the laptop when authenticated pending first appears. Account for clock skew and polling delay. On the console observe the root cryptsetup prompt and leave it unanswered. Run these commands from the laptop on the lab LAN.

   ```fish
   date -u -Ins
   pu status lab
   date -u -Ins
   time pu unlock lab
   set unlock_exit $status
   echo $unlock_exit
   ```

   Require authenticated **awaiting unlock** before submission. Enter the passphrase once at the hidden client prompt. Retain the client and daemon build identities, exact result text, actual exit, path reported by status, number of entries and elapsed time. On exit 0 the client prints `Target unlocked.` Both unlock connections require `X25519MLKEM768` and successful verification is silent. Record per-connection group metadata as unmeasured unless directly observed for that run. The CLI PTY qualification checks handshake metadata on both connections in its own session. The outer TLS connection to a relay may use a classical group. The timed command includes human entry. For entry-to-result latency, time the interval from pressing Enter at the hidden prompt to the result separately. Do not record terminal input.

2. Independently verify the boot from the stage-2 serial console using the commands below. Power off, confirm `lab status` reports stopped, then start the **same** disk. Leave the root prompt unanswered again. Disconnect the laptop from the lab LAN, disable any VPN and use an independent cellular connection. Verify the laptop route with `ip route get 192.0.2.1`. Keep console access via the host's normal administration channel or a local operator. Repeat the status, unlock and guest verification commands over cellular. Use only the enrolled alias, with ordinary production discovery and relays.

3. For the relay run use the `--relay-only` installation and its verified alias. The locked Iroh 1.6.0 N0 preset publishes/resolves via HTTPS and DNS and selects n0's production relays. Both endpoints require relay protocol V3 or later. Native direct paths carry QUIC over UDP on IPv4 or IPv6. The native relay client tunnels packets over a TLS WebSocket/TCP connection. UDP QUIC address discovery at the relay can be blocked while relay data still uses TCP. [N0 preset](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/endpoint/presets.rs) · [Endpoint transports](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh/src/endpoint.rs) · [Relay client](https://github.com/n0-computer/iroh/blob/v1.6.0/iroh-relay/src/client.rs) · [Relay and address discovery](https://docs.rs/iroh-relay/1.6.0/iroh_relay/)

   The restricted initrd applies its nftables `inet` input and output chains before PeerUnlock can start. Filter failure prevents remote service startup and preserves console unlock. On non-loopback interfaces both families drop peer UDP. Only IPv4 DHCP to the configured SLIRP gateway/broadcast and DNS to its resolver, plus their replies, are exempt. TCP remains available. The guest uses DHCPv4, the NAT-provided route and DNS, loaded virtio Ethernet driver and host-backed UTC RTC. The restriction persists through root handoff and applies to every cold boot of that lab. The normal lab has no relay filter. Both modes use the default UDP listeners and public discovery. The lab forwards no ports and leaves host networking untouched.

   Save `lab status --network` from the host while locked and while the laptop waits at the unlock prompt. If practical sample around submission too. Save the same boot's filter journal, installed rules and counters at the console. Check that the journal shows the rules **before** daemon startup, and verify the only UDP exceptions against the actual gateway/resolver. Require a real interactive submission, independent encrypted-root and swap verification, and no console entry on that boot. Record the client result separately. The reported path belongs to the sampled status connection. The unlock command closes its own status connection before prompting and opens a fresh authenticated connection for submission. In an unrestricted lab, record the submission path as unmeasured unless independently observed. NAT flow snapshots can miss short connections. A status path label, NAT alone or a drop counter alone cannot establish the submission path. The inference comes from the enforced dual-stack policy across the exchange and successful delivery using the locked transport. If the rules, ordering or delivery cannot be established, record relay submission as unverified.

4. At the guest console after **each** boot, collect the following non-secret evidence. Compare both LUKS UUIDs with the manifest, the root mount's major/minor with the cryptroot mapper, and the marker with the enrolled server ID. Require active mapped swap, multi-user boot, and one retired local request on a single-entry remote boot (`peerunlockd.attempt` is 8 header bytes plus 56 per retirement). A local-only recovery boot has zero remote retirements.

   ```sh
   cat /proc/sys/kernel/random/boot_id
   nixos-version
   readlink -f /run/current-system
   systemctl show -p Version
   bootctl --no-pager status
   lsblk -o NAME,TYPE,MAJ:MIN,FSTYPE,UUID,MOUNTPOINTS
   findmnt -no SOURCE,MAJ:MIN,FSTYPE,OPTIONS /
   findmnt -no SOURCE,FSTYPE,OPTIONS /boot
   cryptsetup status cryptroot
   cryptsetup status cryptswap
   cat /encrypted-root-marker /proc/swaps
   systemctl is-active multi-user.target
   stat -c %s /run/peerunlockd.attempt
   systemctl is-active peerunlock.service
   pgrep -ax peerunlockd
   ss -Huanp
   ss -Htanp
   journalctl -b -o short-monotonic -u peerunlock -u systemd-cryptsetup@cryptroot -u systemd-cryptsetup@cryptswap
   systemctl show -p ActiveEnterTimestampMonotonic multi-user.target
   ```

   The last PeerUnlock service check should be inactive/unknown, `pgrep` should find no daemon, and socket ownership should show no PeerUnlock listener or relay connection. Compare the root attach journal timestamp with the multi-user timestamp (microseconds since boot). Record the stage-1 daemon stop interval when present. For relay boots also collect the filter evidence.

   ```sh
   journalctl -b -o short-monotonic -u lab-relay-filter -u peerunlock
   nft list table inet lab_relay
   ```

   For network failures, retain the locked guest's NAT flow table and UTC host clock, then unlock at the local console. Inspect `journalctl -b -o short-monotonic -u systemd-networkd -u systemd-resolved -u peerunlock` through switch-root for carrier, DHCP lease, gateway, DNS and endpoint errors. Compare the lease with QEMU's default gateway `10.0.2.2` and resolver `10.0.2.3`. Stage-2 `ip route`, `date -u` and `resolvectl status` help diagnose the uplink. Record missing stage-1 observations as unmeasured. Keep diagnostics to metadata and regular service journals. No remote initrd shell, key logging or packet payload capture is needed.

5. Keep raw logs, exact timestamps, endpoint IDs, boot IDs and other identifying evidence in the private qualification record for each run. Publish an anonymized account of the run in the [production-network review](../review/06-production-network.md). Include both source revisions, software versions (including the client build), guest configuration, network types, interactions, elapsed durations, network-path observations, the client outcome and independent guest verification results. **Exit 0** means the client observed the configured target unlocked, with cause unknown. **Exit 5** means the outcome is unknown to the client. Preserve the exact diagnostic in the private record even if the independent console proves boot succeeded. Never resend automatically. Inspect the guest before making a fresh decision. The release procedure calls for at least one verified-target exit 0.

Repeat a cold boot with the same pin and exercise a console-only unlock. Confirm that local recovery reaches the same root, swap and normal system without any client submission. The isolated encrypted-boot flake check qualifies the automated fixture. The maintainer completed LAN and cellular boots on both installations and qualified relay-backed submission on the relay-only installation. [Milestone 4.1 results](../review/06-production-network.md)

## Initrd resource measurements

For Stage B, create two **fresh measurement labs from the checkout under test** with the verified public ID from the setup procedure. Use a separate absolute state directory for each one. These images add a sibling sampler and a final counter read at service stop. Both use the exported production policy. Set `client_id` to the verified public ID from enrollment and run these Bash commands on the KVM host.

```sh
ordinary="$HOME/.local/state/peerunlock/stage-b-ordinary"
relay="$HOME/.local/state/peerunlock/stage-b-relay"
nix run .#lab -- --state "$ordinary" create --measure-resources --authorized-peer "$client_id"
nix run .#lab -- --state "$relay" create --measure-resources --relay-only --authorized-peer "$client_id"
```

Use the established pin and console verification procedure for **each new identity** before remote submission. Cold boot the selected state and attach to its console.

```sh
nix run .#lab -- --state "$ordinary" start
nix run .#lab -- --state "$ordinary" console
```

For the interrupted relay boot, use `"$relay"` for the state. With the guest waiting for root, collect the initial NAT flow metadata and an authenticated relay-backed status. Before submission, interrupt only this guest's virtual NIC once. The command lowers the named QEMU link for five seconds and restores it. Allow normal discovery and relay reconnection. Take another flow snapshot and repeat status before a single interactive unlock. Record times at the guest/host and client. Compare the serving relay flow before and after and record the filter journal, link events, effective rules and counters. If a fresh relay connection cannot be distinguished from a resumed path, leave reconnection unverified. An unrestricted status path describes only that exchange.

```sh
nix run .#lab -- --state "$relay" status --network
nix run .#lab -- --state "$relay" interrupt-link
nix run .#lab -- --state "$relay" status --network
```

For containment qualification, collect four boots. Use the unrestricted enrollment console boot for the local row. Boot it again for one remote unlock. On the relay installation, perform one ordinary remote boot and one remote boot after the controlled link interruption. On the laptop use `pu status ALIAS`, then one `pu unlock ALIAS` and capture its diagnostic and numeric exit as in the verification procedure. Keep the root prompt unanswered on remote boots. Repeat the LAN and cellular cases when changes affect those paths or their deployment claims. [Qualification policy](../CONTRIBUTING.md#maintainer-qualification)

After **each** boot, run the post-boot verification commands above. Require read-write cryptroot, active encrypted cryptswap, `multi-user.target`, the expected pin/marker, 64 history bytes for each single remote submission or 8 for console-only, and a stopped daemon with no endpoint. At the stage-2 guest console run the following before poweroff.

```sh
lab-resource-summary --check-policy
echo "$?"
nixos-version
uname -r
for part in 2 3; do
  cryptsetup luksDump "/dev/disk/by-id/virtio-peerunlock-lab-part$part" |
    awk '/^[[:space:]]*(PBKDF|Time cost|Memory|Threads|Iterations):/ {print}'
done
```

Require exit 0 from the summary check. It compares the locked stage-1 MainPID and manager settings with the leaf and ancestor controls, requires 67,108,864 bytes, zero swap and group kill, and checks the final peak and zero limit/OOM event counters. Review the numerical peak and headroom on each boot. Retain the summary, its exit code and the raw `/run/peerunlock-resources.tsv` before powering off. Use a private evidence location outside the lab state directory. The summary includes manager resource peaks when retained. Correlate guest uptime with root/swap unit jobs, authenticated status times and the link interruption. Keep sampled peaks and missing intervals visible. Record the lab RAM, CPUs, image revisions, actual KDF parameters and memory available during console unlock separately from the 2 GiB direct reference. [Measurement record and Stage B acceptance gates](../review/10-sec-002-containment.md)
