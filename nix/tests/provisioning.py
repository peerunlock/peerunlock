"""Unprivileged Linux descriptor, archive and rejection tests. All seed data is disposable."""
import gzip
import importlib.util
import io
import os
from pathlib import Path
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


def module(name):
    directory = Path(__file__).resolve().parents[1] / "modules"
    path = Path(os.environ.get(name.replace("-", "_").upper(), directory / (name + ".py")))
    spec = importlib.util.spec_from_file_location(name, path)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


install = module("append-identity")
archive = module("check-initrd-contents")


class Provisioning(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.directory = self.root / "keys"
        self.directory.mkdir(mode=0o700)
        self.key = self.directory / "identity"
        self.uid = os.getuid()
        self.seed = os.urandom(32)
        self.key.write_bytes(self.seed)
        self.key.chmod(0o600)
        self.root_fd = os.open(self.root, install.DIRECTORY)
        self.addCleanup(os.close, self.root_fd)

    def read(self):
        # Only the internal operation accepts a test anchor/UID. Production
        # always starts at / and validates UID 0 on every descriptor.
        fd = install.open_source(self.root_fd, ["keys", "identity"], self.uid)
        try:
            buffer = bytearray(33)
            install.read_seed(fd, self.uid, buffer)
            return buffer[:32]
        finally:
            os.close(fd)

    def test_private_modes(self):
        for mode in (0o600, 0o400):
            self.key.chmod(mode)
            self.assertTrue(self.read() == self.seed)

    def test_reject_modes_and_lengths_before_data_open(self):
        for mode in (0o000, 0o644, 0o660, 0o700):
            with self.subTest(mode=oct(mode)):
                self.key.chmod(mode)
                with self.assertRaises(install.InvalidSource):
                    self.read()
        self.key.chmod(0o600)
        for size in (0, 31, 33, 1 << 30):
            os.truncate(self.key, size)
            with self.subTest(size=size), patch.object(os, "readv", side_effect=AssertionError):
                with self.assertRaises(install.InvalidSource):
                    self.read()

    def test_reject_setid_metadata(self):
        # Nix builders can deny set-ID chmod. The installer VM exercises real set-ID files.
        info = self.key.stat()
        for flag in (stat.S_ISUID, stat.S_ISGID):
            mode = info.st_mode | flag
            with self.subTest(mode=oct(stat.S_IMODE(mode))), self.assertRaises(install.InvalidSource):
                install.check_file(os.stat_result((mode, *info[1:])), self.uid)

    def test_wrong_owner_and_writable_ancestry(self):
        with self.assertRaises(install.InvalidSource):
            install.check_file(self.key.stat(), self.uid + 1)
        with self.assertRaises(install.InvalidSource):
            install.trusted_directory(self.root_fd, self.uid + 1)
        for mode in (0o770, 0o1777):
            self.directory.chmod(mode)
            with self.assertRaises(install.InvalidSource):
                self.read()

    def test_missing_links_directory_fifo_socket(self):
        self.key.unlink()
        with self.assertRaises(FileNotFoundError):
            self.read()
        regular = self.root / "regular"
        regular.write_bytes(os.urandom(32))
        regular.chmod(0o600)
        os.link(regular, self.key)
        with self.assertRaises(install.InvalidSource):
            self.read()
        self.key.unlink()
        self.key.symlink_to(regular)
        with self.assertRaises(install.InvalidSource):
            self.read()
        self.key.unlink()
        self.key.mkdir()
        (self.key / "neighbor").write_bytes(os.urandom(80))
        with self.assertRaises(install.InvalidSource):
            self.read()
        shutil.rmtree(self.key)
        os.mkfifo(self.key, 0o600)
        with self.assertRaises(install.InvalidSource):
            self.read()
        self.key.unlink()
        with socket.socket(socket.AF_UNIX) as sock:
            sock.bind(str(self.key))
            with self.assertRaises(install.InvalidSource):
                self.read()
        self.directory.rename(self.root / "real")
        self.directory.symlink_to(self.root / "real")
        with self.assertRaises(OSError):
            self.read()

    def test_device_has_no_data_open(self):
        # Observe the real O_PATH pin to a character device, even as nobody.
        dev = os.open("/dev", install.DIRECTORY)
        self.addCleanup(os.close, dev)
        real_open = os.open

        def guarded(name, flags, **kw):
            self.assertTrue(flags & os.O_PATH)
            return real_open(name, flags, **kw)

        with patch.object(os, "open", guarded), self.assertRaises(install.InvalidSource):
            install.open_source(dev, ["null"], os.fstat(dev).st_uid)

    def test_substitution_after_directory_or_file_pin(self):
        real_open = os.open
        for stage in ("ancestor", "file"):
            with self.subTest(stage=stage):
                swapped = False

                def substitute(name, flags, **kw):
                    nonlocal swapped
                    if ((stage == "ancestor" and name == "identity")
                            or (stage == "file" and str(name).startswith("/proc/self/fd/"))):
                        self.directory.rename(self.root / "original")
                        self.directory.mkdir()
                        self.key.write_bytes(os.urandom(32))
                        self.key.chmod(0o600)
                        swapped = True
                    return real_open(name, flags, **kw)

                with patch.object(os, "open", substitute):
                    self.assertTrue(self.read() == self.seed)
                self.assertTrue(swapped)
                shutil.rmtree(self.directory)
                (self.root / "original").rename(self.directory)

    def test_short_and_interrupted_reads(self):
        real_read = os.readv
        requests = []

        def short(fd, buffers):
            buf, = buffers
            requests.append(len(buf))
            if len(requests) == 1:
                raise InterruptedError
            return real_read(fd, [buf[:7]])

        with patch.object(os, "readv", short):
            self.assertTrue(self.read() == self.seed)
        self.assertEqual(requests, [33, 33, 26, 19, 12, 5, 1])

    def test_replacing_final_path_after_open_cannot_supply_archive_data(self):
        fd = install.open_source(self.root_fd, ["keys", "identity"], self.uid)
        self.addCleanup(os.close, fd)
        self.key.rename(self.directory / "original")
        self.key.mkdir()
        marker = os.urandom(48)
        (self.key / "neighbor").write_bytes(marker)
        buffer = bytearray(33)
        install.read_seed(fd, self.uid, buffer)
        image = self.root / "image"
        image.touch()
        install.append(image, "", memoryview(buffer)[:32])
        data = image.read_bytes()
        _, (_, fields, pos) = archive.members(data)
        self.assertTrue(data[pos:pos + fields[6]] == self.seed and marker not in data)

    def test_mutation_during_read(self):
        real_read = os.readv
        for size in (8, 32, 512):
            self.key.write_bytes(self.seed)
            reads = []

            def mutate(fd, buffers):
                buf, = buffers
                count = real_read(fd, [buf[:16]])
                if not reads:
                    before = self.key.stat()
                    self.key.write_bytes(os.urandom(size))
                    os.utime(self.key, ns=(before.st_atime_ns, before.st_mtime_ns + 2_000_000_000))
                reads.append(count)
                return count

            with self.subTest(size=size), patch.object(os, "readv", mutate):
                with self.assertRaises(install.InvalidSource):
                    self.read()
                self.assertLessEqual(sum(reads), 33)

    def test_identity_archive_at_all_alignments(self):
        target = self.root / "initrd"
        for size in range(1, 5):
            prefix = os.urandom(size)
            target.write_bytes(prefix)
            install.append(target, "", self.read())
            data = target.read_bytes()
            offset = (size + 3) & ~3
            self.assertTrue(data[:offset] == prefix + bytes(offset - size))
            tail = data[offset:]
            parent, identity = archive.members(tail)
            self.assertEqual(parent[0], b"etc/peerunlock")
            self.assertTrue(stat.S_ISDIR(parent[1][1]))
            name, fields, start = identity
            self.assertEqual((name, fields[1:5], fields[6]),
                             (b"etc/peerunlock/identity", (0o100400, 0, 0, 1), 32))
            self.assertTrue(tail[start:start + 32] == self.seed)
            self.assertTrue(tail.rstrip(b"\0").endswith(b"TRAILER!!!"))
            self.assertEqual(len(tail), 512)

    def test_stock_appender_failure(self):
        image = self.root / "initrd"
        image.touch()
        stock = self.root / "appender"
        stock.write_text(f"#!{shutil.which('bash')} -e\nfalse | true\n")
        stock.chmod(0o700)
        with self.assertRaises(subprocess.CalledProcessError):
            install.append(image, stock, self.seed)
        self.assertEqual(image.stat().st_size, 0)

    def test_public_prepend_collision_in_later_archive(self):
        pieces = io.BytesIO()
        install.member(pieces, 1, b"kernel/firmware/cpu/test", stat.S_IFREG | 0o444)
        install.member(pieces, 0, b"TRAILER!!!", 0)
        archive.check(pieces.getvalue(), set())
        for path in (b"etc/./peerunlock/identity", b".initrd-secrets/etc/peerunlock",
                     b"etc/peerunlock/identity/child", b"etc/.."):
            other = io.BytesIO()
            install.member(other, 2, path, stat.S_IFLNK | 0o777, b"/elsewhere")
            with self.assertRaises(ValueError):
                archive.check(pieces.getvalue() + other.getvalue(), set())

    def test_public_base_image_and_prepend_boundary(self):
        early = io.BytesIO()
        install.member(early, 1, b"kernel", stat.S_IFDIR | 0o755)
        install.member(early, 0, b"TRAILER!!!", 0)
        prepend = self.root / "microcode"
        prepend.write_bytes(early.getvalue())
        image = self.root / "public-initrd"
        for compressor in ("cat", "gzip"):
            for name in (b"etc/ordinary", b"etc/peerunlock/identity"):
                body = io.BytesIO()
                install.member(body, 1, name, stat.S_IFREG | 0o444)
                install.member(body, 0, b"TRAILER!!!", 0)
                payload = body.getvalue()
                if compressor == "gzip":
                    payload = gzip.compress(payload)
                image.write_bytes(early.getvalue() + payload)
                with self.subTest(compressor=compressor, name=name):
                    if name == b"etc/ordinary":
                        archive.check_image(image, shutil.which(compressor), [prepend])
                    else:
                        with self.assertRaises(ValueError):
                            archive.check_image(image, shutil.which(compressor), [prepend])


if __name__ == "__main__":
    unittest.main()
