"""Offline candidate assembly, fresh-download and workflow-attempt fixtures."""
import copy
import hashlib
import io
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
VERSION = "1.2.3"
TAG = "v" + VERSION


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
                         GITHUB_EVENT_NAME="push", OFFICIAL_RELEASE="true",
                         GITHUB_SERVER_URL="https://github.com", GITHUB_REPOSITORY="example/project",
                         CLI_ID="101", DAEMON_ID="102", EVIDENCE_ID="103", MOBILE_ID="104")
        env.start()
        self.addCleanup(env.stop)
        for name in ("Cargo.lock", "flake.lock"):
            Path(name).write_text(name + "\n")
        Path("Cargo.toml").write_text(f'[workspace.package]\nversion = "{VERSION}"\n')
        Path("mobile").mkdir()
        Path("mobile/Cargo.toml").write_text(f'[package]\nversion = "{VERSION}"\n')
        digests = {}
        for system in candidate["SYSTEMS"]:
            notices = self.root / (system + ".txt")
            notices.write_text("Reviewed notices for " + system + "\n")
            digests[system] = candidate["sha256"](notices)
        Path("nix/licenses").mkdir(parents=True)
        self.mobile_text = {p: p.encode() for p in ("LICENSES.txt", "licenses/NOTICE", "licenses/NOTICE.toolchain",
                                                    "kotlin/uniffi/peerunlock_mobile/peerunlock_mobile.kt")}
        self.android = {p: hashlib.sha256(data).hexdigest() for p, data in self.mobile_text.items()}
        Path("nix/licenses/reviewed.json").write_text(json.dumps({"licenses": digests, "android": self.android}))
        self.shell = shutil.which("bash")
        self.bin = self.root / "tools"
        self.bin.mkdir()
        for name in ("unzip", "tar", "gzip"):
            (self.bin / name).symlink_to(shutil.which(name))

    def mobile_payload(self):
        files = dict(self.mobile_text)
        for abi, machine in (("arm64-v8a", 183), ("x86_64", 62)):
            files[f"jniLibs/{abi}/libpeerunlock_mobile.so"] = (
                b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00" + machine.to_bytes(2, "little") + bytes(44))
        files["build.json"] = json.dumps(dict(version=VERSION, revision=os.environ["GITHUB_SHA"])).encode()
        return files

    def mobile_archive(self, path, files):
        with tarfile.open(path, "w:gz") as output:
            for name, data in files.items():
                entry = tarfile.TarInfo("./" + name)
                entry.size = len(data)
                output.addfile(entry, io.BytesIO(data))

    def row(self, system, *, display=None):
        temp = self.root / system
        dist = temp / "dist"
        evidence = temp / "evidence"
        dist.mkdir(parents=True)
        (evidence / "audit").mkdir(parents=True)
        base = 100 + 10 * candidate["SYSTEMS"].index(system)
        os.environ.update(SYSTEM=system, RUNNER_TEMP=str(temp), CLI_ID=str(base + 1),
                          MOBILE_ID="104" if system == "x86_64-linux" else "",
                          DAEMON_ID="" if system == "aarch64-darwin" else str(base + 2))
        identifier = os.environ["IDENTIFIER"]
        files = candidate["executable_filenames"](system, identifier)
        if display is None:
            display = VERSION if os.environ["OFFICIAL_RELEASE"] == "true" else VERSION + "-dev+g" + os.environ["GITHUB_SHA"][:12]
        outputs = {name: f"/nix/store/fixture-{name}" for name in files}
        build = dict(system=system, version=VERSION, revision=os.environ["GITHUB_SHA"], outputs=outputs,
                     locks={p: candidate["sha256"](Path(p)) for p in ("Cargo.lock", "flake.lock")})
        (evidence / "build.json").write_text(json.dumps(build))
        (evidence / "check-outputs.json").write_text(json.dumps([dict(drvPath="fixture.drv", outputs=outputs)]))
        (evidence / "provenance.txt").write_text(
            f'source={build["revision"]}\nsystem={system}\nref={os.environ["GITHUB_REF"]}\nversion={VERSION}\n'
            f'identifier={identifier}\ncli-artifact={os.environ["CLI_ID"]}\ndaemon-artifact={os.environ["DAEMON_ID"]}\n'
            f'mobile-artifact={os.environ["MOBILE_ID"]}\n'
            'run=https://github.com/example/project/actions/runs/123 attempt=2\n')
        inputs = {"build.json": evidence / "build.json"}
        for name, filename in files.items():
            exe = temp / name
            exe.write_text(f'#!{self.shell}\nset -eu\n'
                           '[[ $PATH == /usr/bin:/bin && -d $HOME && -z ${GITHUB_SHA:-} ]]\n'
                           'case "$1" in\n'
                           f'  --version) echo "{name} {display}";;\n'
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
        if system == "x86_64-linux":
            archive = dist / candidate["filenames"](system, identifier)["mobile"]
            self.mobile_archive(archive, self.mobile_payload())
            (evidence / "mobile.sha256").write_text(f'{candidate["sha256"](archive)}  peerunlock-mobile-android.tar.gz\n')
        return dist, evidence

    def verify(self):
        with patch.dict(os.environ, PATH=str(self.bin)):
            return candidate["verify"]()

    def test_six_downloads_and_manifest(self):
        receipts = []
        downloads = self.root / "downloads"
        downloads.mkdir()
        for system in candidate["SYSTEMS"]:
            dist, _ = self.row(system)
            ids = [os.environ["CLI_ID"]]
            if system.endswith("linux"):
                ids.append(os.environ["DAEMON_ID"])
            if system == "x86_64-linux":
                ids.append(os.environ["MOBILE_ID"])
            self.assertEqual(candidate["handoff"](), ",".join(ids))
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
            f"peerunlock-mobile-{TAG}-android.tar.gz",
        })
        sums = downloads / "SHA256SUMS"
        manifest, ids = candidate["checksums"](receipts)
        self.assertEqual(ids, ["101", "102", "104", "111", "112", "121"])
        sums.write_text(manifest)
        self.assertEqual(len(sums.read_text().splitlines()), 6)
        subprocess.run(["sha256sum", "-c", sums], cwd=downloads, check=True)
        for key in ("revision", "run", "attempt", "identifier", "system"):
            stale = copy.deepcopy(receipts)
            stale[1][key] = "wrong"
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "provenance"):
                candidate["checksums"](stale)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            candidate["checksums"](receipts[:2])
        for wrong in ("101", "1x", ""):
            bad = copy.deepcopy(receipts)
            bad[1]["ids"][next(iter(bad[1]["ids"]))] = wrong
            with self.assertRaisesRegex(ValueError, "artifact IDs"):
                candidate["checksums"](bad)
        receipts[2]["archives"].clear()
        with self.assertRaisesRegex(ValueError, "archive set"):
            candidate["checksums"](receipts)

    def test_reject_other_platform_notices_even_with_producer_hash(self):
        dist, evidence = self.row("x86_64-linux")
        archive = dist / f"peerunlock-{TAG}-x86_64-linux-musl.tar.gz"
        old = candidate["sha256"](archive)
        assemble(dist.parent / "peerunlock", archive, self.root / "aarch64-linux.txt")
        hashes = evidence / "hashes"
        hashes.write_text(hashes.read_text().replace(old, candidate["sha256"](archive)))
        with self.assertRaisesRegex(ValueError, "incorrect LICENSES.txt"):
            self.verify()

    def test_executable_checksum_is_independent_of_archive_checksum(self):
        _, evidence = self.row("x86_64-linux")
        hashes = evidence / "hashes"
        digest = candidate["sha256"](evidence.parent / "peerunlock")
        hashes.write_text(hashes.read_text().replace(digest + "  peerunlock\n", "0" * 64 + "  peerunlock\n"))
        with self.assertRaisesRegex(ValueError, "producer checksum mismatch for peerunlock$"):
            self.verify()

    def test_tag_must_match_package_version(self):
        self.row("x86_64-linux")
        for wrong in ("v0.2.0", TAG + "-rc.1"):
            with patch.dict(os.environ, IDENTIFIER=wrong), self.assertRaisesRegex(ValueError, "package version"):
                self.verify()
        Path("Cargo.toml").write_text('[workspace.package]\nversion = "0.2.0"\n')
        with self.assertRaisesRegex(ValueError, "workspace package version"):
            self.verify()

    def test_branch_candidate_runs_both_development_executables(self):
        with patch.dict(os.environ, IDENTIFIER="a"*12, GITHUB_REF="refs/heads/main", GITHUB_REF_TYPE="branch",
                        OFFICIAL_RELEASE="false"):
            self.row("x86_64-linux")
            self.verify()

    def test_tag_dispatch_rejects_release_version(self):
        with patch.dict(os.environ, OFFICIAL_RELEASE="false"):
            self.row("x86_64-linux", display=VERSION)
            with self.assertRaisesRegex(ValueError, "unexpected peerunlock version"):
                self.verify()

    def test_missing_duplicate_and_old_upload_ids(self):
        for change in (dict(BUILD_ATTEMPT="1"), dict(CLI_ID=""), dict(DAEMON_ID="101"),
                       dict(EVIDENCE_ID=""), dict(DAEMON_ID="12x"), dict(SYSTEM="aarch64-darwin"),
                       dict(MOBILE_ID=""), dict(MOBILE_ID="102"), dict(SYSTEM="aarch64-linux")):
            with self.subTest(change=change), patch.dict(os.environ, change), self.assertRaises(ValueError):
                candidate["handoff"]()

    def test_mobile_archive_rejections(self):
        payload = self.mobile_payload()
        path = self.root / "mobile.tar.gz"
        arm = "jniLibs/arm64-v8a/libpeerunlock_mobile.so"
        changes = [(arm, payload["jniLibs/x86_64/libpeerunlock_mobile.so"]), ("../unexpected", b"extra")]
        for key in ("version", "revision"):
            metadata = json.loads(payload["build.json"])
            metadata[key] = "wrong"
            changes.append(("build.json", json.dumps(metadata).encode()))
        changes.extend((name, b"truncated") for name in self.mobile_text)
        changes.extend((name, None) for name in payload)
        for name, replacement in changes:
            files = dict(payload)
            if replacement is None:
                del files[name]
            else:
                files[name] = replacement
            self.mobile_archive(path, files)
            with self.subTest(name=name, missing=replacement is None), self.assertRaises(ValueError):
                candidate["verify_mobile"](path, VERSION, os.environ["GITHUB_SHA"], self.android)

    def test_reject_mismatched_download_or_evidence(self):
        dist, evidence = self.row("x86_64-linux")
        for env in (dict(GITHUB_SHA="b" * 40), dict(GITHUB_REF="refs/tags/v0.2.0"),
                     dict(GITHUB_RUN_ATTEMPT="3"), dict(GITHUB_RUN_ID="124"), dict(CLI_ID="111"), dict(MOBILE_ID="105")):
            with self.subTest(env=env), patch.dict(os.environ, env), self.assertRaises(ValueError):
                self.verify()
        exe = next(dist.iterdir())
        for file in (Path("Cargo.lock"), Path("flake.lock"), exe, evidence / "mobile.sha256", evidence / "audit/peerunlock.json",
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

    def test_cargo_build_identity_across_incremental_builds(self):
        repo = self.root / "project"
        crate = repo / "crates/core"
        (crate / "src").mkdir(parents=True)
        (repo / "Cargo.toml").write_text('[workspace]\nmembers=["crates/core"]\nresolver="3"\n'
                                        '[workspace.package]\nversion="0.2.3"\n')
        (crate / "Cargo.toml").write_text('[package]\nname="fixture"\nversion.workspace=true\nedition="2024"\n')
        shutil.copy(os.environ.get("VERSION_SCRIPT", ROOT / "crates/core/build.rs"), crate / "build.rs")
        (crate / "src/main.rs").write_text('fn main() { println!("{}", env!("PEERUNLOCK_DISPLAY_VERSION")); }')
        os.chdir(repo)
        os.environ.pop("PEERUNLOCK_BUILD_ID", None)
        os.environ.update(CARGO_HOME=str(self.root / "cargo"), CARGO_TARGET_DIR=str(self.root / "target"))

        def display():
            return subprocess.check_output(["cargo", "run", "--offline", "--quiet"], text=True).strip()

        self.assertEqual(display(), "0.2.3-dev+unknown")
        subprocess.run(["git", "init", "-q"], check=True)
        self.assertEqual(display(), "0.2.3-dev+unknown.dirty")
        subprocess.run(["git", "add", "."], check=True)
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                        "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"], check=True)
        revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        clean = f"0.2.3-dev+g{revision[:12]}"
        self.assertEqual(display(), clean)
        Path("untracked").touch()
        self.assertEqual(display(), clean + ".dirty")
        Path("untracked").unlink()
        self.assertEqual(display(), clean)
        cases = {revision: clean, revision + "-dirty": clean + ".dirty", "0" * 40 + "-dirty": "0.2.3-dev+unknown.dirty",
                 "unknown": "0.2.3-dev+unknown", "v0.2.4@" + revision: "0.2.3-dev+unknown",
                 "v0.2.3@" + revision: "0.2.3"}
        for identity, expected in cases.items():
            with self.subTest(identity=identity), patch.dict(os.environ, PEERUNLOCK_BUILD_ID=identity):
                self.assertEqual(display(), expected)

        manifest = Path("Cargo.toml")
        manifest.write_text(manifest.read_text().replace('version="0.2.3"', 'version="0.2.4"'))
        for tag, expected in (("v0.2.3", "0.2.4-dev+unknown"), ("v0.2.4", "0.2.4")):
            with patch.dict(os.environ, PEERUNLOCK_BUILD_ID=tag + "@" + revision):
                self.assertEqual(display(), expected)

    def test_clean_checkout_identifier_and_tag_attribution(self):
        repo = self.root / "repo"
        subprocess.run(["git", "init", "-q", repo], check=True)
        os.chdir(repo)
        git = ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
               "-c", "commit.gpgsign=false"]
        Path("Cargo.toml").write_text(f'[workspace.package]\nversion = "{VERSION}"\n')
        subprocess.run([*git, "add", "Cargo.toml"], check=True)
        subprocess.run([*git, "commit", "-q", "-m", "fixture"], check=True)
        revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        system, arch = {"x86_64": ("x86_64-linux", "X64"), "aarch64": ("aarch64-linux", "ARM64"),
                        "arm64": ("aarch64-darwin", "ARM64")}[platform.machine()]
        output = self.root / "github-env"
        step_output = self.root / "step-output"
        step_output.touch()
        os.environ.update(GITHUB_SHA=revision, GITHUB_ENV=str(output), GITHUB_OUTPUT=str(step_output),
                          SYSTEM=system, RUNNER_ARCH=arch)
        # Model even a wrong tag as resolving to HEAD so version checks stand on their own.
        real_git = shutil.which("git")
        fixture_git = self.bin / "git"
        fixture_git.write_text(f'#!{self.shell}\n'
                               f'if [[ "$*" == "rev-parse --verify $GITHUB_REF^{{commit}}" ]]; then echo {revision};\n'
                               'elif [[ "$1" == for-each-ref ]]; then echo "${ANNOTATION:-tag $GITHUB_REF_NAME commit $GITHUB_SHA}";\n'
                               f'else exec "{real_git}" "$@"; fi\n')
        fixture_git.chmod(0o755)
        os.environ.update(PATH=str(self.bin) + os.pathsep + os.environ["PATH"], GITHUB_EVENT_NAME="workflow_dispatch")
        cmd = [self.shell, CI / "source.sh"]
        subprocess.run(cmd, check=True)
        with patch.dict(os.environ, GITHUB_REF_TYPE="branch", GITHUB_REF="refs/heads/main"):
            subprocess.run(cmd, check=True)
        self.assertEqual(output.read_text().splitlines(), ["OFFICIAL_RELEASE=false", f"IDENTIFIER={TAG}",
                                                          "OFFICIAL_RELEASE=false", f"IDENTIFIER={revision[:12]}"])
        for env in (dict(GITHUB_SHA="c" * 40), dict(GITHUB_REF="refs/tags/v0.2.0"),
                    dict(GITHUB_REF_NAME=TAG + "-rc.1"), dict(GITHUB_REF_NAME=TAG + "\nBAD=value")):
            with patch.dict(os.environ, env):
                self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
        event = self.root / "push.json"
        with patch.dict(os.environ, GITHUB_EVENT_NAME="push", GITHUB_EVENT_PATH=str(event)):
            for created, forced, deleted, expected in ((True, False, False, 0), (False, True, False, 1),
                                                      (False, False, True, 1)):
                event.write_text(json.dumps(dict(created=created, forced=forced, deleted=deleted)))
                self.assertEqual(subprocess.run(cmd, capture_output=True).returncode, expected)
        event.write_text(json.dumps(dict(created=True, forced=False, deleted=False)))
        with patch.dict(os.environ, GITHUB_EVENT_NAME="push", GITHUB_EVENT_PATH=str(event),
                        GITHUB_REPOSITORY="peerunlock/peerunlock"):
            self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
            self.assertEqual(step_output.read_text(), "")
            subprocess.run([*git, "update-ref", "refs/remotes/origin/main", revision], check=True)
            subprocess.run(cmd, check=True)
            self.assertEqual(step_output.read_text().splitlines(), ["release-ref=refs/tags/" + TAG])
            self.assertIn("OFFICIAL_RELEASE=true", output.read_text().splitlines())
            for annotation in ("commit", f"tag v0.1.0 commit {revision}", f"tag {TAG} tag {revision}"):
                with self.subTest(annotation=annotation), patch.dict(os.environ, ANNOTATION=annotation):
                    self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
            for wrong in ("v1.2.2", TAG + "-rc.1"):
                with patch.dict(os.environ, GITHUB_REF_NAME=wrong, GITHUB_REF="refs/tags/" + wrong):
                    result = subprocess.run(cmd, capture_output=True, text=True)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn("Tag must match the workspace version", result.stderr)
            self.assertEqual(step_output.read_text().splitlines(), ["release-ref=refs/tags/" + TAG])
        Path("untracked").touch()
        self.assertNotEqual(subprocess.run(cmd).returncode, 0)


if __name__ == "__main__":
    unittest.main()
