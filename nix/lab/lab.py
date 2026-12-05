"""Single-user x86_64 KVM lab. All QEMU writable paths are fixed, relative names."""

import argparse
import fcntl
import json
import os
import platform
import re
import shutil
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time
import uuid
from contextlib import chdir, contextmanager
from pathlib import Path

META = Path("lab.json")
DISK = Path("disk.qcow2")
RECEIPT = Path("install-id")
READY = Path("server-id")
QEMU_LOG = Path("qemu.stderr.log")
FILES = (DISK, RECEIPT, Path("code.fd"), Path("vars.fd"), Path("guest.nix"), Path("relay.nft"))
SOCKETS = ("control.sock", "serial.sock")
ID = re.compile(r"[0-9a-f]{64}")
FORMAT = "peerunlock-lab-v1"


class LabError(Exception):
    pass


def arguments(argv):
    parser = argparse.ArgumentParser(prog="lab", description="Disposable encrypted PeerUnlock KVM guest")
    default = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "peerunlock/lab"
    parser.add_argument("--state", type=Path, default=default, help=f"absolute lab directory (default {default})")
    commands = parser.add_subparsers(dest="command", required=True)
    create = commands.add_parser("create", help="install a new guest in the foreground")
    create.add_argument("--authorized-peer", required=True, action="append", metavar="HEX_ID")
    create.add_argument("--relay-only", action="store_true", help="block direct peer UDP in this guest's initrd")
    create.add_argument("--measure-resources", action="store_true", help="sample initrd cgroups into /run on this lab")
    for flag, default, low, high in [("cpus", 2, 1, 64), ("memory-mib", 4096, 4096, 65536),
                                     ("disk-gib", 24, 16, 128)]:
        create.add_argument("--" + flag, type=int, default=default, help=f"{low}–{high}, default {default}")
    start = commands.add_parser("start", help="cold boot the installed disk in the background")
    start.add_argument("--offline", action="store_true", help="boot without a virtual network interface")
    commands.add_parser("console", help="attach to serial console (Ctrl-] detaches)")
    commands.add_parser("status", help="show installation and QEMU state").add_argument(
        "--network", action="store_true", help="show QEMU's current NAT flow metadata")
    commands.add_parser("interrupt-link", help="briefly disconnect one measurement guest's virtual NIC")
    commands.add_parser("stop", help="request ACPI shutdown").add_argument(
        "--force", action="store_true", help="cut guest power via the private QEMU monitor")
    commands.add_parser("destroy", help="remove the stopped lab").add_argument(
        "--confirm", required=True, metavar="LAB_UUID", help="copy the lab UUID from status")
    args = parser.parse_args(argv)
    if args.command == "create":
        peers = args.authorized_peer
        if not all(ID.fullmatch(p) for p in peers) or len(set(peers)) != len(peers):
            parser.error("use distinct canonical public endpoint IDs (64 lowercase hex digits)")
        if not (1 <= args.cpus <= 64 and 4096 <= args.memory_mib <= 65536 and 16 <= args.disk_gib <= 128):
            parser.error("requested VM resources outside supported range (see create --help)")
    return args


def safe_location(path):
    if path.anchor != "/" or ".." in path.parts or path in (Path("/"), Path.home()):
        raise LabError("select a dedicated absolute state directory")
    if path.is_relative_to("/nix/store"):
        raise LabError("state must be outside the Nix store")
    for entry in [*reversed(path.parents), path]:
        if entry.is_symlink() or (entry / ".git").exists():
            raise LabError(f"refusing symlink or Git checkout at {entry}")
        if entry.exists():
            s = entry.stat()
            sticky_root = s.st_uid == 0 and s.st_mode & stat.S_ISVTX and entry != path
            if (not stat.S_ISDIR(s.st_mode) or s.st_uid not in (0, os.getuid())
                    or (s.st_mode & 0o022 and not sticky_root)):
                raise LabError(f"unsafe directory {entry}")


@contextmanager
def state_directory(path, create):
    safe_location(path)
    if create:
        path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
        path.mkdir(mode=0o700)  # Exclusive, even for an empty directory.
    fd = os.open(path, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        s = os.fstat(fd)
        if s.st_uid != os.getuid() or s.st_mode & 0o077:
            raise LabError("lab directory must be user-owned and private")
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise LabError("another lab operation is in progress") from None
        if not os.path.samestat(s, path.stat()):
            raise LabError("state directory changed during open")
        # Fixed relative filenames avoid QEMU option parsing and long socket paths.
        with chdir(fd):
            yield
    finally:
        os.close(fd)


def fingerprint(path):
    s = path.lstat()
    return [s.st_dev, s.st_ino]


def private_file(path):
    s = path.lstat()
    if not (stat.S_ISREG(s.st_mode) and s.st_uid == os.getuid() and s.st_nlink == 1 and not s.st_mode & 0o077):
        raise LabError(f"unsafe state file {path}")


def inventory():
    private_file(META)
    info = json.loads(META.read_text())
    if (info["format"] != FORMAT or info["directory"] != str(Path.cwd())
            or info["directoryId"] != fingerprint(Path(".")) or str(uuid.UUID(info["uuid"])) != info["uuid"]):
        raise LabError("lab marker does not match this directory")
    files = info["files"]
    base_files = {p.name for p in FILES}
    if set(files) not in (base_files, base_files | {QEMU_LOG.name}):
        raise LabError("unexpected file manifest")
    expected = set(files) | {META.name}
    if READY.exists():
        expected.remove(RECEIPT.name)
        expected.add(READY.name)
    entries = {p.name for p in Path(".").iterdir()}
    if entries - set(SOCKETS) != expected:
        raise LabError("missing or unrelated files in lab directory; inspect it before proceeding")
    for name in entries - {META.name}:
        p = Path(name)
        if name in SOCKETS:
            s = p.lstat()
            if not stat.S_ISSOCK(s.st_mode) or s.st_uid != os.getuid() or s.st_mode & 0o077:
                raise LabError(f"unexpected control or serial socket {p}")
        else:
            private_file(p)
            if fingerprint(p) != files[RECEIPT.name if p == READY else name]:
                raise LabError(f"state file replaced: {name}")
    if READY.exists() and (READY.stat().st_size != 65 or not ID.fullmatch(READY.read_text().strip())):
        raise LabError("invalid installation receipt")
    return info


def disk_lock(file):
    try:
        fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    return True


def qemu(info, fd, iso=None, *, offline=False):
    cfg = info["settings"]
    args = ["qemu-system-x86_64", "-machine", "q35,accel=kvm,dump-guest-core=off", "-cpu", "host", "-display", "none",
            "-no-reboot", "-monitor", "none", "-uuid", info["uuid"], "-rtc", "base=utc,clock=host",
            "-qmp", "unix:control.sock,server=on,wait=off",
            "-smp", str(cfg["cpus"]), "-m", str(cfg["memoryMiB"]),
            "-drive", "if=pflash,unit=0,format=raw,readonly=on,file=code.fd",
            "-drive", "if=pflash,unit=1,format=raw,file=vars.fd",
            "-add-fd", f"fd={fd},set=1,opaque=lab-disk-lock",
            "-blockdev", "driver=file,node-name=image,read-only=off,filename=/dev/fdset/1",
            "-blockdev", '{"driver":"qcow2","node-name":"disk","file":"image","backing":null}',
            "-device", "virtio-blk-pci,drive=disk,serial=peerunlock-lab"]
    if iso:
        return args + ["-nic", "none", "-boot", "order=d", "-cdrom", str(iso),
                       "-chardev", "stdio,id=installer,signal=off", "-serial", "chardev:installer",
                       "-device", "virtio-serial-pci",
                       "-chardev", "file,id=result,path=install-id",
                       "-device", "virtserialport,chardev=result,name=org.peerunlock.install-id"]
    if offline:
        nic = ["-nic", "none"]
    elif cfg.get("measureResources"):
        nic = ["-netdev", "user,id=labnet", "-device", "virtio-net-pci,id=lab-nic,netdev=labnet"]
    else:
        nic = ["-nic", "user,model=virtio-net-pci"]
    return args + ["-boot", "order=c", *nic,
                   "-serial", "unix:serial.sock,server=on,wait=off"]


def require_kvm():
    if not Path("/dev/kvm").is_char_device() or not os.access("/dev/kvm", os.R_OK | os.W_OK):
        raise LabError("the invoking user needs access to /dev/kvm")


def create(args, resources):
    settings = {"peers": {f"client-{i}": peer for i, peer in enumerate(args.authorized_peer, 1)},
                "rootUuid": str(uuid.uuid4()), "swapUuid": str(uuid.uuid4()), "relayOnly": args.relay_only,
                "cpus": args.cpus, "memoryMiB": args.memory_mib, "diskGiB": args.disk_gib,
                "measureResources": args.measure_resources, "buildIdentity": resources["buildIdentity"]}
    files = (*FILES, QEMU_LOG)
    for file in files:
        file.touch(mode=0o600, exist_ok=False)
    info = {"format": FORMAT, "uuid": str(uuid.uuid4()), "directory": str(Path.cwd()),
            "directoryId": fingerprint(Path(".")), "files": {p.name: fingerprint(p) for p in files},
            "settings": settings, "inputs": resources}
    META.write_text(json.dumps(info, indent=2) + "\n")
    for src, dest in [("firmware", "code.fd"), ("variables", "vars.fd"),
                      ("guest", "guest.nix"), ("rules", "relay.nft")]:
        shutil.copyfile(resources[src], dest)
    with tempfile.TemporaryDirectory() as temp:
        public = Path(temp) / "public"
        public.mkdir()
        shutil.copyfile(resources["enrollment"], public / "flake.nix")
        (public / "settings.json").write_text(json.dumps(settings))
        media = Path(temp) / "media"
        # Never import the state directory into Nix. Keep the ISO GC-rooted for installation.
        subprocess.run(["nix", "build", "--no-write-lock-file", "--out-link", media,
                        "--override-input", "nixpkgs", "path:" + resources["nixpkgsSource"],
                        "--override-input", "crane", "path:" + resources["craneSource"],
                        "--override-input", "peerunlock", "path:" + resources["peerunlockSource"],
                        f"path:{public}#packages.x86_64-linux.default"], check=True)
        iso, = (media / "iso").glob("*.iso")
        subprocess.run(["qemu-img", "create", "-f", "qcow2", DISK, f"{args.disk_gib}G"], check=True)
        inventory()
        with DISK.open("r+b") as disk, QEMU_LOG.open("wb") as log:
            if not disk_lock(disk):
                raise LabError("disk is in use")
            fd = disk.fileno()
            print("Booting the lab installer. Wait for the hidden passphrase prompt. "
                  "Press Enter on an empty line to redisplay it.", flush=True)
            try:
                subprocess.run(qemu(info, fd, iso.resolve(strict=True)), pass_fds=(fd,), stderr=log, check=True)
            except subprocess.CalledProcessError:
                print(f"Installer QEMU diagnostics are in {QEMU_LOG.resolve()}", file=sys.stderr)
                raise
        if RECEIPT.stat().st_size != 65 or not re.fullmatch(rb"[0-9a-f]{64}\n", RECEIPT.read_bytes()):
            raise LabError("incomplete installation; guest did not return a public ID. "
                           f"Guest errors appear on the console. QEMU stderr is in {QEMU_LOG.resolve()}")
        RECEIPT.rename(READY)
    public_id = READY.read_text().strip()
    print(f"Installed server {public_id}\nAfter independent verification: peerunlock pair lab {public_id}")


class Monitor:
    def __init__(self, stream):
        self.stream = stream

    def read(self):
        line = self.stream.readline(65537)
        if not line or len(line) > 65536:
            raise LabError("invalid QMP response")
        return json.loads(line)

    def execute(self, command, **arguments):
        self.stream.write(json.dumps({"execute": command, "arguments": arguments}).encode() + b"\n")
        if command == "quit":
            return  # QEMU may exit before replying. The caller waits for the disk lock.
        for _ in range(32):
            reply = self.read()
            if "return" in reply:
                return reply["return"]
            if "event" not in reply:
                break
        raise LabError(f"QEMU rejected {command}")


@contextmanager
def monitor(info):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(3)
        sock.connect("control.sock")
        _, uid, _ = struct.unpack("3i", sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
        if uid != os.getuid():
            raise LabError("unexpected QEMU monitor owner")
        with sock.makefile("rwb", buffering=0) as stream:
            mon = Monitor(stream)
            if "QMP" not in mon.read():
                raise LabError("invalid QEMU greeting")
            mon.execute("qmp_capabilities")
            if mon.execute("query-uuid").get("UUID") != info["uuid"]:
                raise LabError("QEMU UUID does not match this lab")
            yield mon


def start(info, disk, offline):
    # The image was created standalone. Reject external data files or backing
    # references before QEMU can interpret filenames from a changed header.
    header = disk.read(80)
    if (len(header) != 80 or header[:8] != b"QFI\xfb\0\0\0\3"
            or any(header[8:20]) or int.from_bytes(header[72:80], "big") & 4):
        raise LabError("expected the standalone qcow2 v3 lab image")
    fd = disk.fileno()
    if QEMU_LOG.name not in info["files"]:
        # Existing v1 labs acquire the same inventoried private log on their next boot.
        with tempfile.TemporaryDirectory(dir=".") as staging:
            updated = Path(staging) / META
            QEMU_LOG.touch(mode=0o600, exist_ok=False)
            try:
                info["files"][QEMU_LOG.name] = fingerprint(QEMU_LOG)
                updated.write_text(json.dumps(info, indent=2) + "\n")
                updated.replace(META)
            except BaseException:
                QEMU_LOG.unlink()
                raise
    with QEMU_LOG.open("wb") as log:
        process = subprocess.Popen(qemu(info, fd, offline=offline), pass_fds=(fd,), start_new_session=True,
                                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=log)
    try:
        for _ in range(100):
            if process.poll() is not None:
                raise LabError(f"QEMU failed at startup (exit {process.returncode}); see {QEMU_LOG.resolve()}")
            try:
                with monitor(info):
                    print("Running. Attach with lab console.")
                    return
            except (FileNotFoundError, ConnectionRefusedError):
                time.sleep(0.1)
        raise LabError(f"QEMU monitor startup timed out; see {QEMU_LOG.resolve()}")
    except BaseException:
        if process.poll() is None:
            process.kill()
        process.wait()
        raise


def operate(args, info, disk):
    idle = disk_lock(disk)
    ready = READY.exists()
    if idle and args.command in ("start", "destroy") and any(Path(name).exists() for name in SOCKETS):
        raise LabError("unexpected socket in stopped lab; inspect its owner before removing it")
    if args.command == "status":
        if not idle:
            with monitor(info) as mon:
                state = mon.execute("query-status")["status"]
                if args.network:
                    print(mon.execute("human-monitor-command", **{"command-line": "info usernet"}))
        else:
            state = "stopped"
        print(f"{info['uuid']}  {'ready' if ready else 'incomplete'}  {state}\n{Path.cwd()}")
        if ready:
            print(f"Server {READY.read_text().strip()}")
        return
    if args.command == "destroy":
        if args.confirm != info["uuid"] or not idle:
            raise LabError("destroy requires the UUID of this stopped lab")
        # inventory validated every object before deletion. Never descend or glob recursively.
        if QEMU_LOG.name in info["files"]:
            QEMU_LOG.unlink()
        for path in [*(p for p in FILES if p != RECEIPT), READY if ready else RECEIPT, META]:
            path.unlink()
        args.state.rmdir()
        return
    if not ready and args.command != "stop":
        raise LabError("installation is incomplete; inspect status and destroy before recreating")
    if args.command == "start":
        if not idle:
            raise LabError("lab disk is already in use")
        start(info, disk, args.offline)
        return
    if idle:
        raise LabError("guest is stopped")
    with monitor(info) as mon:
        if args.command == "interrupt-link":
            if not info["settings"].get("measureResources"):
                raise LabError("interrupt-link requires a measurement lab")
            mon.execute("set_link", name="lab-nic", up=False)
            try:
                time.sleep(5)
            finally:
                mon.execute("set_link", name="lab-nic", up=True)
            return
        if args.command == "console":
            # Start while the directory is locked, wait outside the lock.
            return subprocess.Popen(["socat", "STDIO,rawer,escape=0x1d", "UNIX-CONNECT:serial.sock"])
        mon.execute("quit" if args.force else "system_powerdown")
    for _ in range(150):
        if disk_lock(disk):
            print("Stopped.")
            return
        time.sleep(0.2)
    raise LabError("guest still running; use stop --force to cut power")


def main(argv, resources):
    args = arguments(argv)
    if platform.system() != "Linux" or platform.machine() != "x86_64":
        raise LabError("use a native x86_64 Linux KVM host")
    creating = args.command == "create"
    if creating and not (sys.stdin.isatty() and sys.stdout.isatty()):
        raise LabError("creation requires terminal input and output (use ssh -t)")
    if creating and not (re.fullmatch(r"[0-9a-f]{40}(-dirty)?", resources["peerunlockRevision"] or "")
                         and re.fullmatch(r"[0-9a-f]{40}", resources["nixpkgsRevision"] or "")):
        raise LabError("build lab from a Git flake with identifiable PeerUnlock and Nixpkgs revisions")
    if creating:
        require_kvm()
    os.umask(0o077)
    with state_directory(args.state, creating):
        if creating:
            create(args, resources)
            return
        info = inventory()
        with DISK.open("r+b") as disk:
            console = operate(args, info, disk)
    if console is not None and console.wait() != 0:
        raise LabError("serial console disconnected with an error")


if __name__ == "__main__":
    try:
        main(sys.argv[2:], json.loads(Path(sys.argv[1]).read_text()))
    except subprocess.CalledProcessError as error:
        print(f"lab: {error}", file=sys.stderr)
        sys.exit(error.returncode if error.returncode > 0 else 128 - error.returncode)
    except (LabError, OSError, ValueError, KeyError) as error:
        sys.exit(f"lab: {error}")
