"""Install one PeerUnlock seed into a stock systemd-boot temporary initrd (Linux)."""

import ctypes
import os
import resource
import stat
import subprocess
import sys
from contextlib import contextmanager

DIRECTORY = os.O_PATH | os.O_DIRECTORY | os.O_NOFOLLOW
MEMBER = b"etc/peerunlock/identity"
SEED_SIZE = 32


class InvalidSource(Exception):
    pass


def trusted_directory(fd, owner):
    info = os.fstat(fd)
    if info.st_uid != owner or info.st_mode & 0o022:
        raise InvalidSource("identity ancestry must be root-owned and protected against writes")


def check_file(info, owner):
    if not (stat.S_ISREG(info.st_mode) and info.st_uid == owner and info.st_nlink == 1
            and stat.S_IMODE(info.st_mode) in (0o400, 0o600) and info.st_size == SEED_SIZE):
        raise InvalidSource("expected one root-owned, singly linked 32-byte regular file, mode 0400 or 0600")


def open_source(root_fd, components, owner):
    directory = os.dup(root_fd)
    try:
        trusted_directory(directory, owner)
        for component in components[:-1]:
            child = os.open(component, DIRECTORY, dir_fd=directory)
            os.close(directory)
            directory = child
            trusted_directory(directory, owner)
        # O_PATH pins the object without opening a device driver or waiting on a FIFO.
        pin = os.open(components[-1], os.O_PATH | os.O_NOFOLLOW, dir_fd=directory)
        try:
            check_file(os.fstat(pin), owner)
            # Linux procfs resolves this magic link to the held inode even after rename.
            return os.open(f"/proc/self/fd/{pin}", os.O_RDONLY | os.O_NONBLOCK | os.O_NOCTTY)
        finally:
            os.close(pin)
    finally:
        os.close(directory)


def read_seed(fd, owner, buffer):
    before = os.fstat(fd)
    check_file(before, owner)
    view = memoryview(buffer)[:SEED_SIZE + 1]
    count = 0
    while count < len(view):
        try:
            n = os.readv(fd, [view[count:]])
        except InterruptedError:
            continue
        if not n:
            break
        count += n
    after = os.fstat(fd)
    check_file(after, owner)
    if (count != SEED_SIZE or before.st_mtime_ns != after.st_mtime_ns
            or before.st_ctime_ns != after.st_ctime_ns):
        raise InvalidSource("identity changed while reading")


@contextmanager
def identity_fd(source):
    components = source.split("/")
    if components.pop(0) != "" or any(c in ("", ".", "..") for c in components) or not components:
        raise InvalidSource("expected a normalized absolute identity filename")
    root = os.open("/", DIRECTORY)
    try:
        fd = open_source(root, components, 0)
    finally:
        os.close(root)
    try:
        yield fd
    finally:
        os.close(fd)


def member(out, ino, name, mode, data=b""):
    # SVR4 newc, uid/gid 0, mtime 0, no device numbers, no hard links.
    fields = (ino, mode, 0, 0, 1, 0, len(data), 0, 0, 0, 0, len(name) + 1, 0)
    header = b"070701" + b"".join(b"%08x" % n for n in fields) + name + b"\0"
    out.write(header)
    out.write(bytes(-len(header) % 4))
    out.write(data)
    out.write(bytes(-len(data) % 4))


def append(image, stock, seed):
    if stock:
        # Only the administrator's unrelated entries went into this stock script.
        # Propagate failures from every stage of its cpio/compression pipeline.
        subprocess.run([stock, image], check=True, env=os.environ | {"SHELLOPTS": "pipefail"})
    with open(image, "r+b") as out:
        out.seek(0, os.SEEK_END)
        # Linux accepts a raw, four-byte-aligned newc after a compressed archive.
        out.write(bytes(-out.tell() % 4))
        start = out.tell()
        member(out, 1, b"etc/peerunlock", stat.S_IFDIR | 0o755)
        member(out, 2, MEMBER, stat.S_IFREG | 0o400, seed)
        member(out, 0, b"TRAILER!!!", 0)
        out.write(bytes((start - out.tell()) % 512))  # Finish the cpio block.


def main(source, stock, image):
    # Linux can pipe a core to a handler irrespective of RLIMIT_CORE.
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    prctl = ctypes.CDLL(None).prctl
    prctl.argtypes = [ctypes.c_int] + [ctypes.c_ulong] * 4
    if prctl(4, 0, 0, 0, 0) != 0:  # PR_SET_DUMPABLE
        raise InvalidSource("could not disable installer core dumps")
    buffer = bytearray(SEED_SIZE + 1)
    try:
        with identity_fd(source) as fd:
            if image == "--check":
                check_file(os.fstat(fd), 0)
                return
            read_seed(fd, 0, buffer)
        append(image, stock, memoryview(buffer)[:SEED_SIZE])
    finally:
        buffer[:] = bytes(len(buffer))


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit("PeerUnlock identity appender requires one initrd filename")
    if sys.argv[3] == "--help":
        print("Append the validated PeerUnlock identity to INITRD_FILE")
        sys.exit(0)
    try:
        main(*sys.argv[1:])
    except InvalidSource as error:
        sys.exit(f"PeerUnlock identity rejected: {error}")
    except OSError as error:
        sys.exit(f"PeerUnlock identity installation failed: {os.strerror(error.errno)}")
    except subprocess.CalledProcessError:
        sys.exit("NixOS initrd secret appender failed")
