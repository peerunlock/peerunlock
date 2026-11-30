"""Reserve the identity paths in the actual public Nix-store image at build time."""

import mmap
import os
import re
import stat
import subprocess
import sys
import tempfile

PADDING = re.compile(b"\x00*")


def members(data):
    """Yield (raw name, newc fields, payload offset) across aligned newc archives."""
    pos = 0
    while pos < len(data):
        pos = PADDING.match(data, pos).end()
        if pos == len(data):
            break
        header = data[pos:pos + 110]
        if pos % 4 or not re.fullmatch(b"07070[12][0-9a-fA-F]{104}", header):
            raise ValueError("expected aligned, uncompressed newc")
        fields = tuple(int(header[i:i + 8], 16) for i in range(6, 110, 8))
        size, namesize = fields[6], fields[11]
        start = pos + 110
        if not 1 <= namesize <= 4096:
            raise ValueError("invalid newc name size")
        name = data[start:start + namesize]
        start = (start + namesize + 3) & ~3
        pos = (start + size + 3) & ~3
        if pos > len(data) or not name.endswith(b"\0"):
            raise ValueError("truncated or invalid newc member")
        name = name.rstrip(b"\0")
        if not name or b"\0" in name:
            raise ValueError("invalid newc name")
        if name == b"TRAILER!!!":
            if size:
                raise ValueError("invalid newc trailer")
        else:
            yield name, fields, start


def check(data, symlinks):
    reserved = ((b"etc", b"peerunlock", b"identity"),
                (b".initrd-secrets", b"etc", b"peerunlock", b"identity"))
    for name, fields, _ in members(data):
        parts = tuple(p for p in name.split(b"/") if p not in (b"", b"."))
        if b".." in parts or any(parts[:i] in symlinks for i in range(1, len(parts))):
            raise ValueError("ambiguous initrd archive path")
        if parts == (b"etc", b"peerunlock") and fields[1:4] != (0o040755, 0, 0):
            raise ValueError("initrd supplies competing PeerUnlock directory metadata")
        for path in reserved:
            if parts[:len(path)] == path or (path[:len(parts)] == parts and not stat.S_ISDIR(fields[1])):
                raise ValueError("initrd archive conflicts with the PeerUnlock identity")
        if stat.S_ISLNK(fields[1]):
            symlinks.add(parts)


def check_image(image, compressor, prepends):
    links = set()
    # makeInitrdNG concatenates the public prepends, then its compressed
    # filesystem. Scan bytes from that image, including its generated links.
    with open(image, "rb", buffering=0) as source, tempfile.TemporaryFile() as expanded:
        prefix_size = sum(os.stat(path).st_size for path in prepends)
        check(source.read(prefix_size), links)
        command = [compressor] if os.path.basename(compressor) == "cat" else [compressor, "-d"]
        subprocess.run(command, stdin=source, stdout=expanded, check=True)
        with mmap.mmap(expanded.fileno(), 0, access=mmap.ACCESS_READ) as data:
            check(data, links)


if __name__ == "__main__":
    check_image(sys.argv[1], sys.argv[2], sys.argv[3:])
