"""Run only in the disposable installer or its installed stage-2 guest."""
import gzip
import hashlib
import json
import os
from pathlib import Path
import pwd
import runpy
import signal
import stat
import subprocess
import sys
import zlib


def run(*args, data=None):
    return subprocess.run(args, input=data, check=True, stdout=subprocess.PIPE).stdout


source = Path("/etc/peerunlock/identity")
disk = Path("/dev/disk/by-id/virtio-root")
volumes = {
    "cryptroot": (2, "3270a759-c596-40ca-b7af-3ba9638a97d4"),
    "cryptswap": (3, "eda8896a-80b2-42ab-9d38-5bc4152f09ac"),
}


def prepare(profile="direct"):
    assert profile in ("direct", "reserve")
    # Refuse anything except the harness's blank, unmounted 8 GiB virtio disk.
    assert disk.resolve(strict=True) == Path("/dev/vda")
    assert run("blockdev", "--getsize64", disk).strip() == str(8192 << 20).encode()
    assert run("lsblk", "-nr", "-o", "TYPE", disk).split() == [b"disk"]
    assert not run("lsblk", "-nr", "-o", "MOUNTPOINTS", disk).strip()
    assert not list(Path("/sys/class/block/vda/holders").iterdir())
    assert subprocess.run(["blkid", "-p", disk], stdout=subprocess.DEVNULL).returncode == 2
    run("parted", "-s", disk, "--", "mklabel", "gpt",
        "mkpart", "ESP", "fat32", "1MiB", "513MiB", "set", "1", "esp", "on",
        "mkpart", "system", "513MiB", "7936MiB", "mkpart", "paging", "7936MiB", "100%")
    run("udevadm", "settle")
    run("mkfs.vfat", "-F32", "-n", "PUESP", f"{disk}-part1")
    # Same public fixture derivation as the client PTY. No disk key in argv,
    # environment, disk file, store or console log.
    sid = Path("/run/test-server-id").read_bytes().strip()
    secret = hashlib.sha256(b"peerunlock-vm-only/vault" + sid).hexdigest().encode()
    kdf = (["--pbkdf-memory", "1048576", "--pbkdf-parallel", "2", "--pbkdf-force-iterations", "4"]
           if profile == "reserve" else ["--pbkdf-memory", "32768", "--iter-time", "200"])
    for name, (part, uuid) in volumes.items():
        raw = f"{disk}-part{part}"
        run("cryptsetup", "luksFormat", "--batch-mode", "--type", "luks2",
            "--uuid", uuid, "--pbkdf", "argon2id", *kdf, "--key-file", "-", raw, data=secret)
        run("cryptsetup", "open", "--key-file", "-", raw, name, data=secret)
    run("mkfs.ext4", "-q", "/dev/mapper/cryptroot")
    run("mkswap", "/dev/mapper/cryptswap")
    run("mount", "--mkdir", "/dev/mapper/cryptroot", "/mnt")
    run("mount", "--mkdir", "-o", "uid=0,gid=0,fmask=0077,dmask=0077",
        f"{disk}-part1", "/mnt/boot")
    (Path("/mnt") / "encrypted-root-marker").write_bytes(sid)


def private_file(path):
    info = path.lstat()
    assert stat.S_ISREG(info.st_mode) and info.st_uid == info.st_gid == 0
    assert stat.S_IMODE(info.st_mode) in (0o400, 0o600) and info.st_size == 32


def denied(path):
    # Actually open it as nobody. An absent file or broken symlink is a failure.
    assert path.is_file()
    nobody = pwd.getpwnam("nobody")
    result = subprocess.run([sys.executable, "-c",
        "import errno, os, sys\ntry: os.open(sys.argv[1], os.O_RDONLY)\n"
        "except PermissionError as e: sys.exit(0 if e.errno == errno.EACCES else 1)\n"
        "sys.exit(1)", path], user=nobody.pw_uid, group=nobody.pw_gid, extra_groups=[])
    assert result.returncode == 0


def entry(boot):
    default, = [line.split()[1] for line in (boot / "loader/loader.conf").read_text().splitlines()
                if line.startswith("default ")]
    path = boot / "loader/entries" / default
    assert path.is_file() and path.name == default
    return path


def artifact(boot):
    path, = [line.split()[1] for line in entry(boot).read_text().splitlines()
             if line.startswith("initrd ")]
    image = boot / path.lstrip("/")
    assert image.resolve(strict=True).is_relative_to(boot)
    return image


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").digest()


def inspect(root, system, keyname, reader):
    root = Path(root)
    key = root / "etc/peerunlock" / keyname
    private_file(key)
    installed = artifact(root / "boot")
    denied(key)
    denied(installed)
    pristine = (Path(system) / "initrd").read_bytes()
    newc = runpy.run_path(reader)
    members = newc["members"]
    with installed.open("rb") as f:
        assert f.read(len(pristine)) == pristine
        suffix = f.read()
    # The pinned generic appender uses the fixture's configured gzip. The
    # final, four-byte-aligned archive is raw newc; inspect every member.
    decoder = zlib.decompressobj(16 + zlib.MAX_WBITS)
    other = decoder.decompress(suffix)
    assert decoder.eof
    padding = -(installed.stat().st_size - len(decoder.unused_data)) % 4
    assert decoder.unused_data[:padding] == bytes(padding)
    identity = decoder.unused_data[padding:]
    assert identity.startswith(b"070701")
    seed = key.read_bytes()
    image = gzip.decompress(pristine)
    assert all(seed not in part for part in (pristine, image, other))
    final = Path("etc/peerunlock/identity")
    links = set()
    for part in (image, other):
        newc["check"](part, links)
    records = [(fields, pos) for name, fields, pos in members(other)
               if Path(os.fsdecode(name)) == Path(".initrd-secrets/etc/fixture-provisioned/nested/record")]
    (fields, pos), = records
    assert fields[1:4] == (0o100640, 0, 0)
    assert other[pos:pos + fields[6]] == (root / "etc/fixture-input/nested/record").read_bytes()
    directory, file = members(identity)
    assert directory[0] == b"etc/peerunlock" and stat.S_ISDIR(directory[1][1])
    name, fields, pos = file
    assert name == os.fsencode(final) and fields[1:5] == (0o100400, 0, 0, 1) and fields[6] == 32
    assert identity[pos:pos + 32] == seed
    # Keep an independent reader of the newc writer's output. Extract only
    # to this process's private pipe in the guest.
    assert run("cpio", "-it", "--quiet", data=identity).splitlines() == [directory[0], name]
    assert run("cpio", "-i", "--quiet", "--to-stdout", os.fsdecode(name), data=identity) == seed


def recover(reader):
    # First real remote boot used the still-installed prior entry after the
    # rejected new generation. Retry the normal boot action from stage 2.
    profile = Path("/nix/var/nix/profiles/system").resolve(strict=True)
    running = Path("/run/current-system").resolve(strict=True)
    assert profile != running
    boot = Path("/boot")
    old_entry, old_image = entry(boot), artifact(boot)
    assert f"init={running}/init" in old_entry.read_text()
    good = digest(old_entry), digest(old_image)
    update = subprocess.run([profile / "bin/switch-to-configuration", "boot"], check=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    assert b"failed to update initrd secrets for an older generation" in update.stdout
    assert entry(boot) != old_entry and artifact(boot) != old_image
    assert f"init={profile}/init" in entry(boot).read_text()
    assert (digest(old_entry), digest(old_image)) == good
    inspect("/", profile, "identity", reader)


def verify(sid, attempts, fault, profile="direct"):
    assert Path("/run/fixture-started-locked").is_file()
    assert Path("/encrypted-root-marker").read_text() == sid
    private_file(source)
    assert run("peerunlockd", "--identity-file", source, "id").decode().strip() == sid
    denied(source)
    boot = Path("/boot")
    assert run("findmnt", "-no", "FSTYPE", "-M", boot).strip() == b"vfat"
    assert boot.stat().st_dev == os.stat(f"{disk}-part1").st_rdev
    image = artifact(boot)
    for path in (boot, image):
        info = path.stat()
        assert info.st_uid == 0 and info.st_mode & 0o077 == 0
    denied(image)
    for name, (part, uuid) in volumes.items():
        raw = Path(f"{disk}-part{part}").resolve(strict=True)
        assert Path(f"/dev/disk/by-uuid/{uuid}").samefile(raw)
        assert run("cryptsetup", "luksUUID", raw).decode().strip() == uuid
        header = json.loads(run("cryptsetup", "luksDump", "--dump-json-metadata", raw))
        assert len(header["keyslots"]) == 1 and not header["tokens"]
        kdf = next(iter(header["keyslots"].values()))["kdf"]
        assert kdf["type"] == "argon2id"
        if profile == "reserve":
            assert (kdf["memory"], kdf["time"], kdf["cpus"]) == (1048576, 4, 2)
        elif fault == "restart-pressure":
            assert (kdf["memory"], kdf["cpus"]) == (32768, 2)
        print(name, "Argon2id keyslot parameters", {k: kdf[k] for k in ("memory", "time", "cpus")})
        mapping = Path("/dev/mapper", name)
        dm = Path("/sys/class/block", mapping.resolve(strict=True).name)
        assert (dm / "dm/uuid").read_text().strip() == f"CRYPT-LUKS2-{uuid.replace('-', '')}-{name}"
        slave, = (dm / "slaves").iterdir()
        assert slave.name == raw.name and (dm / "dm/suspended").read_text().strip() == "0"
        print(f"{name} on {raw} with LUKS2 UUID {uuid}")
    root = os.stat("/dev/mapper/cryptroot").st_rdev
    assert b"rw" in run("findmnt", "-no", "OPTIONS", "-M", "/").strip().split(b",")
    assert os.stat("/").st_dev == root
    assert os.stat("/nix/store").st_dev == root
    swap, = Path("/proc/swaps").read_text().splitlines()[1:]
    assert Path(swap.split()[0]).samefile("/dev/mapper/cryptswap")
    assert int(swap.split()[2]) > 0
    print(f"/ and /nix/store on {os.major(root)}:{os.minor(root)}, active swap {swap.split()[2]} KiB")

    assert not Path("/run/fixture-staging-remains").exists()
    assert Path("/run/fixture-other-secret").read_text().split()[0] == digest(
        Path("/etc/fixture-input/nested/record")).hex()
    credential = Path("/run/fixture-credential").read_text().strip()
    if fault == "absent-identity":
        assert credential == "missing"
    else:
        stage1_size = 0 if fault == "invalid-identity" else 32
        assert credential in {f"0:400:{stage1_size}", f"0:600:{stage1_size}"}
    record = Path("/run/peerunlockd.attempt")
    if fault in ("invalid-identity", "absent-identity"):
        assert not record.exists()
    elif fault == "invalid-history":
        assert record.read_bytes() == b"PUHIST1\nx"
        assert record.stat().st_ino == int(Path("/run/fixture-corrupt-inode").read_text())
    else:
        history = record.read_bytes()
        assert history.startswith(b"PUHIST1\n") and len(history) == 8 + 56 * int(attempts)
        print(f"retired local publications {(len(history) - 8) // 56}")
    # Check the regular, seed-sized files on /run's own tmpfs, including hidden
    # directories. Avoid procfs, Nix store symlinks, sockets and device files.
    seed = source.read_bytes()
    for item in run("find", "-P", "/run", "-ignore_readdir_race", "-xdev", "-type", "f", "-size", "32c", "-print0").split(b"\0"):
        if item:
            try:
                assert Path(os.fsdecode(item)).read_bytes() != seed
            except FileNotFoundError:
                pass  # Transient PID file.
    for name in ("/.initrd-secrets/etc/peerunlock/identity",
                 "/run/credentials/peerunlock.service/identity", "/run/initramfs/etc/peerunlock/identity"):
        assert not Path(name).exists()
    if fault in ("none", "offline"):
        events = {}
        for line in run("journalctl", "-b", "-o", "json", "UNIT=peerunlock.service").splitlines():
            row = json.loads(line)
            if "MESSAGE_ID" in row:
                events[row["MESSAGE_ID"]] = int(row["__MONOTONIC_TIMESTAMP"])
        stopping = events.get("de5b426a63be47a7b6ac3eaac82e2f6f")
        stopped = events.get("9d1aaa27d60140bd96365438aad20286")
        if stopping is not None and stopped is not None:
            assert stopped >= stopping
            print(f"initrd daemon stop job {(stopped - stopping) / 1e6:.3f}s")
        else:
            print("initrd stop interval unavailable in the retained journal")
    assert not run("ss", "-Hlun", "sport = :4477").strip()
    assert subprocess.run(["pgrep", "-x", "peerunlockd"]).returncode == 1


def failed_start():
    data = run("journalctl", "-b", "-o", "json", "--output-fields=MESSAGE_ID,UNIT_RESULT,EXIT_CODE,EXIT_STATUS",
               "UNIT=peerunlock.service")
    rows = [json.loads(line) for line in data.splitlines()]
    assert any(r.get("EXIT_CODE") == "exited" and r.get("EXIT_STATUS") == "1" for r in rows)
    assert sum(r.get("MESSAGE_ID") == "7d4958e842da4a758f6c1cdc7b36dcc5" for r in rows) == 1
    assert all(r.get("MESSAGE_ID") != "5eb03494b6584870a536b337290809b3" for r in rows)


def pressure_result(profile, folder=Path("/run/fixture-pressure")):
    victim, pid, group, inode = (folder / "victim").read_text().split()
    restart_inode = int((folder / "restart-inode").read_text())
    assert restart_inode != int(inode), "restarted service reused the OOM victim's cgroup"
    allocator, membership = (folder / "allocator").read_text().split()
    assert int(allocator) != int(pid) and group.startswith("/sys/fs/cgroup/") and group.endswith("/peerunlock.service")
    assert membership == "0::" + group.removeprefix("/sys/fs/cgroup")
    stops = folder.parent / "fixture-peer-stops"
    status = dict(line.split("=", 1) for line in (folder / "victim-status").read_text().splitlines())
    assert status["InvocationID"] == victim and status["ExecMainPID"] == pid, status
    assert status["SubState"] == "auto-restart" and status["Result"] == "oom-kill", status
    assert int(status["ExecMainCode"]) == os.CLD_KILLED, status
    main_signal = signal.Signals(int(status["ExecMainStatus"]))
    assert main_signal == signal.SIGKILL, status
    result = f"{status['Result']} killed {main_signal.name.removeprefix('SIG')}"

    def counters(path):
        return {k: int(v) for k, v in (line.split() for line in path.read_text().splitlines())}

    before, after = counters(folder / "before"), counters(folder / "victim-events")
    for event in ("max", "oom", "oom_kill", "oom_group_kill"):
        assert after[event] > before[event], f"missing local {event} increment"
    peak = int((folder / "victim-peak").read_text())
    assert peak > 0

    samples = {}
    for name in ("charged", "swap-open"):
        stamp, peer, fixture = (folder / name).read_text().splitlines()
        uptime, invocation = stamp.split()
        assert invocation != victim
        sample = dict(uptime=float(uptime), invocation=invocation)
        for row, unit, mib in [(peer, "peerunlock.service", 56), (fixture, "fixture-restart@pressure.service", 8)]:
            label, shmem, current, swap = row.split()
            assert label == unit and min(int(shmem), int(current)) >= (mib << 20) and swap == "0", row
            sample[unit] = dict(shmem=int(shmem), current=int(current), swap=int(swap))
        samples[name] = sample
    new = samples["charged"]["invocation"]
    assert new == samples["swap-open"]["invocation"]
    # The victim hook can be killed before its first write. Its sibling captured
    # the victim above. The replacement must complete its own stop hook.
    observed_stops = {p.name for p in stops.iterdir()}
    assert observed_stops in ({new}, {new, victim}), observed_stops
    assert (stops / new / "result").read_text().split()[0] == "success"
    restart_before, restart_after = counters(folder / "restart-before"), counters(stops / new / "events")
    for event in ("max", "oom", "oom_kill", "oom_group_kill"):
        assert restart_before[event] == restart_after[event], (event, restart_before, restart_after)
    root_at = float((folder.parent / "fixture-root-open").read_text())
    assert samples["charged"]["uptime"] <= root_at <= samples["swap-open"]["uptime"]
    kdf_bytes = {"direct": 32 << 20, "reserve": 1 << 30}[profile]
    kdf_peaks = {name: int((folder / f"{name}-peak").read_text()) for name in volumes}
    assert all(size >= kdf_bytes for size in kdf_peaks.values()), kdf_peaks
    print(json.dumps(dict(victim=victim, main_pid=int(pid), allocator_pid=int(allocator),
                          cgroup=group, cgroup_inode=int(inode), restart_cgroup_inode=restart_inode,
                          allocator_membership=membership,
                          result=result, victim_status=status, before=before, after=after,
                          peak=peak, samples=samples, root_at=root_at,
                          restart_before=restart_before, restart_after=restart_after, kdf_peaks=kdf_peaks)))


def select_fault(name, boot="/boot"):
    recovery = ("invalid-identity", "absent-identity", "invalid-history", "offline", "console", "console-repeat", "console-control",
                "restart-limit", "restart-stop", "restart-switch", "restart-pressure")
    assert name in (*recovery, "link-loss", "restart-observe", "restart-shutdown", "none")
    path = entry(Path(boot))
    lines = path.read_text().splitlines()
    index, = [i for i, line in enumerate(lines) if line.startswith("options ")]
    args = [a for a in lines[index].split() if not a.startswith("rd.systemd.wants=fixture-")
            and a != "rd.systemd.mask=fixture-resources.service"]
    if name.startswith("restart-"):
        args.append(f"rd.systemd.wants=fixture-restart@{name.removeprefix('restart-')}.service")
    elif name == "console-control":
        args.append("rd.systemd.mask=fixture-resources.service")
    elif name not in ("none", "offline", "console", "console-repeat"):
        args.append(f"rd.systemd.wants=fixture-{name}.service")
    if name in recovery:
        args.append("rd.systemd.wants=fixture-console-ready.service")
    lines[index] = " ".join(args)
    path.write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    # Tracebacks need no data buffers, only identify the failing assertion.
    {"prepare": prepare, "inspect": inspect, "verify": verify, "recover": recover,
     "select-fault": select_fault, "failed-start": failed_start,
     "pressure-result": pressure_result}[sys.argv[1]](*sys.argv[2:])
