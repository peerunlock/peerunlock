"""Exercise draft staging and explicit publication with an in-memory GitHub API."""
import copy
from contextlib import redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, os.environ.get("CI_TOOLS", str(Path(__file__).resolve().parents[2] / "tools/ci")))
import release


class PublicationTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(temp.name)
        self.directory = Path("release")
        self.directory.mkdir()
        for name in release.NAMES:
            (self.directory / name).write_bytes(name.encode())
        sums = self.directory / "SHA256SUMS"
        sums.write_text("".join(f"{release.sha256(self.directory / n)}  {n}\n" for n in release.NAMES))
        self.sha = "a" * 40
        self.tag_object = "b" * 40
        self.remote_tag = self.tag_object
        self.local_tag = release.TAG
        self.draft = None
        self.writes = []
        self.run = dict(event="push", head_branch=release.TAG, path=".github/workflows/ci.yml",
                        head_sha=self.sha, status="completed", conclusion="success", run_attempt=1)
        names = ["linux-x64 / build", "linux-x64 / verify", "linux-arm / build", "linux-arm / verify",
                 "mac / build", "mac / verify", "checksums", "draft"]
        self.jobs = dict(total_count=8, jobs=[dict(name=n, status="completed", conclusion="success") for n in names])
        self.meta = dict(id=71, workflow_run=dict(id=41, head_sha=self.sha), expired=False, name="draft-41-1")
        Path("Cargo.toml").write_text('[workspace.package]\nversion = "0.1.0"\n')
        Path("docs/releases").mkdir(parents=True)
        Path("docs/releases/v0.1.0.md").write_text("# PeerUnlock v0.1.0\n\n[Guide](../guides/LINUX.md)\n")
        self.enterContext(patch.dict(os.environ, GITHUB_REPOSITORY=release.REPO, GITHUB_REF=release.REF,
                                     GITHUB_EVENT_NAME="push", IDENTIFIER=release.TAG, GITHUB_RUN_ATTEMPT="1",
                                     CHECKSUM_ATTEMPT="1", ARCHIVE_IDS="11,12,13,14,15", SUMS_ID="16",
                                     SUMS_DIGEST=release.sha256(sums), GITHUB_SHA=self.sha, GITHUB_RUN_ID="41",
                                     RUNNER_TEMP=temp.name))
        self.enterContext(patch.object(release, "git", side_effect=self.git))
        self.enterContext(patch.object(release, "gh", side_effect=self.gh))

    def git(self, *args):
        return {("status", "--porcelain"): "", ("tag", "--list", release.TAG): self.local_tag, ("rev-parse", "--verify", "HEAD"): self.sha,
                ("rev-parse", "--verify", release.REF + "^{commit}"): self.sha,
                ("rev-parse", "--verify", release.REF): self.tag_object}[args]

    def gh(self, endpoint, *args):
        path = endpoint.removeprefix("repos/" + release.REPO + "/")
        if path == "git/matching-refs/tags/v0.1.0":
            data = [dict(ref=release.REF)] if self.remote_tag else []
        elif path == "git/ref/tags/v0.1.0":
            data = dict(ref=release.REF, object=dict(sha=self.remote_tag))
        elif path.startswith("releases?"):
            self.assertEqual(args, ("--paginate", "--slurp"))
            data = [[], [self.draft] if self.draft else []]
        elif path == "releases":
            self.assertEqual(args[:2], ("-X", "POST"))
            self.assertIn("draft=true", args)
            self.assertIn("prerelease=false", args)
            self.assertIn("target_commitish=" + self.sha, args)
            self.assertIn("body=[Guide](https://github.com/peerunlock/peerunlock/blob/v0.1.0/docs/guides/LINUX.md)", args)
            self.assertIsNone(self.draft)
            self.writes.append("create draft")
            self.draft = dict(release.notes(), id=31, assets=[], html_url="example")
            data = self.draft
        elif path.startswith("https://uploads.github.com/repos/" + release.REPO + "/releases/31/assets?name="):
            name = path.split("?name=")[1]
            file = Path(args[args.index("--input") + 1])
            self.assertEqual(name, file.name)
            self.assertIn(f"Content-Length: {file.stat().st_size}", args)
            self.assertTrue(self.draft["draft"])
            data = dict(id=1000 + len(self.writes), name=name, state="uploaded", digest="sha256:" + release.sha256(file))
            self.writes.append(name)
            self.draft["assets"].append(data)
        elif path == "releases/31":
            if args:
                self.assertEqual(args, ("-X", "PATCH", "-F", "draft=false", "-F", "prerelease=false",
                                        "-f", "make_latest=true"))
                self.writes.append("publish")
                self.draft["draft"] = False
            data = self.draft
        elif path == "releases/latest":
            self.assertFalse(self.draft["draft"])
            data = self.draft
        elif path == "actions/artifacts/71":
            data = self.meta
        elif path == "actions/runs/41":
            data = self.run
        elif path.startswith("actions/runs/41/attempts/") and path.endswith("/jobs?per_page=100"):
            data = self.jobs
        elif path == "actions/artifacts/71/zip":
            return self.zipped
        else:
            self.fail(f"unexpected API operation {path} {args}")
        return json.dumps(data).encode()

    def stage(self):
        release.stage()
        self.assertEqual(self.writes, ["create draft", *release.NAMES, "SHA256SUMS"])
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as output:
            output.write("draft.json")
        self.zipped = buf.getvalue()
        self.meta["digest"] = "sha256:" + hashlib.sha256(self.zipped).hexdigest()

    def test_preflight_requires_unused_tag(self):
        with redirect_stdout(io.StringIO()):
            self.local_tag = ""
            with self.assertRaisesRegex(ValueError, "already exists"):
                release.preflight()
            self.remote_tag = ""
            self.local_tag = release.TAG
            with self.assertRaisesRegex(ValueError, "already exists"):
                release.preflight()
            self.local_tag = ""
            release.preflight()
        self.assertEqual(self.writes, [])

    def test_stage_inspect_then_publish(self):
        self.stage()
        with redirect_stdout(io.StringIO()):
            release.inspect_or_publish(71, False)
            self.assertTrue(self.draft["draft"])
            release.inspect_or_publish(71, True)
        self.assertEqual(self.writes[-1], "publish")
        with self.assertRaises(ValueError):
            release.inspect_or_publish(71, True)
        self.assertEqual(self.writes.count("publish"), 1)

    def test_refuse_stale_or_failed_run_and_receipt(self):
        self.stage()
        for obj, updates in [(self.run, {"conclusion": "failure"}), (self.run, {"status": "in_progress"}),
                             (self.run, {"event": "pull_request"}), (self.run, {"run_attempt": 2}),
                             (self.run, {"head_sha": "c" * 40}), (self.run, {"head_branch": "main"}),
                             (self.meta, {"id": 72}), (self.meta, {"expired": True}), (self.meta, {"digest": "wrong"})]:
            with self.subTest(updates=updates), patch.dict(obj, updates), self.assertRaises(ValueError):
                release.inspect_or_publish(71, True)
        with patch.dict(self.jobs["jobs"][1], conclusion="skipped"), self.assertRaisesRegex(ValueError, "incomplete"):
            release.inspect_or_publish(71, True)
        self.remote_tag = self.sha
        with self.assertRaisesRegex(ValueError, "remote tag"):
            release.inspect_or_publish(71, True)
        self.assertTrue(self.draft["draft"])
        self.assertNotIn("publish", self.writes)

    def test_refuse_unexpected_draft_or_assets(self):
        self.stage()
        original = copy.deepcopy(self.draft["assets"])
        first, *others = original
        for assets in (others, original + [first], [dict(first, id=777), *others],
                       [dict(first, state="starter"), *others], [dict(first, digest="wrong"), *others]):
            with patch.dict(self.draft, assets=assets), self.assertRaisesRegex(ValueError, "unexpected asset"):
                release.inspect_or_publish(71, True)
        for update in (dict(draft=False), dict(id=32), dict(body="changed"), dict(prerelease=True)):
            with patch.dict(self.draft, update), self.assertRaises(ValueError):
                release.inspect_or_publish(71, True)
        for public in (False, True):
            with patch.dict(self.draft, draft=not public), self.assertRaisesRegex(ValueError, "already exists"):
                release.stage()
        self.assertEqual(len(self.writes), 7)

    def test_interrupt_keeps_incomplete_draft_private(self):
        gh = self.gh

        def interrupt(path, *args):
            if len(self.writes) == 2 and path.startswith("https://uploads."):
                raise OSError("interrupted")
            return gh(path, *args)

        with patch.object(release, "gh", side_effect=interrupt), self.assertRaises(OSError):
            release.stage()
        self.assertTrue(self.draft["draft"])
        self.assertFalse(Path("draft.json").exists())
        with self.assertRaisesRegex(ValueError, "already exists"):
            release.stage()

    def test_reject_handoff_before_writing(self):
        for changes in [dict(GITHUB_EVENT_NAME="workflow_dispatch"), dict(GITHUB_REF="refs/heads/main"),
                        dict(IDENTIFIER="v0.2.0"), dict(CHECKSUM_ATTEMPT="2"), dict(SUMS_ID="15"),
                        dict(ARCHIVE_IDS="11,12"), dict(ARCHIVE_IDS="11,12,../13,14,15"),
                        dict(GITHUB_SHA="c" * 40), dict(SUMS_DIGEST="0" * 64)]:
            with self.subTest(changes=changes), patch.dict(os.environ, changes), self.assertRaises(ValueError):
                release.stage()
        Path("Cargo.toml").write_text('[workspace.package]\nversion = "0.2.0"\n')
        with self.assertRaisesRegex(ValueError, "workspace version"):
            release.stage()
        self.assertEqual(self.writes, [])

    def test_reject_incomplete_corrupt_or_unsorted_download(self):
        file = self.directory / release.NAMES[0]
        original = file.read_bytes()
        file.unlink()
        with self.assertRaisesRegex(ValueError, "download set"):
            release.stage()
        file.write_bytes(b"corrupt")
        with self.assertRaisesRegex(ValueError, "manifest"):
            release.stage()
        file.write_bytes(original)
        sums = self.directory / "SHA256SUMS"
        sums.write_text("".join(reversed(sums.read_text().splitlines(keepends=True))))
        with patch.dict(os.environ, SUMS_DIGEST=release.sha256(sums)), self.assertRaisesRegex(ValueError, "manifest"):
            release.stage()
        self.assertEqual(self.writes, [])


if __name__ == "__main__":
    unittest.main()
