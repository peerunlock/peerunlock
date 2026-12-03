"""Enroll the disposable initrd, prepare images in the client VM and inspect the booted server."""
import hashlib
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile


def run(*args, data=None):
    return subprocess.run(args, input=data, stdout=subprocess.PIPE, check=True).stdout


def enroll(staging, image_path, base_image, unit_file, placeholder, cid, cpio):
    template = Path(unit_file).read_text()
    command, = [line.removeprefix("ExecStart=") for line in template.splitlines() if line.startswith("ExecStart=")]
    args = shlex.split(command)
    assert template.count(placeholder) == 1 and args[args.index("--authorized-peer") + 1] == placeholder
    unit = Path("etc/systemd/system.control/peerunlock.service")
    (staging / unit.parent).mkdir(parents=True)
    (staging / unit).write_text(template.replace(placeholder, cid))
    with image_path.open("xb") as image:
        os.fchmod(image.fileno(), 0o600)
        with open(base_image, "rb") as base:
            shutil.copyfileobj(base, image)
        image.write(bytes(-image.tell() % 4))
        image.flush()
        members = f"smoke\nsmoke/identity\n{unit.parent}\n{unit}\n".encode()
        subprocess.run([cpio, "--quiet", "-o", "-H", "newc", "--owner=0:0"],
                       cwd=staging, input=members, stdout=image, check=True)


def prepare(sid, volumes):
    password = hashlib.sha256(b"peerunlock-vm-only/vault" + sid.encode()).hexdigest().encode()
    # cryptsetup allocates loop devices for these new regular files. Export only
    # closed images, after detaching their mappings, to the driver's private share.
    with tempfile.TemporaryDirectory() as tmp:
        for name, uuid in volumes:
            image = Path(tmp, name + ".raw")
            with image.open("xb") as f:
                os.fchmod(f.fileno(), 0o600)
                f.truncate((256 if name == "cryptroot" else 64) << 20)
            run("cryptsetup", "luksFormat", "--batch-mode", "--type", "luks2", "--uuid", uuid,
                "--pbkdf", "argon2id", "--pbkdf-memory", "32768", "--pbkdf-parallel", "2",
                "--pbkdf-force-iterations", "4", "--key-file", "-", image, data=password)
            run("cryptsetup", "open", "--key-file", "-", image, name, data=password)
            mapping = Path("/dev/mapper", name)
            if name == "cryptroot":
                run("mkfs.ext4", "-q", mapping)
                root = Path(tmp, "root")
                run("mount", "--mkdir", mapping, root)
                (root / "encrypted-root-marker").write_text(sid)
                run("umount", root)
            else:
                run("mkswap", mapping)
            run("cryptsetup", "close", name)
            assert not mapping.exists()
            run("cp", "--sparse=always", image, Path("/tmp/shared", image.name))


def retirement_extent(history, remote, started):
    if not history.exists() and not remote and not started:
        return "absent"
    record = history.read_bytes()
    assert record.startswith(b"PUHIST1\n") and len(record) == (64 if remote else 8)
    return str(len(record))


def verify(sid, volumes, remote):
    boot_id = Path("/proc/sys/kernel/random/boot_id").read_text().strip()
    assert Path("/run/smoke-started-locked").read_text().strip() == boot_id
    assert Path("/encrypted-root-marker").read_text() == sid
    for name, uuid in volumes:
        raw = Path("/dev/disk/by-id", "virtio-" + name).resolve(strict=True)
        assert raw.samefile("/dev/disk/by-uuid/" + uuid)
        dm = Path("/sys/class/block", Path("/dev/mapper", name).resolve(strict=True).name)
        assert (dm / "dm/uuid").read_text().strip() == f"CRYPT-LUKS2-{uuid.replace('-', '')}-{name}"
        slave, = (dm / "slaves").iterdir()
        assert slave.name == raw.name and (dm / "dm/suspended").read_text().strip() == "0"
    assert os.stat("/").st_dev == os.stat("/dev/mapper/cryptroot").st_rdev
    assert b"rw" in run("findmnt", "-no", "OPTIONS", "-M", "/").strip().split(b",")
    swap, = Path("/proc/swaps").read_text().splitlines()[1:]
    assert Path(swap.split()[0]).samefile("/dev/mapper/cryptswap") and int(swap.split()[2]) > 0
    run("systemctl", "is-active", "--quiet", "multi-user.target")
    assert subprocess.run(["pgrep", "-x", "peerunlockd"]).returncode == 1
    assert not run("ss", "-Haun", "sport = :61212").strip()
    assert not Path("/run/credentials/peerunlock.service/identity").exists()
    started = bool(run("journalctl", "-q", "-b", "-o", "cat", "UNIT=peerunlock.service",
                       "MESSAGE_ID=39f53479d3a045ac8e11786248231fbf").strip())
    assert not remote or started, "missing initrd peerunlock.service start"
    if remote:
        journal = run("journalctl", "-q", "-b", "-u", "peerunlock", "-o", "cat").splitlines()
        assert b"UDP listen addresses [0.0.0.0, ::], port 61212, mode direct and relay" in journal
        assert b"Bound UDP sockets: [0.0.0.0:61212, [::]:61212]" in journal
    extent = retirement_extent(Path("/run/peerunlockd.attempt"), remote, started)
    print(boot_id, extent)


if __name__ == "__main__":
    mode, sid, root_uuid, swap_uuid = sys.argv[1:]
    volumes = [("cryptroot", root_uuid), ("cryptswap", swap_uuid)]
    if mode == "prepare":
        prepare(sid, volumes)
    else:
        assert mode in ("remote", "manual")
        verify(sid, volumes, mode == "remote")
