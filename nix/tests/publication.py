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
import maintainer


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
        self.workflow = dict(id=433919456, path=".github/workflows/ci.yml")
        self.run = dict(id=41, workflow_id=433919456, event="push", head_branch=release.TAG,
                        path=".github/workflows/ci.yml", head_sha=self.sha, status="completed",
                        conclusion="success", run_attempt=1)
        names = ["linux-x64 / build", "linux-x64 / verify", "linux-arm / build", "linux-arm / verify",
                 "mac / build", "mac / verify", "checksums", "draft"]
        self.jobs = dict(total_count=8, jobs=[dict(name=n, status="completed", conclusion="success") for n in names])
        self.meta = dict(id=71, workflow_run=dict(id=41, head_branch=release.TAG, head_sha=self.sha),
                         expired=False, name="draft-41-1")
        self.runs = [dict(self.run, head_branch="main", id=40), self.run]
        self.artifacts = [self.meta]
        self.origin = "git@github.com:peerunlock/peerunlock.git"
        self.push_url = self.origin
        self.git_writes = []
        Path("Cargo.toml").write_text('[workspace.package]\nversion = "0.1.0"\n')
        Path("docs/releases").mkdir(parents=True)
        Path("docs/releases/v0.1.0.md").write_text("# PeerUnlock v0.1.0\n\n[Guide](../guides/LINUX.md)\n")
        self.enterContext(patch.dict(os.environ, GITHUB_REPOSITORY=release.REPO, GITHUB_REF=release.REF,
                                     GITHUB_EVENT_NAME="push", IDENTIFIER=release.TAG, GITHUB_RUN_ATTEMPT="1",
                                     CHECKSUM_ATTEMPT="1", ARCHIVE_IDS="11,12,13,14,15", SUMS_ID="16",
                                     SUMS_DIGEST=release.sha256(sums), GITHUB_SHA=self.sha, GITHUB_RUN_ID="41",
                                     RUNNER_TEMP=temp.name))
        self.enterContext(patch.object(release, "git", side_effect=self.git))
        self.enterContext(patch.object(maintainer, "git", side_effect=self.git))
        self.enterContext(patch.object(release, "gh", side_effect=self.gh))

    def git(self, *args):
        if args == ("tag", "-a", release.TAG, self.sha, "-m", "PeerUnlock " + release.TAG):
            self.assertFalse(self.local_tag)
            self.local_tag = release.TAG
            self.git_writes.append("tag")
            return ""
        if args == ("push", "--no-follow-tags", "origin", self.tag_object + ":" + release.REF):
            self.assertEqual(self.local_tag, release.TAG)
            self.assertFalse(self.remote_tag)
            self.remote_tag = self.tag_object
            self.git_writes.append("push")
            return ""
        if args == ("fetch", "--no-tags", "origin", release.REF + ":" + release.REF):
            self.assertFalse(self.local_tag)
            self.local_tag = release.TAG
            return ""
        return {("rev-parse", "--show-prefix"): "", ("remote", "get-url", "--all", "origin"): self.origin,
                ("remote", "get-url", "--push", "--all", "origin"): self.push_url,
                ("fetch", "--no-tags", "origin", "refs/heads/main"): "",
                ("merge-base", "--is-ancestor", self.sha, "FETCH_HEAD"): "",
                ("status", "--porcelain"): "", ("tag", "--list", release.TAG): self.local_tag, ("rev-parse", "--verify", "HEAD"): self.sha,
                ("rev-parse", "--verify", release.REF + "^{tag}"): self.tag_object,
                ("rev-parse", "--verify", self.tag_object + "^{commit}"): self.sha,
                ("rev-parse", "--verify", release.REF + "^{commit}"): self.sha,
                ("rev-parse", "--verify", release.REF): self.tag_object}[args]

    def gh(self, endpoint, *args):
        path = endpoint.removeprefix("repos/" + release.REPO + "/")
        if endpoint == "repos/" + release.REPO:
            data = dict(permissions=dict(push=True))
        elif path == "git/matching-refs/tags/v0.1.0":
            data = [dict(ref=release.REF, object=dict(type="tag", sha=self.remote_tag))] if self.remote_tag else []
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
            self.assertEqual(args, ("-X", "POST", "-H", "Content-Type: application/octet-stream",
                                    "-H", f"Content-Length: {file.stat().st_size}", "--input", str(file)))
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
        elif path == "actions/workflows/ci.yml":
            self.assertEqual(args, ())
            data = self.workflow
        elif path == f"actions/workflows/433919456/runs?event=push&head_sha={self.sha}&per_page=100":
            self.assertEqual(args, ("--paginate", "--slurp"))
            data = [dict(total_count=len(self.runs), workflow_runs=self.runs)]
        elif path == f"actions/runs/41/artifacts?name=draft-41-{self.run['run_attempt']}&per_page=100":
            self.assertEqual(args, ("--paginate", "--slurp"))
            data = [dict(total_count=len(self.artifacts), artifacts=self.artifacts)]
        elif path == f"actions/runs/41/attempts/{self.run['run_attempt']}/jobs?per_page=100":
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

    def test_workflow_identity_and_tag_suffix(self):
        self.stage()
        path = self.workflow["path"]
        for suffix in ("@v0.1.0", "@refs/tags/v0.1.0"):
            with self.subTest(suffix=suffix), patch.dict(self.run, path=path + suffix), redirect_stdout(io.StringIO()):
                release.inspect_or_publish(71, False)
        for obj, updates in [(self.run, {"workflow_id": 42}), (self.workflow, {"id": 42}),
                             (self.workflow, {"path": ".github/workflows/other.yml"}),
                             (self.run, {"path": ".github/workflows/native.yml@v0.1.0"}),
                             (self.run, {"path": path + "@main"}), (self.run, {"path": path + "@refs/heads/v0.1.0"}),
                             (self.run, {"path": path + "@refs/tags/v0.1.0-rc1"})]:
            with self.subTest(updates=updates), patch.dict(obj, updates), self.assertRaisesRegex(ValueError, "workflow"):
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

    def app(self, *answers):
        output = io.StringIO()
        with redirect_stdout(output), patch("builtins.input", side_effect=answers) as prompt:
            maintainer.main()
        self.assertEqual(prompt.call_count, len(answers))
        return output.getvalue()

    def public_download(self, args, *, check):
        self.assertTrue(check)
        self.assertFalse(self.draft["draft"])
        file = args[-2]
        self.assertEqual(args, ["curl", "--disable", "--fail", "--silent", "--show-error", "--location",
                                "--proto", "=https", "--proto-redir", "=https", "--output", file,
                                f"https://github.com/{release.REPO}/releases/download/{release.TAG}/{file.name}"])
        file.write_bytes((self.directory / file.name).read_bytes())

    def test_app_decline_tag_then_resume_pending_ci(self):
        self.remote_tag = self.local_tag = ""
        self.runs = []
        self.assertIn("declined", self.app(""))
        self.assertEqual(self.git_writes, [])
        self.assertIn("Waiting", self.app(f"tag {release.TAG} {self.sha}"))
        self.assertIn("Waiting", self.app())
        self.runs = [dict(self.run, status="in_progress", conclusion=None)]
        self.assertIn("in_progress", self.app())
        self.assertEqual(self.git_writes, ["tag", "push"])
        self.assertFalse(self.writes)

    def test_app_unofficial_push_or_existing_local_tag(self):
        self.remote_tag = ""
        with self.assertRaisesRegex(ValueError, "tag already exists"):
            self.app()
        self.push_url += "\nhttps://github.com/example/fork"
        with self.assertRaisesRegex(ValueError, "origin"):
            self.app()
        self.assertFalse(self.git_writes)

    def test_app_decline_publish_then_verify_public_on_repeat(self):
        self.stage()
        self.local_tag = ""
        self.assertIn("declined", self.app("no"))
        with patch.object(maintainer.subprocess, "run", side_effect=self.public_download) as curl:
            self.assertIn("Verified the public", self.app("publish v0.1.0"))
            self.assertEqual(curl.call_count, 6)
            self.assertIn("already published", self.app())
            self.assertEqual(curl.call_count, 12)
            (self.directory / release.NAMES[0]).write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "manifest"):
                self.app()
        self.assertEqual(self.writes.count("publish"), 1)
        self.assertFalse(self.git_writes)

    def test_app_ambiguous_runs_drafts_receipts_and_failed_ci(self):
        self.stage()
        with patch.object(release, "release_ids", return_value=[31, 32]), self.assertRaisesRegex(ValueError, "ambiguous"):
            self.app()
        self.runs.append(dict(self.run, id=42))
        with self.assertRaisesRegex(ValueError, "ambiguous CI"):
            self.app()
        self.runs.pop()
        with patch.dict(self.run, conclusion="failure"), self.assertRaisesRegex(ValueError, "qualification.*failure"):
            self.app()
        for artifacts in ([], [dict(self.meta, name="draft-41-2")], [dict(self.meta, expired=True)],
                          [self.meta, dict(self.meta, id=72)]):
            self.artifacts = artifacts
            with self.subTest(artifacts=artifacts), self.assertRaisesRegex(ValueError, "exactly one unexpired"):
                self.app()
        self.assertTrue(self.draft["draft"])
        self.assertNotIn("publish", self.writes)

    def test_app_changed_selection_during_confirmation(self):
        self.stage()

        def confirm(_):
            self.artifacts = [dict(self.meta, id=72)]
            return "publish v0.1.0"

        with redirect_stdout(io.StringIO()), patch("builtins.input", side_effect=confirm):
            with self.assertRaisesRegex(ValueError, "receipt changed"):
                maintainer.main()
        self.assertTrue(self.draft["draft"])

    def test_app_changed_source_during_tag_confirmation(self):
        self.remote_tag = self.local_tag = ""

        def confirm(_):
            Path("Cargo.toml").write_text('[workspace.package]\nversion = "0.2.0"\n')
            return f"tag {release.TAG} {self.sha}"

        with redirect_stdout(io.StringIO()), patch("builtins.input", side_effect=confirm):
            with self.assertRaisesRegex(ValueError, "workspace version"):
                maintainer.main()
        self.assertFalse(self.git_writes)

    def test_app_retry_download_after_publication(self):
        self.stage()
        with patch.object(maintainer.subprocess, "run", side_effect=OSError("download interrupted")):
            with self.assertRaisesRegex(OSError, "download interrupted"):
                self.app("publish v0.1.0")
        self.assertFalse(self.draft["draft"])
        with patch.object(maintainer.subprocess, "run", side_effect=self.public_download):
            self.assertIn("Verified the public", self.app())
        self.assertEqual(self.writes.count("publish"), 1)

    def test_app_inspects_successful_rerun(self):
        with patch.dict(os.environ, GITHUB_RUN_ATTEMPT="2", CHECKSUM_ATTEMPT="2"):
            self.stage()
        self.run["run_attempt"] = 2
        self.meta["name"] = "draft-41-2"
        self.assertIn("run 41, attempt 2", self.app(""))
        self.assertTrue(self.draft["draft"])


if __name__ == "__main__":
    unittest.main()
