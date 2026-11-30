"""Runs as the foreground serial service on the disposable, offline installer ISO."""

import getpass
import json
import os
import re
import subprocess
import sys
import time
import warnings
from pathlib import Path

DISK = Path("/dev/disk/by-id/virtio-peerunlock-lab")
RECEIPT = Path("/dev/virtio-ports/org.peerunlock.install-id")


def output(*args):
    return subprocess.check_output(args).strip()


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def wait_device(path):
    for _ in range(100):
        if path.exists():
            return
        time.sleep(0.1)
    raise RuntimeError(f"missing installer device {path}")


def verify_disk(settings):
    wait_device(DISK)
    run("udevadm", "settle")
    if not (DISK.resolve(strict=True) == Path("/dev/vda")
            and DISK.is_block_device()
            and int(output("blockdev", "--getsize64", DISK)) == (settings["diskGiB"] << 30)
            and output("lsblk", "-nr", "-o", "TYPE", DISK) == b"disk"
            and not output("lsblk", "-nr", "-o", "MOUNTPOINTS", DISK)
            and not any(Path("/sys/class/block/vda/holders").iterdir())
            and subprocess.run(["blkid", "-p", DISK], check=False, stdout=subprocess.DEVNULL).returncode == 2):
        raise RuntimeError("expected one blank, unused lab virtio disk of the configured size")


def prepare(settings):
    verify_disk(settings)
    # Refuse getpass's echoing fallback if the serial tty cannot disable echo.
    warnings.simplefilter("error", getpass.GetPassWarning)
    secret = getpass.getpass("New disposable LUKS passphrase: ").encode()
    if not 1 <= len(secret) <= 255 or b"\0" in secret:
        raise ValueError("enter 1 to 255 UTF-8 bytes without NUL")
    if getpass.getpass("Confirm disposable LUKS passphrase: ").encode() != secret:
        raise ValueError("passphrases differ")

    swap_start = f"{settings['diskGiB'] * 1024 - 1024}MiB"
    run("parted", "-s", DISK, "--", "mklabel", "gpt", "mkpart", "ESP", "fat32",
        "1MiB", "513MiB", "set", "1", "esp", "on", "mkpart", "system", "513MiB",
        swap_start, "mkpart", "paging", swap_start, "100%")
    run("udevadm", "settle")
    run("mkfs.vfat", "-F32", "-n", "PUESP", f"{DISK}-part1")
    for idx, kind in enumerate(("root", "swap"), 2):
        raw = f"{DISK}-part{idx}"
        run("cryptsetup", "luksFormat", "--type", "luks2", "--batch-mode", "--uuid",
            settings[kind + "Uuid"], "--key-file", "-", raw, input=secret)
        run("cryptsetup", "open", "--key-file", "-", raw, "crypt" + kind, input=secret)
    del secret
    run("mkfs.ext4", "-q", "/dev/mapper/cryptroot")
    run("mkswap", "/dev/mapper/cryptswap")
    run("mount", "--mkdir", "/dev/mapper/cryptroot", "/mnt")
    run("mount", "--mkdir", "-o", "uid=0,gid=0,fmask=0077,dmask=0077", f"{DISK}-part1", "/mnt/boot")


def install(target, settings):
    wait_device(RECEIPT)
    prepare(settings)
    directory = Path("/mnt/etc/peerunlock")
    directory.parent.mkdir(exist_ok=True)
    directory.parent.chmod(0o755)
    directory.mkdir(mode=0o700)
    identity = directory / "identity"
    public = output("peerunlockd", "--identity-file", identity, "init")
    if not re.fullmatch(b"[0-9a-f]{64}", public):
        raise RuntimeError("invalid public endpoint ID from daemon")
    Path("/mnt/encrypted-root-marker").write_bytes(public + b"\n")
    run("nixos-install", "--root", "/mnt", "--system", target, "--no-channel-copy",
        "--no-root-passwd", stdin=subprocess.DEVNULL, umask=0o022)
    if output("peerunlockd", "--identity-file", identity, "id") != public:
        raise RuntimeError("installed identity mismatch")
    run("umount", "-R", "/mnt")
    run("cryptsetup", "close", "cryptswap")
    run("cryptsetup", "close", "cryptroot")
    run("sync")
    # This installer-only port carries one public ID after clean disassembly.
    with RECEIPT.open("wb", buffering=0) as port:
        port.write(public + b"\n")
    print("Installed server public ID:", public.decode(), flush=True)


if __name__ == "__main__":
    os.umask(0o077)
    install(sys.argv[1], json.loads(Path(sys.argv[2]).read_text()))
