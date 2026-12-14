# Upgrade or roll back PeerUnlock

Arrange trusted console access. Choose a
[matching set of releases](README.md#matching-releases) for every client and
server you use together. During a mismatch, unlock locally. Updating the
running system alone leaves the old daemon in any previously installed initrd.

## Before changing versions

- Test local unlocking. Retain recovery media, a working boot entry, the
  previous host configuration and `flake.lock`, and verified client packages.
  Check that the bootloader will retain that entry.
- Record the client and server **public** IDs, the current allowlist and the
  identity source path. Keep the protected sources and client data in place.
  A routine upgrade does not require new identities.
- Check the [host prerequisites](NIXOS.md#before-you-start). If any retained
  development generation used the old recursive identity copier, follow
  [historical appender migration](../NIXOS.md#upgrading-from-the-historical-appender)
  **before any bootloader update**.

## Update the server and clients

1. [Update the server's PeerUnlock distribution input](https://github.com/peerunlock/peerunlock-nixos#nixos-and-home-manager)
   or [switch from a source build](https://github.com/peerunlock/peerunlock-nixos#configure-a-nixos-server).
   Review the lock changes and any daemon package override. Preserve the
   target, identity and current allowlist.
2. [Check the selected daemon version](NIXOS.md#prepare-the-private-identity-and-boot-storage)
   and verify the existing public ID with `id`. Skip `init`.
   [Build and install the boot entry](NIXOS.md#install-the-boot-entry).
   Stop on any failure.
3. Update each client using its installation method below. Compare
   `peerunlock --version` or the app's bundled native library version with
   the selected daemon. Verify the saved IDs. Stop on any unexpected change.
4. [Test console recovery and a remote unlock](QUICKSTART.md#test-recovery-then-try-a-remote-boot)
   on the new entry. Confirm normal boot independently before retiring the
   recovery entry.

### Desktop

- **Nix** — [update a Nix profile](https://github.com/peerunlock/peerunlock-nixos#nix-profile)
  or [update with NixOS or Home Manager](https://github.com/peerunlock/peerunlock-nixos#nixos-and-home-manager).
- **Standalone** — verify and extract the new [Linux](LINUX.md) or
  [Apple Silicon](MACOS.md) archive in a fresh directory. Check
  `./peerunlock --version`. On Linux repeat the install step. On macOS,
  if you used the guide's symlink, check it with `ls -l "$HOME/.local/bin/peerunlock"`
  and use `ln -sfn "$PWD/peerunlock" "$HOME/.local/bin/peerunlock"` from the
  new permanent directory to replace that symlink. Keep the old directory.

### Android

[Update the app in place](https://github.com/peerunlock/peerunlock-android#update-the-app).
**Uninstalling or clearing app data removes the phone's identity,
enrollments and saved passphrases.**

## Roll back safely

If the new entry fails, select a known-good entry at the boot menu and unlock
locally. **Disconnect networking before booting an obsolete or suspect entry.**
It can expose an old listener, private identity or revoked allowlist even if
you use the console.

[Roll back the distribution input and lock](https://github.com/peerunlock/peerunlock-nixos#nixos-and-home-manager).
Keep security fixes, current identities and revocations intact. Rebuild and
[install the entry](NIXOS.md#install-the-boot-entry). Repeat the recovery
test. Resume remote use only with a safe, matching client and daemon.

Restore the matching desktop client from its verified archive, declarative
pin or [Nix profile generation](https://github.com/peerunlock/peerunlock-nixos#nix-profile).
Profile rollback restores the **whole profile**.

If Android cannot use the restored release, use the console
or a matching authorized desktop client. Avoid uninstalling the app to
downgrade. [Recover a lost identity](MANAGING-IDENTITIES.md#revoke-or-replace-an-identity)
