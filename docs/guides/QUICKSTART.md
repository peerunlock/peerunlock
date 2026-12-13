# Your first remote unlock

Allow for two reboots with someone at the server console. You need an x86_64 NixOS server with a working LUKS2 root passphrase, a systemd initrd, stock EFI systemd-boot with a separate initrd, and a client (Linux, Apple Silicon macOS or Android). Have your normal console recovery credentials and a known-good boot entry available. Verify a local console unlock before changing the server.

Command examples assume a POSIX-compatible shell, such as Bash or Zsh.

## Set up the two machines

1. **On Android**, install the signed APK and create your identity using the [Android guide](https://github.com/peerunlock/peerunlock-android). Match the server to the app’s bundled native library. Android v0.1.0 and v0.2.1 require PeerUnlock v0.1.2.

   **On desktop**, use the same release as the server. With Nix, install the published client from `github:peerunlock/peerunlock-nixos` at the same distribution tag (such as `v0.1.2`) that you will use for the server module. For development, build both peers from the same application revision. [Nix installation](../../README.md#install-with-nix) · [Standalone Linux client](LINUX.md) · [Standalone Apple Silicon client](MACOS.md)

   As the user who will unlock the server, create a persistent identity once. To display its public ID again, run the second command.

   ```sh
   peerunlock init
   peerunlock id
   ```

2. **At the server**, follow [NixOS server setup](NIXOS.md) through installing the boot entry. Generate a separate server identity there. Put the client’s verified public ID in `boot.initrd.services.peerunlock.authorizedPeers`. Verify the full IDs in both directions, for example by comparing the IDs at the server console and on the client device. Only the public IDs (64 lowercase hex characters) travel between machines.

3. **On Android**, use **Add server** to pin the verified server public ID. **On desktop**, choose a local name such as `vault`. Run the first line, paste the full public server ID and press Enter, then run the remaining commands.

   ```sh
   read -r server_id
   peerunlock pair vault "$server_id"
   peerunlock list
   ```

   Check that the row for `vault` has the ID you verified. Pairing works offline.

## Test recovery, then try a remote boot

1. **Boot the new generation once with the server network disconnected.** Use the ordinary console LUKS prompt and confirm that the installed system comes up. If local recovery fails, use your known-good entry or recovery media and correct the configuration before continuing.
2. Restore networking. From the running server, run `sudo systemctl reboot` and boot the same generation again. Leave the local disk prompt unanswered. The PeerUnlock service runs in this early boot environment.
3. **On Android**, refresh the server list and select the server marked **Awaiting unlock**. Follow the [app’s unlock instructions](https://github.com/peerunlock/peerunlock-android#enroll-and-unlock), then confirm boot in step 5. **On desktop**, check connectivity and the disk request.

   ```sh
   peerunlock ping vault
   peerunlock status vault
   ```

   Look for `Received Pong.` and then a row with `awaiting unlock`. The path can be `direct` or `relay`. If the first check times out, allow time for initrd networking to come up. If there is still no answer, use [troubleshooting](TROUBLESHOOTING.md).

4. **On desktop**, in a foreground terminal run `peerunlock unlock vault`. Check the displayed target before typing. The terminal hides input at the `Passphrase:` prompt. Enter the server's LUKS passphrase and press Enter once. Ctrl-C cancels during entry. If the outcome is uncertain, inspect the server independently before deciding on another attempt.
5. **Confirm the boot at the server.** `Target unlocked.` means the daemon observed the configured mapping open. Another agent could have opened it, and more boot steps can still fail. Log in through the normal console and check the mounted root, the expected swap if configured, and the boot target.

   ```sh
   findmnt -no SOURCE,FSTYPE,OPTIONS /
   cat /proc/swaps
   systemctl is-active multi-user.target
   ```

   For the root/swap example, look for the configured root mapping mounted read-write, active encrypted swap, and `active` for the target. The initrd daemon stops before the normal system takes over. If the machine is still waiting for a passphrase, its console prompt remains available.
