"""Check the evaluated lab service PATH and the prebuilt target, without a VM."""

import json
import os
import shutil
import subprocess
from pathlib import Path


def require_tools(path, commands, stage):
    for command in commands.split():
        if shutil.which(command, path=path) is None:
            raise SystemExit(f"{stage}: missing {command} on PATH")


def check(env):
    service_path = env["servicePath"]
    # install.py, then nixos-install --system and nixos-enter up to chroot.
    require_tools(service_path, "udevadm blockdev lsblk blkid parted mkfs.vfat cryptsetup mkfs.ext4 "
                  "mkswap mount umount peerunlockd sync nixos-install", "lab-install")
    require_tools(service_path, "nix-env realpath stat dirname mktemp rm mkdir touch ln cat "
                  "nixos-enter id unshare chmod readlink install chroot", "nixos-install / nixos-enter")
    nix_env = Path(shutil.which("nix-env", path=service_path))
    if not nix_env.samefile(Path(env["installerNix"]) / "bin/nix-env"):
        raise SystemExit("lab-install: nix-env must come from the installer's configured nix.package")

    target = Path(env["targetSystem"])
    closure = set(map(Path, (Path(env["targetClosure"]) / "store-paths").read_text().splitlines()))
    # Only store outputs copied to the new root can satisfy inherited PATH lookups there.
    chroot_dirs = [d for d in service_path.split(os.pathsep) if Path(d).parent in closure]
    require_tools(os.pathsep.join(chroot_dirs), "mount umount rmdir", "nixos-enter target shell")

    bootspec = json.loads((target / "boot.json").read_text())["org.nixos.bootspec.v1"]
    if not bootspec.get("initrdSecrets"):
        raise SystemExit("lab target: boot spec is missing the initrd secret appender")
    appender = Path(bootspec["initrdSecrets"])
    if not appender.samefile(target / "append-initrd-secrets"):
        raise SystemExit("lab target: Bootspec and toplevel appenders disagree")
    # nixos-enter and the systemd-boot builder use absolute paths for these.
    for exe in (target / "activate", target / "sw/bin/bash", target / "sw/bin/systemd-tmpfiles",
                target / "bin/switch-to-configuration", Path(env["bootInstaller"]),
                target / "systemd/bin/bootctl", Path(env["targetFindmnt"]),
                Path(env["targetNix"]) / "bin/nix-env", Path(env["targetPython"]), appender):
        if (not exe.is_file() or not os.access(exe, os.X_OK)
                or not any(p in closure for p in (exe, *exe.parents))):
            raise SystemExit(f"lab target: missing executable in installed closure: {exe}")
    # Exercise the actual Bootspec wrapper, isolated interpreter and stdlib
    # imports. --help never looks up the installation identity.
    if subprocess.check_output([appender, "--help"], text=True).strip() != (
            "Append the validated PeerUnlock identity to INITRD_FILE"):
        raise SystemExit("lab target: expected the PeerUnlock single-file appender")


if __name__ == "__main__":
    check(os.environ)
