"""SEC-001 checks for the disposable NixOS installer VM only."""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import pwd
import socket
import stat
import subprocess
import sys
import tempfile
import uuid


def source_cases(system):
    appender = json.loads((Path(system) / "boot.json").read_text())["org.nixos.bootspec.v1"]["initrdSecrets"]
    assert (Path(system) / "append-initrd-secrets").samefile(appender)
    # The installer VM has a separate root from the system under /mnt.
    directory = Path("/etc/peerunlock")
    directory.mkdir(mode=0o700)
    key = directory / "identity"
    nobody = pwd.getpwnam("nobody").pw_uid
    with tempfile.TemporaryDirectory(dir="/run") as tmp:
        image = Path(tmp) / "scratch"
        prefix = b"pristine fixture"
        image.write_bytes(prefix)

        def reject():
            result = subprocess.run([appender, image], capture_output=True, timeout=5)
            assert result.returncode != 0 and b"PeerUnlock identity" in result.stderr
            assert image.read_bytes() == prefix

        reject()  # missing
        key.mkdir()
        (key / "sentinel").touch()
        reject()
        (key / "sentinel").unlink()
        key.rmdir()
        key.symlink_to(image)
        reject()
        key.unlink()
        os.mkfifo(key, 0o600)
        reject()
        key.unlink()
        with socket.socket(socket.AF_UNIX) as sock:
            sock.bind(str(key))
            reject()
        key.unlink()
        for kind in (stat.S_IFCHR, stat.S_IFBLK):
            os.mknod(key, kind | 0o600, os.makedev(511, 0))
            reject()
            key.unlink()

        key.write_bytes(os.urandom(32))
        for mode in (0o644, 0o660, 0o700, 0o4400, 0o2400):
            key.chmod(mode)
            assert stat.S_IMODE(key.stat().st_mode) == mode, f"fixture failed to set mode {mode:04o}"
            reject()
        for mode in (0o600, 0o400):
            key.chmod(mode)
            subprocess.run([appender, "--check"], check=True, timeout=5)
        alias = directory / "alias"
        os.link(key, alias)
        reject()
        alias.unlink()
        os.chown(key, nobody, 0)
        reject()
        os.chown(key, 0, 0)
        os.chown(directory, nobody, 0)
        reject()
        os.chown(directory, 0, 0)
        directory.chmod(0o777)
        reject()
        directory.chmod(0o700)
        real = directory.with_name("peerunlock-test-original")
        directory.rename(real)
        directory.symlink_to(real)
        reject()
        directory.unlink()
        real.rename(directory)
        for size in (0, 31, 33, 1 << 30):
            os.truncate(key, size)
            reject()
        key.unlink()
    directory.rmdir()


def setup_target():
    root = Path("/mnt")
    nested = root / "etc/fixture-input/nested"
    nested.mkdir(parents=True)
    record = nested / "record"
    record.write_bytes(os.urandom(97))
    record.chmod(0o640)
    # The pinned loader includes machine-id in entry contents and names.
    (root / "etc/machine-id").write_text(uuid.uuid4().hex + "\n")


def inventory(boot, marker):
    hashes = {}
    for path in boot.rglob("*"):
        if path.is_file():
            data = path.read_bytes()
            assert marker not in data, "invalid source data on ESP"
            assert not path.name.endswith(".tmp"), "temporary boot artifact left behind"
            hashes[path.relative_to(boot)] = hashlib.sha256(data).digest()
    return hashes


def reject_generation(system, installer):
    root = Path("/mnt")
    boot = root / "boot"
    key = root / "etc/peerunlock/identity"
    held = key.with_name("held")
    key.with_name("previous").rename(held)
    key.mkdir()
    sentinel = key / "sentinel"
    marker = os.urandom(96)
    sentinel.write_bytes(marker)
    good = inventory(boot, marker)
    managed = [p for p in good if p.is_relative_to("EFI/nixos") or p.is_relative_to("loader/entries")
               or p == Path("loader/loader.conf")]
    assert any(p.suffix == ".conf" for p in managed) and any(p.name.endswith("-initrd.efi") for p in managed)

    # An actual read or even an ordinary open of the only file containing
    # the marker would be observable, including while the ESP temp exists.
    # Calibrate the watch, then run each installer synchronously with no
    # sentinel descriptor inherited by either process.
    libc = ctypes.CDLL(None, use_errno=True)
    watch = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
    assert watch >= 0
    try:
        assert libc.inotify_add_watch(watch, os.fsencode(sentinel), 0x01 | 0x20) >= 0  # ACCESS | OPEN
        with sentinel.open("rb") as stream:
            stream.read(1)
        assert os.read(watch, 4096)
        commands = [
            (["nixos-install", "--root", root, "--system", system, "--no-channel-copy", "--no-root-passwd"],
             b"peerunlockIdentity"),
            # Call the same stock loader directly to exercise the actual
            # generation appender even though the ordinary pre-switch guard
            # already rejected the incoming source.
            (["nixos-enter", "--root", root, "--", installer, system], b"failed to create initrd secrets!"),
        ]
        for command, expected in commands:
            result = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                    stderr=subprocess.STDOUT, timeout=600)
            assert result.returncode != 0, f"{command[0]} accepted the invalid source"
            assert b"PeerUnlock identity rejected" in result.stdout and expected in result.stdout, (
                f"{command[0]} failed outside the expected identity rejection path (exit {result.returncode})")
            try:
                os.read(watch, 4096)
            except BlockingIOError:
                pass
            else:
                raise AssertionError("invalid source opened during boot installation")
            after = inventory(boot, marker)
            # Includes compressed images as opaque bytes. Also reject new
            # compressed managed files even if they do not contain a raw marker.
            assert all(after.get(p) == good[p] for p in managed)
            assert not any(p not in good for p in after if p.is_relative_to("EFI/nixos")
                           or p.is_relative_to("loader/entries"))
    finally:
        os.close(watch)
    sentinel.unlink()
    key.rmdir()
    held.rename(key)
    key.chmod(0o400)
    # Leave the previous entry selected. The fixture boots it before retrying.


if __name__ == "__main__":
    assert os.getuid() == 0 and Path("/run/test-server-id").is_file()
    assert Path("/dev/disk/by-id/virtio-root").resolve(strict=True) == Path("/dev/vda")
    {"sources": source_cases, "setup": setup_target, "reject": reject_generation}[sys.argv[1]](*sys.argv[2:])
