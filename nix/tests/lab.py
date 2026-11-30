"""Offline lifecycle tests. Only the QMP stand-in is a live child process."""

import importlib.util
import io
import json
import os
import socket
import stat
import subprocess
import sys
import tempfile
import unittest
import warnings
from contextlib import chdir, redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

SOURCE = Path(os.environ.get("LAB_SOURCE", Path(__file__).resolve().parents[1] / "lab"))
spec = importlib.util.spec_from_file_location("lab_tool", SOURCE / "lab.py")
lab = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lab)
install_spec = importlib.util.spec_from_file_location("lab_installer", SOURCE / "install.py")
installer = importlib.util.module_from_spec(install_spec)
install_spec.loader.exec_module(installer)
PUBLIC = "ab" * 32
SERVER = "cd" * 32
HEADER = b"QFI\xfb\0\0\0\3" + bytes(72)


# Inherit the actual disk flock, survive the launcher returning, speak only
# local QMP, and exit on poweroff. An unexpected operation fails the test.
FAKE_VM = """
import atexit, json, os, socket, sys
with socket.socket(socket.AF_UNIX) as sock:
    sock.bind("control.sock")
    atexit.register(os.unlink, "control.sock")
    sock.listen()
    while True:
        client, _ = sock.accept()
        with client, client.makefile("rwb", buffering=0) as stream:
            stream.write(b'{"QMP":{}}\\n')
            for line in stream:
                request = json.loads(line)
                cmd = request["execute"]
                if cmd == "quit":
                    sys.exit(0)
                if cmd == "human-monitor-command":
                    assert request["arguments"] == {"command-line": "info usernet"}
                values = {"qmp_capabilities": {}, "query-uuid": {"UUID": sys.argv[1]},
                          "query-status": {"status": "running"}, "system_powerdown": {},
                          "human-monitor-command": "SLIRP connections"}
                stream.write(json.dumps({"return": values[cmd]}).encode() + b"\\n")
                if cmd == "system_powerdown":
                    sys.exit(0)
"""


class LabTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name).resolve()
        # Model trusted host ancestors above the private fixture. Nix builders
        # can give / and the build directory different owners or write bits.
        # The fixture directory and everything inside it use real metadata.
        ancestors = set(self.base.parents)
        real_stat = Path.stat

        def fixture_stat(path, *, follow_symlinks=True):
            info = real_stat(path, follow_symlinks=follow_symlinks)
            if path in ancestors:
                fields = list(info)
                fields[stat.ST_UID] = 0
                fields[stat.ST_MODE] &= ~0o022
                return os.stat_result(fields)
            return info

        self.enterContext(patch.object(Path, "stat", fixture_stat))
        self.state = self.base / "lab with space,comma"
        self.resources = {"peerunlockRevision": "12" * 20 + "-dirty", "nixpkgsRevision": "34" * 20,
                          "peerunlockSource": "/nix/store/project", "nixpkgsSource": "/nix/store/baseline"}
        for k in ("enrollment", "guest", "rules", "firmware", "variables"):
            p = self.base / k
            p.write_text(f"fixture {k}")
            self.resources[k] = str(p)
        self.create_args = ["create", "--authorized-peer", PUBLIC, "--authorized-peer", "ef" * 32]
        self.calls = []
        self.fake_id = SERVER
        self.build_error = False
        self.addCleanup(os.umask, os.umask(0o077))
        for mock in (patch.object(lab.platform, "machine", return_value="x86_64"),
                     patch.object(lab, "require_kvm"),
                     patch.object(sys.stdin, "isatty", return_value=True),
                     patch.object(lab.subprocess, "run", side_effect=self.run_command)):
            mock.start()
            self.addCleanup(mock.stop)

    def run_command(self, args, **kwargs):
        self.assertTrue(kwargs["check"])
        self.calls.append(args[0])
        if args[0] == "nix":
            self.assertEqual(args[:4], ["nix", "build", "--no-write-lock-file", "--out-link"])
            self.assertEqual(args[5:-1], ["--override-input", "nixpkgs", "path:/nix/store/baseline",
                                          "--override-input", "peerunlock", "path:/nix/store/project"])
            path, target = args[-1].removeprefix("path:").split("#")
            self.assertEqual(target, "packages.x86_64-linux.default")
            public = Path(path)
            self.assertFalse(public.is_relative_to(self.state))
            self.assertEqual(sorted(p.name for p in public.iterdir()), ["flake.nix", "settings.json"])
            self.assertEqual((public / "flake.nix").read_text(), "fixture enrollment")
            self.built = json.loads((public / "settings.json").read_text())
            if self.build_error:
                raise subprocess.CalledProcessError(42, args)
            iso = Path(args[4]) / "iso" / "mock.iso"
            iso.parent.mkdir(parents=True)
            iso.touch()
        elif args[0] == "qemu-img":
            self.assertEqual(args[1:], ["create", "-f", "qcow2", lab.DISK, "24G"])
            lab.DISK.write_bytes(HEADER)
        elif args[0] == "qemu-system-x86_64":
            self.assertIn("-cdrom", args)
            self.assertEqual(args[args.index("-nic") + 1], "none")
            self.assertEqual(args[args.index("-serial") + 1], "stdio")
            self.assertIn(f"fd={kwargs['pass_fds'][0]},set=1,opaque=lab-disk-lock", args)
            lab.RECEIPT.write_text(self.fake_id + "\n")
        else:
            self.fail(f"unexpected command {args[0]}")

    def invoke(self, *args):
        out = io.StringIO()
        with redirect_stdout(out), redirect_stderr(out):
            lab.main(["--state", str(self.state), *args], self.resources)
        return out.getvalue()

    def test_arguments_and_unsafe_locations(self):
        for args in ([], ["start", "--force"], ["create"], ["create", "--authorized-peer", "short"],
                     self.create_args + ["--cpus", "0"], self.create_args + ["--authorized-peer", PUBLIC],
                     ["destroy"]):
            with self.subTest(args=args), self.assertRaises(SystemExit):
                self.invoke(*args)
        self.assertFalse(self.state.exists())
        (self.base / "link").symlink_to(self.base)
        for path in [Path("/"), Path("relative"), self.base / "../other", Path("/nix/store/test"),
                     self.base / "link/state", Path.home()]:
            with self.subTest(path=path), self.assertRaises(lab.LabError):
                lab.safe_location(path)
        shared = self.base / "writable-parent"
        shared.mkdir()
        shared.chmod(0o777)
        with self.assertRaises(lab.LabError) as rejected:
            lab.safe_location(shared / "state")
        self.assertEqual(str(rejected.exception), f"unsafe directory {shared}")
        (self.base / ".git").touch()
        with self.assertRaises(lab.LabError):
            self.invoke(*self.create_args)
        self.assertFalse(self.state.exists())

    def test_creation_selection_and_efi_command(self):
        self.assertIn("peerunlock pair lab " + SERVER, self.invoke(*self.create_args, "--relay-only"))
        info = json.loads((self.state / lab.META).read_text())
        self.assertEqual(info["inputs"], self.resources)
        self.assertEqual(info["settings"], self.built)
        self.assertEqual(list(self.built["peers"].values()), [PUBLIC, "ef" * 32])
        self.assertTrue(self.built["relayOnly"])
        self.assertNotEqual(self.built["rootUuid"], self.built["swapUuid"])
        self.assertIn("ready  stopped", self.invoke("status"))
        with self.assertRaises(FileExistsError):
            self.invoke(*self.create_args)
        boot = lab.qemu(info, 9)
        for arg in ("-cdrom", "-kernel", "-initrd", "-virtfs", "-fsdev", "-pidfile"):
            self.assertNotIn(arg, boot)
        self.assertEqual(boot[boot.index("-nic") + 1], "user,model=virtio-net-pci")
        self.assertIn("if=pflash,unit=1,format=raw,file=vars.fd", boot)
        self.assertIn("driver=file,node-name=image,read-only=off,filename=/dev/fdset/1", boot)
        self.assertIn(info["uuid"], boot)
        self.assertEqual(self.calls, ["nix", "qemu-img", "qemu-system-x86_64"])

    def test_install_failure_and_incomplete(self):
        self.build_error = True
        with self.assertRaises(subprocess.CalledProcessError) as failure:
            self.invoke(*self.create_args)
        self.assertEqual(failure.exception.returncode, 42)
        self.assertEqual(self.calls, ["nix"])
        self.assertIn("incomplete  stopped", self.invoke("status"))
        with self.assertRaises(lab.LabError):
            self.invoke("start")
        self.invoke("destroy", "--confirm", self.invoke("status").split()[0])
        self.build_error = False
        self.fake_id = "incomplete"
        with self.assertRaisesRegex(lab.LabError, "public ID"):
            self.invoke(*self.create_args)
        self.assertIn("incomplete  stopped", self.invoke("status"))

    def test_destroy_refuses_ambiguous_files(self):
        self.invoke(*self.create_args)
        uid = self.invoke("status").split()[0]
        with self.assertRaises(lab.LabError):
            self.invoke("destroy", "--confirm", "wrong")
        extra = self.state / "notes"
        extra.write_text("retain")
        with self.assertRaises(lab.LabError):
            self.invoke("destroy", "--confirm", uid)
        self.assertEqual(extra.read_text(), "retain")
        extra.unlink()
        (self.state / "serial.sock").symlink_to(self.base / "absent")
        with self.assertRaises(lab.LabError):
            self.invoke("destroy", "--confirm", uid)
        (self.state / "serial.sock").unlink()
        with socket.socket(socket.AF_UNIX) as unrelated, chdir(self.state):
            unrelated.bind("serial.sock")
            with self.assertRaisesRegex(lab.LabError, "unexpected socket"):
                self.invoke("destroy", "--confirm", uid)
            self.assertTrue(Path("serial.sock").is_socket())
            Path("serial.sock").unlink()
        foreign = self.base / "other-image"
        foreign.write_text("unrelated")
        foreign.replace(self.state / lab.DISK)
        with self.assertRaisesRegex(lab.LabError, "replaced"):
            self.invoke("destroy", "--confirm", uid)
        self.assertEqual((self.state / lab.DISK).read_text(), "unrelated")

    def test_locked_directory(self):
        self.invoke(*self.create_args)
        with lab.state_directory(self.state, False), self.assertRaisesRegex(lab.LabError, "in progress"):
            self.invoke("start")

    def test_standalone_image_and_revision_required(self):
        self.resources["peerunlockRevision"] = None
        with self.assertRaisesRegex(lab.LabError, "revisions"):
            self.invoke(*self.create_args)
        self.assertFalse(self.state.exists())
        self.resources["peerunlockRevision"] = "56" * 20
        self.invoke(*self.create_args)
        for idx, value in [(8, 1), (79, 4)]:
            header = bytearray(HEADER)
            header[idx] = value
            (self.state / lab.DISK).write_bytes(header)
            with self.assertRaisesRegex(lab.LabError, "standalone"):
                self.invoke("start")

    def test_installer_target_and_secret_channels(self):
        settings = {"diskGiB": 24, "rootUuid": "root-fixture", "swapUuid": "swap-fixture"}
        unrelated = self.base / "unrelated"
        unrelated.touch()
        with (patch.object(installer, "DISK", unrelated), patch.object(installer, "run") as run,
              patch.object(installer.getpass, "getpass") as prompt,
              self.assertRaisesRegex(RuntimeError, "blank, unused")):
            installer.prepare(settings)
        prompt.assert_not_called()
        run.assert_called_once_with("udevadm", "settle")

        secret = "disposable-stdin-fixture"
        with (patch.object(installer, "verify_disk"), patch.object(installer, "run") as run,
              patch.object(installer.getpass, "getpass", side_effect=[secret, secret]),
              warnings.catch_warnings()):
            installer.prepare(settings)
        secret_calls = [call for call in run.call_args_list if call.kwargs]
        self.assertEqual([call.args[:2] for call in secret_calls],
                         [("cryptsetup", "luksFormat"), ("cryptsetup", "open")] * 2)
        for call in secret_calls:
            self.assertEqual(call.kwargs, {"input": secret.encode()})
            self.assertIn("--key-file", call.args)
            self.assertIn("-", call.args)
        for call in run.call_args_list:
            self.assertNotIn(secret, str(call.args))
        with (patch.object(installer, "verify_disk"), patch.object(installer, "run") as run,
              patch.object(installer.getpass, "getpass", side_effect=[secret, "mismatch"]),
              warnings.catch_warnings(), self.assertRaisesRegex(ValueError, "differ")):
            installer.prepare(settings)
        run.assert_not_called()

    def test_detached_process_ownership_and_shutdown(self):
        self.invoke(*self.create_args)
        uid = self.invoke("status").split()[0]
        popen = subprocess.Popen

        def spawn(args, **kwargs):
            self.assertTrue(kwargs["start_new_session"])
            child = popen([sys.executable, "-c", FAKE_VM, uid], **kwargs)
            self.addCleanup(child.wait, 5)
            self.addCleanup(child.kill)
            return child

        with patch.object(lab.subprocess, "Popen", side_effect=spawn):
            for stop in (["stop"], ["stop", "--force"]):
                self.invoke("start")
                self.assertIn("ready  running", self.invoke("status"))
                self.assertIn("SLIRP connections", self.invoke("status", "--network"))
                with self.assertRaisesRegex(lab.LabError, "already in use"):
                    self.invoke("start")
                with self.assertRaises(lab.LabError):
                    self.invoke("destroy", "--confirm", uid)
                with (chdir(self.state), self.assertRaisesRegex(lab.LabError, "UUID does not match"),
                      lab.monitor({"uuid": "other"})):
                    self.fail("wrong monitor accepted")
                self.invoke(*stop)
                self.assertIn("ready  stopped", self.invoke("status"))
        self.invoke("destroy", "--confirm", uid)
        self.assertFalse(self.state.exists())


if __name__ == "__main__":
    unittest.main()
