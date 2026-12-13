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

1. Follow the [Nix distribution's update instructions](https://github.com/peerunlock/peerunlock-nixos#pin-update-and-roll-back)
   with the [matching release tag](NIXOS.md#import-the-module). If migrating from a
   source build, add the distribution input, replace the old module import
   and remove any `boot.initrd.services.peerunlock.package` override that
   selects the old daemon. Preserve the target, identity and current
   authorized peers. Review the lock changes.
2. [Check the selected daemon version](NIXOS.md#prepare-the-private-identity-and-boot-storage)
   and verify the existing public ID with `id`. Skip `init`.
   [Build and install the boot entry](NIXOS.md#install-the-boot-entry).
   Stop on any failure.
3. Update each client using its installation method below. Compare
   `peerunlock --version` or the app's bundled version with the selected
   daemon. Verify the saved IDs. Stop on any unexpected change.
4. [Test console recovery and a remote unlock](QUICKSTART.md#test-recovery-then-try-a-remote-boot)
   on the new entry. Confirm normal boot independently before retiring the
   recovery entry.

### Desktop

- **NixOS or Home Manager** — update the same distribution input in the
  client flake if separate, then rebuild and activate the client configuration.
- **Nix profile** — use `nix profile history` to record the current profile
  version and `nix profile list` to identify the package. If its name is
  `peerunlock`, run `nix profile remove peerunlock`. Substitute the actual
  name if different. [Add the new pinned release](../../README.md#install-with-nix).
- **Standalone** — verify and extract the new [Linux](LINUX.md) or
  [Apple Silicon](MACOS.md) archive in a fresh directory. Check
  `./peerunlock --version`. On Linux repeat the install step. On macOS,
  if you used the guide's symlink, check it with `ls -l "$HOME/.local/bin/peerunlock"`
  and use `ln -sfn "$PWD/peerunlock" "$HOME/.local/bin/peerunlock"` from the
  new permanent directory to replace that symlink. Keep the old directory.

### Android

Check `mobile_library_version` in the app release's `build.json`.
[Verify the signed APK](https://github.com/peerunlock/peerunlock-android#verify-the-signing-identity)
and install it over the existing app. **Uninstalling or clearing app data
loses the phone's identity, enrollments and saved passphrases.** Check the
public ID under **Identity** and the saved servers after updating.

## Roll back safely

If the new entry fails, select a known-good entry at the boot menu and unlock
locally. **Disconnect networking before booting an obsolete or suspect entry.**
It can expose an old listener, private identity or revoked allowlist even if
you use the console.

Restore the previous distribution input and corresponding lock, keeping
security fixes, current identities and revocations intact. Rebuild and
[install the entry](NIXOS.md#install-the-boot-entry). Repeat the recovery
test. Resume remote use only with a safe, matching client and daemon.

Restore the matching desktop package from its verified archive or previous
declarative pin. For a Nix profile, `nix profile rollback --to 12` restores
the **whole profile** if 12 was the retained version you recorded. Use your
actual number from [Nix profile history](https://nix.dev/manual/nix/2.34/command-ref/new-cli/nix3-profile-rollback.html). A single step back after removing and adding can leave the
client absent. If Android cannot use the restored release, use the console
or a matching authorized desktop client. Avoid uninstalling the app to
downgrade. [Recover a lost identity](MANAGING-IDENTITIES.md#revoke-or-replace-an-identity)
