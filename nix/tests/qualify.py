"""Exercise qualification orchestration and smoke evidence without running Nix or a VM."""

import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(os.environ.get("QUALIFY_SCRIPT", Path(__file__).resolve().parents[1] / "tools/qualify.sh"))

REV = "a2" * 20
SYSTEM = "x86_64-linux"
CONFIG = {"system": {"value": SYSTEM}, "system-features": {"value": ["kvm", "nixos-test"]}}
URL = "https://releases.nixos.org/nixos/26.11/nixos-26.11.123.a2a2a2a/git-revision"
OVERRIDE = ["--no-write-lock-file", "--override-input", "nixpkgs", f"github:NixOS/nixpkgs/{REV}"]
LOCKED = ["--no-write-lock-file", "--no-update-lock-file"]
LOCKED_BUILD = ["nix", "build", *LOCKED, "--builders", "", "--no-link", "-L"]
BUILD = ["nix", "build", *OVERRIDE, "--builders", "", "--no-link", "-L"]
SUITE = ["nix", "flake", "check", *OVERRIDE, "--builders", "", "-L", "."]
METADATA = ["nix", "flake", "metadata", "--no-write-lock-file", "--refresh", "--json",
            "github:NixOS/nixpkgs/release-26.11"]
STABLE = ["curl", "-fsSL", "-w", r"\n%{url_effective}", "https://channels.nixos.org/nixos-26.11/git-revision"]
UNSTABLE = ["curl", "-fsSL", "https://channels.nixos.org/nixos-unstable/git-revision"]
NIX_CONFIG = ["nix", "config", "show", "--json"]
KVM = ["stat", "-Lc", "%F", "/dev/kvm"]


# Unexpected calls fail, including any extra baseline lookup, build or log request.
MOCK = """
import json, os, signal, sys
from pathlib import Path
args = [Path(sys.argv[0]).name, *sys.argv[1:]]
assert Path.cwd() == Path(os.environ["CHECKOUT"]), Path.cwd()
queue = Path(os.environ["REPLIES"])
replies = json.loads(queue.read_text())
expected, stdout, status = replies.pop(0)
if expected[-1:] == ["MEASUREMENT_OUTPUT"]:
    scratch = Path(os.environ["XDG_RUNTIME_DIR"])
    evidence = Path(args[-1])
    assert scratch == Path(os.environ["TMPDIR"]) and scratch != evidence
    assert scratch.is_dir() and evidence.is_dir()
    assert (scratch.stat().st_mode & 0o077) == (evidence.stat().st_mode & 0o077) == 0
    (evidence / "mock-scratch").write_text(str(scratch))
    expected[-1] = str(evidence)
assert args == expected, (args, expected)
queue.write_text(json.dumps(replies))
print(stdout, end="")
if status == "interrupt":
    os.killpg(os.getpgrp(), signal.SIGINT)
if status:
    print("mock command diagnostic", file=sys.stderr)
sys.exit(status)
"""


class QualifyTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        base = Path(temp.name)
        self.root = base / "current checkout"
        self.root.mkdir()
        self.env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        for path in ("flake.nix", "crates/cli/Cargo.toml", "crates/daemon/Cargo.toml"):
            file = self.root / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.touch()
        nodes = {"root": {"inputs": {"nixpkgs": "different-name"}}, "different-name": {"locked": {"rev": REV}}}
        (self.root / "flake.lock").write_text(json.dumps({"root": "root", "nodes": nodes}))
        git_commands = [
            ["init", "-q"],
            ["add", "."],
            ["-c", "user.name=Test", "-c", "user.email=test@example.org",
             "-c", "commit.gpgSign=false", "commit", "-qm", "fixture"],
        ]
        for args in git_commands:
            subprocess.run(["git", *args], cwd=self.root, env=self.env, check=True)
        self.head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=self.root,
                                            env=self.env, text=True).strip()

        mock_bin = base / "bin"
        mock_bin.mkdir()
        for name in ("nix", "curl", "uname", "stat"):
            path = mock_bin / name
            path.write_text(f"#!{sys.executable}\n{MOCK}")
            path.chmod(0o755)
        self.queue = base / "replies"
        self.env.update(PATH=f"{mock_bin}:{os.environ['PATH']}",
                        CHECKOUT=str(self.root), REPLIES=str(self.queue))

    def invoke(self, args, replies=(), status=0, host=True, arch="x86_64", kernel="Linux"):
        calls = [(["uname", "-m"], arch, 0), (["uname", "-s"], kernel, 0)] if host else []
        self.queue.write_text(json.dumps([*calls, *replies]))
        # Stand in for the packaged list of attrNames. The flake separately
        # compares the actual native package output against the exported set.
        inventory = ["peerunlock", "clippy", "formatting", "workspace-tests"]
        if kernel == "Linux":
            inventory.extend(["encrypted-boot", "initrd-recovery-reserve", "unlock", "smoke",
                              "peerunlockd", "qualify", "future-check"])
            if arch == "x86_64":
                inventory.append("lab-installer")
        result = subprocess.run(["bash", str(SCRIPT), *args], cwd=self.root / "crates",
                                env={**self.env, "QUALIFY_CHECKS": " ".join(inventory)},
                                capture_output=True, text=True, start_new_session=True)
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, status, output)
        self.assertEqual(json.loads(self.queue.read_text()), [], output)
        return output

    def test_arguments(self):
        self.assertIn("Usage", self.invoke(["--help"], host=False))
        for args in ([], ["bogus"], ["list", "locked-unstable"], ["run"], ["run", "stable"],
                     ["run", REV[:39]], ["run", REV + "0"],
                     ["quick", "--log-format", "bad"], ["quick", "stable-26.11"],
                     ["run", REV.upper()], ["check", "unknown", REV], ["check", "unlock"],
                     ["log", "unlock", "locked-unstable"], ["log", "unlock", REV, "extra"],
                     ["run", "stable-26.11"], ["run", "release-26.11", "--confirm-release"]):
            with self.subTest(args=args):
                self.assertIn("--help", self.invoke(args, status=2, host=False))

    def test_list_installed_checks(self):
        names = self.invoke(["list"], host=False).splitlines()
        self.assertEqual(len(names), len(set(names)))
        help_words = self.invoke(["--help"], host=False).split()
        for name in ("encrypted-boot", "initrd-recovery-reserve"):
            self.assertIn(name, names)
            self.assertIn(name, help_words)
        self.assertNotIn("initrd-measurements", names)
        arm = self.invoke(["list"], host=False, arch="aarch64").splitlines()
        self.assertCountEqual(names, [*arm, "lab-installer"])
        self.invoke(["check", "lab-installer", REV], status=2, host=False, arch="aarch64")
        target = f".#checks.{SYSTEM}.lab-installer"
        self.invoke(["check", "lab-installer", REV], [
            (NIX_CONFIG, json.dumps(CONFIG), 0), ([*BUILD, target], "", 0),
        ])

    def test_full_run(self):
        (self.root / "flake.nix").write_text("# local edit\n")
        output = self.invoke(["run", "locked-unstable"], [
            (NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "character special file", 0),
            (["nix", "flake", "check", *LOCKED, "--builders", "", "-L", "."], "suite diagnostic\n", 0),
        ])
        patch = subprocess.check_output(["git", "diff", "--no-ext-diff", "--no-textconv", "--binary", "HEAD", "--"],
                                        cwd=self.root, env=self.env)
        self.assertIn(f"Tracked patch SHA-256: {hashlib.sha256(patch).hexdigest()}", output)
        for expected in (str(self.root), self.head, "dirty", " M flake.nix", SYSTEM, REV,
                         "Baseline: locked-unstable", "Comprehensive qualification", "suite diagnostic", "Passed: flake check"):
            self.assertIn(expected, output)

    def test_reject_unrelated_checkout(self):
        (self.root / "crates/cli/Cargo.toml").unlink()
        output = self.invoke(["run", REV], status=1, host=False)
        self.assertIn("expected the PeerUnlock root flake", output)

    def test_moving_baselines_resolved_once_for_full_run(self):
        for args, resolution in [
            (["release-26.11"], (METADATA, json.dumps({"revision": REV}), 0)),
            (["current-unstable"], (UNSTABLE, REV + "\n", 0)),
            (["stable-26.11", "--confirm-release"], (STABLE, f"{REV}\n\n{URL}", 0)),
        ]:
            with self.subTest(args=args):
                output = self.invoke(["run", *args], [
                    resolution, (NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "character special file", 0),
                    (SUITE, "", 0),
                ])
                self.assertIn(f"Baseline: {args[0]}", output)
                if args[0] == "stable-26.11":
                    self.assertIn(URL, output)

    def test_check_and_log(self):
        target = f".#checks.{SYSTEM}.workspace-tests"
        output = self.invoke(["check", "workspace-tests", REV], [
            (NIX_CONFIG, json.dumps(CONFIG), 0), ([*BUILD, target], "build log", 0),
        ])
        self.assertIn("build log", output)
        self.assertIn("Working tree: clean", output)
        self.assertNotIn("Passed: flake check", output)
        for status in (0, 9):
            output = self.invoke(["log", "workspace-tests", REV], [
                (["nix", "log", *OVERRIDE, target], "guest log", status),
            ], status=status)
            self.assertIn("guest log", output)
            self.assertNotIn("Passed:", output)

    def test_recovery_reserve_check_and_log(self):
        check = "initrd-recovery-reserve"
        for arch, baseline, resolution in [
            ("x86_64", ["locked-unstable"], []),
            ("aarch64", ["stable-26.11", "--confirm-release"], [(STABLE, f"{REV}\n{URL}", 0)]),
        ]:
            with self.subTest(arch=arch, baseline=baseline):
                system = f"{arch}-linux"
                config = dict(CONFIG, system={"value": system})
                target = f".#checks.{system}.{check}"
                output = self.invoke(["check", check, *baseline], [
                    *resolution, (NIX_CONFIG, json.dumps(config), 0), (KVM, "character special file", 0),
                    ([*(LOCKED_BUILD if baseline == ["locked-unstable"] else BUILD), target], "", 0),
                ], arch=arch)
                self.assertIn(f"Passed: check {check}", output)
                output = self.invoke(["log", check, REV], [
                    (["nix", "log", *OVERRIDE, target], "reserve log", 0),
                ], arch=arch)
                self.assertIn("reserve log", output)

    def test_measure_uses_fresh_driver_and_private_scratch(self):
        self.env["TMPDIR"] = str(self.root.parent)
        results = []
        for status in (0, 9):
            if status:
                (self.root / "flake.nix").write_text("# measurement edit\n")
            output = self.invoke(["measure", "locked-unstable"], [
                (NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "character special file", 0),
                (["nix", "run", *LOCKED, "--builders", "", "-L", ".#initrd-measurements", "--",
                  "-o", "MEASUREMENT_OUTPUT"], "", status),
            ], status=status)
            folder = Path(next(s.split(": ", 1)[1] for s in output.splitlines()
                               if s.startswith("Measurement evidence: ")))
            receipt = (folder / "checkout").read_text()
            self.assertIn(self.head, receipt)
            if status:
                digest = next(line for line in output.splitlines() if line.startswith("Tracked patch SHA-256:"))
                self.assertIn(digest, receipt)
            else:
                self.assertIn("clean\n", receipt)
            self.assertFalse(Path((folder / "mock-scratch").read_text()).exists())
            results.append(folder)
        self.assertNotEqual(*results)

    def test_quick_builds_native_check_outputs_together(self):
        for kernel, arch, system in [("Linux", "x86_64", SYSTEM), ("Linux", "aarch64", "aarch64-linux"),
                                     ("Darwin", "arm64", "aarch64-darwin")]:
            with self.subTest(system=system):
                names = ["peerunlock", "formatting", "clippy", "workspace-tests"]
                replies = [(NIX_CONFIG, json.dumps(dict(CONFIG, system={"value": system})), 0)]
                if kernel == "Linux":
                    names += ["peerunlockd", "qualify", "smoke"]
                    replies.append((KVM, "character special file", 0))
                targets = [f".#checks.{system}.{name}" for name in names]
                output = self.invoke(["quick"], [*replies, ([*LOCKED_BUILD, *targets], "built", 0)],
                                     kernel=kernel, arch=arch)
                for receipt in [self.head, REV, "Baseline: locked-unstable", "Quick qualification elapsed:",
                                "Quick qualification checks: " + " ".join(names), "Passed: quick qualification"]:
                    self.assertIn(receipt, output)
                if kernel == "Darwin":
                    self.assertEqual(set(names), set(self.invoke(["list"], host=False, kernel=kernel).splitlines()))
                    self.invoke(["run", REV], [replies[0], (SUITE, "complete", 0)], kernel=kernel, arch=arch)
                    self.invoke(["measure", REV], status=1, kernel=kernel, arch=arch)

    def test_unsupported_darwin_builder(self):
        self.assertIn("unsupported native builder", self.invoke(["quick"], status=1, kernel="Darwin", arch="x86_64"))

    def test_quick_failure_and_interrupt(self):
        targets = [f".#checks.{SYSTEM}.{name}" for name in
                   ("peerunlock", "formatting", "clippy", "workspace-tests", "peerunlockd", "qualify", "smoke")]
        for result, expected in [(23, 23), ("interrupt", 130)]:
            output = self.invoke(["quick", "--log-format", "internal-json", REV], [
                (NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "character special file", 0),
                ([*BUILD, "--log-format", "internal-json", *targets], "", result),
            ], status=expected)
            self.assertNotIn("Passed:", output)
            self.assertIn("Quick qualification elapsed:", output)
        output = self.invoke(["quick"], [(NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "", 1)], status=1)
        self.assertIn("/dev/kvm", output)
        self.assertNotIn("Passed:", output)

    def test_smoke_check_and_log(self):
        target = f".#checks.{SYSTEM}.smoke"
        self.invoke(["check", "smoke", "locked-unstable"], [
            (NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "character special file", 0), ([*LOCKED_BUILD, target], "", 0),
        ])
        self.invoke(["log", "smoke", REV], [(["nix", "log", *OVERRIDE, target], "", 0)])

    def test_bad_resolutions(self):
        for url in (URL.replace("26.11.123", "26.11beta123"), URL.replace("releases.", "channels."),
                    URL.replace("/26.11/", "/26.05/"), URL + "?other"):
            with self.subTest(url=url):
                self.invoke(["run", "stable-26.11", "--confirm-release"], [
                    (STABLE, f"{REV}\n{url}", 0),
                ], status=1)
        self.invoke(["run", "current-unstable"], [(UNSTABLE, REV[:12], 0)], status=1)
        self.invoke(["run", "current-unstable"], [(UNSTABLE, REV, 22)], status=22)
        # A failing metadata command may still emit valid JSON.
        self.invoke(["run", "release-26.11"], [(METADATA, json.dumps({"revision": REV}), 42)], status=42)
        self.invoke(["run", "release-26.11"], [(METADATA, "{}", 0)], status=1)
        (self.root / "flake.lock").write_text("{}")
        self.invoke(["run", "locked-unstable"], status=1)

    def test_builder_requirements(self):
        for kernel, arch in (("FreeBSD", "x86_64"), ("Linux", "i686")):
            self.invoke(["run", REV], status=1, kernel=kernel, arch=arch)
        other = dict(CONFIG, system={"value": "aarch64-linux"})
        self.invoke(["run", REV], [(NIX_CONFIG, json.dumps(other), 0)], status=1)
        self.invoke(["check", "peerunlock", REV], [
            (NIX_CONFIG, json.dumps(other), 0), ([*BUILD, ".#checks.aarch64-linux.peerunlock"], "", 0),
        ], arch="aarch64")
        cross_eval = dict(CONFIG, **{"eval-system": {"value": "aarch64-darwin"}})
        self.invoke(["run", REV], [(NIX_CONFIG, json.dumps(cross_eval), 0)], status=1)
        self.invoke(["run", REV], [(NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "", 1)], status=1)
        for features in (["kvm"], ["nixos-test"]):
            config = dict(CONFIG, **{"system-features": {"value": features}})
            for check in ("smoke", "encrypted-boot", "initrd-recovery-reserve"):
                with self.subTest(check=check, features=features):
                    self.invoke(["check", check, REV], [
                        (NIX_CONFIG, json.dumps(config), 0), (KVM, "character special file", 0),
                    ], status=1)

    def test_gate_failure_stops_qualification(self):
        output = self.invoke(["run", REV], [
            (NIX_CONFIG, json.dumps(CONFIG), 0), (KVM, "character special file", 0), (SUITE, "", 23),
        ], status=23)
        self.assertIn("Failed: flake check (exit 23)", output)
        self.assertIn("mock command diagnostic", output)
        self.assertNotIn("Passed:", output)


class SmokeEvidenceTest(unittest.TestCase):
    fixture = runpy.run_path(os.environ.get("SMOKE_GUEST", Path(__file__).with_name("smoke-guest.py")))

    def test_smoke_retirement_evidence(self):
        extent = self.fixture["retirement_extent"]
        with tempfile.TemporaryDirectory() as tmp:
            history = Path(tmp, "record")
            self.assertEqual(extent(history, remote=False, started=False), "absent")
            for remote in (False, True):
                with self.assertRaises(FileNotFoundError):
                    extent(history, remote=remote, started=True)
            for remote, size in [(True, 64), (False, 8)]:
                valid = b"PUHIST1\n" + bytes(size - 8)
                history.write_bytes(valid)
                self.assertEqual(extent(history, remote, True), str(size))
                for invalid in (b"", valid[1:], valid + bytes(56), b"X" + valid[1:]):
                    history.write_bytes(invalid)
                    with self.assertRaises(AssertionError):
                        extent(history, remote, True)

    @unittest.skipUnless(shutil.which("cpio"), "requires GNU cpio (supplied by the Linux check)")
    def test_enrollment_preserves_image_and_unit(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            stage = work / "stage"
            (stage / "smoke").mkdir(parents=True)
            (stage / "smoke/identity").write_bytes(bytes(32))
            (stage / "smoke/identity").chmod(0o600)
            base = work / "base"
            base.write_bytes(b"pristine!")
            unit = work / "unit"
            placeholder, cid = "0" * 64, "a" * 64
            unit.write_text(f"[Service]\nExecStart=/daemon --authorized-peer {placeholder}\nMemoryMax=64M\n")
            image = work / "private"
            self.fixture["enroll"](stage, image, base, unit, placeholder, cid, "cpio")
            data = image.read_bytes()
            self.assertEqual(image.stat().st_mode & 0o777, 0o600)
            self.assertTrue(data.startswith(base.read_bytes() + bytes(3)))
            payload = data[(base.stat().st_size + 3) & ~3:]
            reader = runpy.run_path(os.environ.get("ARCHIVE_READER", SCRIPT.parents[1] / "modules/check-initrd-contents.py"))
            entries = {name.decode(): (fields, offset) for name, fields, offset in reader["members"](payload)}
            path = "etc/systemd/system.control/peerunlock.service"
            self.assertEqual(set(entries), {"smoke", "smoke/identity", str(Path(path).parent), path})
            fields, pos = entries["smoke/identity"]
            self.assertEqual(fields[1:4], (0o100600, 0, 0))
            self.assertEqual(payload[pos:pos + fields[6]], bytes(32))
            fields, pos = entries[path]
            self.assertEqual(payload[pos:pos + fields[6]].decode(), unit.read_text().replace(placeholder, cid))


if __name__ == "__main__":
    unittest.main()
