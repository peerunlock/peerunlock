"""Offline candidate assembly, fresh-download and workflow-attempt fixtures."""
import copy
import json
import os
from pathlib import Path
import platform
import runpy
import shutil
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile


ROOT = Path(__file__).resolve().parents[2]
CI = Path(os.environ.get("CI_TOOLS", ROOT / "tools/ci"))
candidate = runpy.run_path(str(CI / "candidate.py"))
assemble = runpy.run_path(os.environ.get("ASSEMBLER", ROOT / "nix/tools/candidate-archive.py"))["assemble"]
TAG = "v0.1.0-rc.1"


class CandidateTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(self.root)
        env = patch.dict(os.environ, SYSTEM="x86_64-linux", GITHUB_SHA="a" * 40, IDENTIFIER=TAG,
                         GITHUB_REF="refs/tags/" + TAG, GITHUB_REF_TYPE="tag", GITHUB_REF_NAME=TAG,
                         GITHUB_RUN_ID="123", GITHUB_RUN_ATTEMPT="2", BUILD_ATTEMPT="2",
                         GITHUB_SERVER_URL="https://github.com", GITHUB_REPOSITORY="example/project",
                         CLI_ID="101", DAEMON_ID="102", EVIDENCE_ID="103")
        env.start()
        self.addCleanup(env.stop)
        for name in ("Cargo.lock", "flake.lock"):
            Path(name).write_text(name + "\n")
        digests = {}
        for system in candidate["SYSTEMS"]:
            notices = self.root / (system + ".txt")
            notices.write_text("Reviewed notices for " + system + "\n")
            digests[system] = candidate["sha256"](notices)
        Path("nix/licenses").mkdir(parents=True)
        Path("nix/licenses/reviewed.json").write_text(json.dumps({"licenses": digests}))
        self.shell = shutil.which("bash")
        self.bin = self.root / "tools"
        self.bin.mkdir()
        for name in ("unzip", "tar", "gzip"):
            (self.bin / name).symlink_to(shutil.which(name))

    def row(self, system):
        temp = self.root / system
        dist = temp / "dist"
        evidence = temp / "evidence"
        dist.mkdir(parents=True)
        (evidence / "audit").mkdir(parents=True)
        os.environ.update(SYSTEM=system, RUNNER_TEMP=str(temp),
                          DAEMON_ID="" if system == "aarch64-darwin" else "102")
        files = candidate["filenames"](system, TAG)
        outputs = {name: f"/nix/store/fixture-{name}" for name in files}
        build = dict(system=system, version="0.1.0", revision=os.environ["GITHUB_SHA"], outputs=outputs,
                     locks={p: candidate["sha256"](Path(p)) for p in ("Cargo.lock", "flake.lock")})
        (evidence / "build.json").write_text(json.dumps(build))
        (evidence / "check-outputs.json").write_text(json.dumps([dict(drvPath="fixture.drv", outputs=outputs)]))
        (evidence / "provenance.txt").write_text(
            f'source={build["revision"]}\nsystem={system}\nref=refs/tags/{TAG}\nversion=0.1.0\n'
            f'identifier={TAG}\ncli-artifact=101\ndaemon-artifact={os.environ["DAEMON_ID"]}\n'
            'run=https://github.com/example/project/actions/runs/123 attempt=2\n')
        inputs = {"build.json": evidence / "build.json"}
        for name, filename in files.items():
            exe = temp / name
            exe.write_text(f'#!{self.shell}\nset -eu\n'
                           '[[ $PATH == /usr/bin:/bin && -d $HOME && -z ${GITHUB_SHA:-} ]]\n'
                           'case "$1" in\n'
                           f'  --version) echo "{name} 0.1.0";;\n'
                           '  list) [[ ${0##*/} == peerunlock ]];;\n  *) exit 1;;\nesac\n')
            exe.chmod(0o755)
            ext = ".zip" if system == "aarch64-darwin" else ".tar.gz"
            archive = dist / filename
            licenses = self.root / (system + ".txt")
            assemble(exe, archive, licenses)
            os.utime(exe, (123456789, 123456789))
            os.utime(licenses, (123456789, 123456789))
            second = temp / ("again" + ext)
            assemble(exe, second, licenses)
            self.assertEqual(second.read_bytes(), archive.read_bytes())
            audit = f"audit/{name}.json"
            (evidence / audit).write_text('{"packages": []}')
            inputs.update({name: exe, name + ext: archive, audit: evidence / audit})
        (evidence / "hashes").write_text("".join(f'{candidate["sha256"](path)}  {label}\n'
                                                 for label, path in inputs.items()))
        return dist, evidence

    def verify(self):
        with patch.dict(os.environ, PATH=str(self.bin)):
            return candidate["verify"]()

    def test_five_downloads_and_manifest(self):
        receipts = []
        downloads = self.root / "downloads"
        downloads.mkdir()
        for system in candidate["SYSTEMS"]:
            dist, _ = self.row(system)
            self.assertEqual(candidate["handoff"](), "101" if system.endswith("darwin") else "101,102")
            # Linux exercises both unpackers. Only Apple's signature tool is a stand-in.
            run = subprocess.run

            def native_tool(args, **kwargs):
                if args[0] == "/usr/bin/codesign":
                    self.assertEqual(args[1:-1], ["--verify", "--strict", "--verbose=2"])
                    return subprocess.CompletedProcess(args, 0)
                return run(args, **kwargs)

            with patch("subprocess.run", side_effect=native_tool):
                receipts.append(self.verify())
            for archive in dist.iterdir():
                shutil.copy(archive, downloads)
        self.assertEqual({p.name for p in downloads.iterdir()}, {
            f"peerunlock-{TAG}-x86_64-linux-musl.tar.gz", f"peerunlockd-{TAG}-x86_64-linux-musl.tar.gz",
            f"peerunlock-{TAG}-aarch64-linux-musl.tar.gz", f"peerunlockd-{TAG}-aarch64-linux-musl.tar.gz",
            f"peerunlock-{TAG}-aarch64-darwin.zip",
        })
        sums = downloads / "SHA256SUMS"
        sums.write_text(candidate["checksums"](receipts))
        self.assertEqual(len(sums.read_text().splitlines()), 5)
        subprocess.run(["sha256sum", "-c", sums], cwd=downloads, check=True)
        for key in ("revision", "run", "attempt", "identifier", "system"):
            stale = copy.deepcopy(receipts)
            stale[1][key] = "wrong"
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "provenance"):
                candidate["checksums"](stale)
        receipts[2]["archives"].clear()
        with self.assertRaisesRegex(ValueError, "archive set"):
            candidate["checksums"](receipts)

    def test_reject_other_platform_notices_even_with_producer_hash(self):
        dist, evidence = self.row("x86_64-linux")
        archive = next(dist.glob("peerunlock-*.tar.gz"))
        old = candidate["sha256"](archive)
        assemble(dist.parent / "peerunlock", archive, self.root / "aarch64-linux.txt")
        hashes = evidence / "hashes"
        hashes.write_text(hashes.read_text().replace(old, candidate["sha256"](archive)))
        with self.assertRaisesRegex(ValueError, "incorrect LICENSES.txt"):
            self.verify()

    def test_missing_duplicate_and_old_upload_ids(self):
        for change in (dict(BUILD_ATTEMPT="1"), dict(CLI_ID=""), dict(DAEMON_ID="101"),
                       dict(EVIDENCE_ID=""), dict(DAEMON_ID="12x"), dict(SYSTEM="aarch64-darwin")):
            with self.subTest(change=change), patch.dict(os.environ, change), self.assertRaises(ValueError):
                candidate["handoff"]()

    def test_reject_mismatched_download_or_evidence(self):
        dist, evidence = self.row("x86_64-linux")
        for env in (dict(GITHUB_SHA="b" * 40), dict(GITHUB_REF="refs/tags/v0.1.0"),
                    dict(GITHUB_RUN_ATTEMPT="3"), dict(GITHUB_RUN_ID="124"), dict(CLI_ID="111")):
            with self.subTest(env=env), patch.dict(os.environ, env), self.assertRaises(ValueError):
                self.verify()
        exe = next(dist.iterdir())
        for file in (Path("Cargo.lock"), Path("flake.lock"), exe, evidence / "audit/peerunlock.json",
                     evidence / "hashes", evidence / "build.json"):
            original = file.read_bytes()
            file.write_bytes(original + b'x')
            with self.subTest(file=file), self.assertRaises(ValueError):
                self.verify()
            file.write_bytes(original)
        exe.unlink()
        with self.assertRaisesRegex(ValueError, "download set"):
            self.verify()

    def test_reject_nonexecutable_and_extra_member(self):
        for ext in (".tar.gz", ".zip"):
            executable = ("peerunlock", 0o755)
            notices = ("LICENSES.txt", 0o644)
            for entries in ([("peerunlock", 0o644), notices], [executable], [executable, notices, ("bin/other", 0o755)],
                            [executable, ("LICENSE-MIT", 0o644), ("LICENSE-APACHE", 0o644)],
                            [executable, ("LICENSES.txt", 0o755)]):
                archive = self.root / ("bad" + ext)
                if ext == ".zip":
                    with zipfile.ZipFile(archive, "w") as output:
                        for name, mode in entries:
                            item = zipfile.ZipInfo(name)
                            item.external_attr = (0o100000 | mode) << 16
                            output.writestr(item, b"")
                else:
                    with tarfile.open(archive, "w:gz") as output:
                        for name, mode in entries:
                            item = tarfile.TarInfo(name)
                            item.mode = mode
                            output.addfile(item)
                with self.subTest(ext=ext, entries=entries), self.assertRaisesRegex(ValueError, "members or modes"):
                    candidate["unpack"](archive, self.root, "peerunlock", "unused")

    def test_clean_checkout_identifier_and_tag_attribution(self):
        repo = self.root / "repo"
        subprocess.run(["git", "init", "-q", repo], check=True)
        os.chdir(repo)
        git = ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
               "-c", "commit.gpgsign=false"]
        subprocess.run([*git, "commit", "-q", "--allow-empty", "-m", "fixture"], check=True)
        revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        subprocess.run([*git, "tag", "-a", TAG, "-m", "fixture"], check=True)
        system, arch = {"x86_64": ("x86_64-linux", "X64"), "aarch64": ("aarch64-linux", "ARM64"),
                        "arm64": ("aarch64-darwin", "ARM64")}[platform.machine()]
        output = self.root / "github-env"
        os.environ.update(GITHUB_SHA=revision, GITHUB_ENV=str(output), SYSTEM=system, RUNNER_ARCH=arch)
        cmd = [self.shell, CI / "source.sh"]
        subprocess.run(cmd, check=True)
        with patch.dict(os.environ, GITHUB_REF_TYPE="branch"):
            subprocess.run(cmd, check=True)
        self.assertEqual(output.read_text().splitlines(), [f"IDENTIFIER={TAG}", f"IDENTIFIER={revision[:12]}"])
        for env in (dict(GITHUB_SHA="c" * 40), dict(GITHUB_REF="refs/tags/v0.2.0")):
            with patch.dict(os.environ, env):
                self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
        Path("untracked").touch()
        self.assertNotEqual(subprocess.run(cmd).returncode, 0)


if __name__ == "__main__":
    unittest.main()
