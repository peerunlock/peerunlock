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
        self.sha = "a" * 40
        self.tag_object = "b" * 40
        self.remote_tag = self.tag_object
        self.release_id = 31
        self.draft = None
        self.writes = []
        self.workflow = dict(id=433919456, path=".github/workflows/ci.yml")
        self.run = dict(id=41, workflow_id=433919456, event="push",
                        path=".github/workflows/ci.yml", head_sha=self.sha, status="in_progress",
                        conclusion=None, run_attempt=1)
        names = ["linux-x64 / build", "linux-x64 / verify", "linux-arm / build", "linux-arm / verify",
                 "mac / build", "mac / verify", "checksums"]
        self.jobs = dict(total_count=8, jobs=[dict(name=n, status="completed", conclusion="success") for n in names])
        self.jobs["jobs"].append(dict(name="publish", status="in_progress", conclusion=None))
        self.origin = "git@github.com:peerunlock/peerunlock.git"
        self.push_url = self.origin
        self.git_writes = []
        self.enterContext(patch.dict(os.environ, GITHUB_REPOSITORY=release.REPO,
                                     GITHUB_EVENT_NAME="push", OFFICIAL_RELEASE="true", GITHUB_RUN_ATTEMPT="1",
                                     CHECKSUM_ATTEMPT="1", ARCHIVE_IDS="11,12,13,14,15,16", SUMS_ID="17", RECEIPT_ID="71",
                                     RECEIPT_UPLOAD_OUTCOME="success", RECEIPT_ARTIFACT_SHA256="d" * 64,
                                     GITHUB_STEP_SUMMARY=str(Path(temp.name) / "summary"),
                                     GITHUB_SHA=self.sha, GITHUB_RUN_ID="41",
                                     RUNNER_TEMP=temp.name))
        self.enterContext(patch.object(release, "git", side_effect=self.git))
        self.enterContext(patch.object(maintainer, "git", side_effect=self.git))
        self.enterContext(patch.object(release, "gh", side_effect=self.gh))

        self.previous_releases = []
        Path("docs/releases").mkdir(parents=True)
        Path("mobile").mkdir()
        self.configure_version("0.1.2")

    def configure_version(self, version):
        self.tag = "v" + version
        self.ref = "refs/tags/" + self.tag
        self.names = release.archive_names(self.tag)
        self.local_tag = self.tag
        self.run["head_branch"] = self.tag
        Path("Cargo.toml").write_text(f'[workspace.package]\nversion = "{version}"\n')
        Path("mobile/Cargo.toml").write_text(f'[package]\nversion = "{version}"\n')
        Path(f"docs/releases/{self.tag}.md").write_text(f"# PeerUnlock {self.tag}\n\n[Guide](../guides/LINUX.md)\n")
        for name in self.names:
            (self.directory / name).write_bytes(name.encode())
        sums = self.directory / "SHA256SUMS"
        sums.write_text("".join(f"{release.sha256(self.directory / n)}  {n}\n" for n in self.names))
        os.environ.update(GITHUB_REF=self.ref, IDENTIFIER=self.tag, SUMS_DIGEST=release.sha256(sums))

    def git(self, *args):
        if args == ("tag", "-a", self.tag, self.sha, "-m", "PeerUnlock " + self.tag):
            self.assertFalse(self.local_tag)
            self.local_tag = self.tag
            self.git_writes.append("tag")
            return ""
        if args == ("push", "--no-follow-tags", "origin", self.tag_object + ":" + self.ref):
            self.assertEqual(self.local_tag, self.tag)
            self.assertFalse(self.remote_tag)
            self.remote_tag = self.tag_object
            self.git_writes.append("push")
            return ""
        return {("rev-parse", "--show-prefix"): "", ("remote", "get-url", "--all", "origin"): self.origin,
                ("remote", "get-url", "--push", "--all", "origin"): self.push_url,
                ("fetch", "--no-tags", "origin", "refs/heads/main"): "",
                ("merge-base", "--is-ancestor", self.sha, "FETCH_HEAD"): "",
                ("status", "--porcelain", "--untracked-files=all"): "", ("ls-remote", "--refs", "origin", self.ref): self.remote_tag, ("tag", "--list", self.tag): self.local_tag, ("rev-parse", "--verify", "HEAD"): self.sha,
                ("rev-parse", "--verify", self.ref + "^{tag}"): self.tag_object,
                ("rev-parse", "--verify", self.tag_object + "^{commit}"): self.sha,
                ("rev-parse", "--verify", self.ref + "^{commit}"): self.sha,
                ("rev-parse", "--verify", self.ref): self.tag_object}[args]

    def gh(self, endpoint, *args):
        path = endpoint.removeprefix("repos/" + release.REPO + "/")
        if path == "git/ref/tags/" + self.tag:
            data = dict(ref=self.ref, object=dict(type="tag", sha=self.remote_tag))
        elif path.startswith("releases?"):
            self.assertEqual(args, ("--paginate", "--slurp"))
            data = [self.previous_releases, [self.draft] if self.draft else []]
        elif path == "releases":
            self.assertEqual(args[:2], ("-X", "POST"))
            self.assertIn("draft=true", args)
            self.assertIn("prerelease=false", args)
            self.assertIn("target_commitish=" + self.sha, args)
            self.assertIn("tag_name=" + self.tag, args)
            self.assertIn(f"body=[Guide](https://github.com/peerunlock/peerunlock/blob/{self.tag}/docs/guides/LINUX.md)", args)
            self.assertIsNone(self.draft)
            self.writes.append("create draft")
            self.draft = dict(release.notes(self.tag), id=self.release_id, assets=[], html_url="example")
            data = self.draft
        elif path.startswith("https://uploads.github.com/repos/" + release.REPO + f"/releases/{self.release_id}/assets?name="):
            name = path.split("?name=")[1]
            file = Path(args[args.index("--input") + 1])
            self.assertEqual(name, file.name)
            self.assertEqual(args, ("-X", "POST", "-H", "Content-Type: application/octet-stream",
                                    "-H", f"Content-Length: {file.stat().st_size}", "--input", str(file)))
            self.assertTrue(self.draft["draft"])
            data = dict(id=1000 + len(self.writes), name=name, state="uploaded", digest="sha256:" + release.sha256(file))
            self.writes.append(name)
            self.draft["assets"].append(data)
        elif path == f"releases/{self.release_id}":
            if args:
                self.assertEqual(args, ("-X", "PATCH", "-F", "draft=false", "-F", "prerelease=false",
                                        "-f", "make_latest=true"))
                self.writes.append("publish")
                self.draft["draft"] = False
            data = self.draft
        elif path == "releases/latest":
            self.assertFalse(self.draft["draft"])
            data = self.draft
        elif path == "actions/runs/41":
            data = self.run
        elif path == "actions/workflows/ci.yml":
            self.assertEqual(args, ())
            data = self.workflow
        elif path == f"actions/runs/41/attempts/{self.run['run_attempt']}/jobs?per_page=100":
            data = self.jobs
        else:
            self.fail(f"unexpected API operation {path} {args}")
        return json.dumps(data).encode()

    def stage(self):
        digest = release.stage()
        self.assertEqual(digest, hashlib.sha256(Path("draft.json").read_bytes()).hexdigest())
        os.environ["DRAFT_JSON_SHA256"] = digest
        self.assertEqual(self.writes, ["create draft", *self.names, "SHA256SUMS"])
        self.assertEqual(release.read_receipt()["actions_artifact_ids"], [11, 12, 13, 14, 15, 16, 17])

    def test_stage_then_publish(self):
        self.stage()
        self.assertTrue(self.draft["draft"])
        release.publish()
        summary = Path("summary").read_text()
        for value in (os.environ["DRAFT_JSON_SHA256"], "71", os.environ["RECEIPT_ARTIFACT_SHA256"]):
            self.assertIn(f"`{value}`", summary)
        with self.assertRaises(ValueError):
            release.publish()
        self.assertEqual(self.writes.count("publish"), 1)
        with patch.object(release.subprocess, "run", side_effect=self.public_download) as curl:
            release.verify_downloads()
            self.assertEqual(curl.call_count, 7)

    def test_next_workspace_release(self):
        self.stage()
        release.publish()
        prior_tag = self.tag
        self.previous_releases.append(self.draft)
        self.draft = None
        self.writes.clear()
        for file in self.directory.iterdir():
            file.unlink()
        self.release_id += 1
        self.sha = "c" * 40
        self.run["head_sha"] = os.environ["GITHUB_SHA"] = self.sha
        self.tag_object = "d" * 40
        self.configure_version("0.1.3")
        with patch.dict(os.environ, GITHUB_REF="refs/tags/" + prior_tag, IDENTIFIER=prior_tag):
            with self.assertRaisesRegex(ValueError, "release tag push"):
                release.stage()
        self.remote_tag = self.local_tag = ""
        self.app(f"release {self.tag} {self.sha}")
        self.stage()
        release.publish()
        with patch.object(release.subprocess, "run", side_effect=self.public_download):
            release.verify_downloads()
        self.assertNotEqual(self.draft["id"], self.previous_releases[0]["id"])
        self.assertEqual(self.draft["tag_name"], "v0.1.3")
        self.assertEqual(self.previous_releases[0]["tag_name"], prior_tag)

    def test_only_regular_workspace_versions_can_publish(self):
        for version in ("0.1.1-rc.1", "0.1.1+build", "01.1.1", "0.1.1/other"):
            Path("Cargo.toml").write_text(f'[workspace.package]\nversion = "{version}"\n')
            with self.subTest(version=version), self.assertRaisesRegex(ValueError, "workspace version"):
                release.stage()
        self.assertFalse(self.writes)

    def test_wrong_latest_pointer_fails_after_promotion(self):
        self.stage()

        def wrong_latest(path, *args):
            if path.endswith("/releases/latest"):
                return b'{"id": 32}'
            return self.gh(path, *args)

        with patch.object(release, "gh", side_effect=wrong_latest), self.assertRaisesRegex(ValueError, "not latest"):
            release.publish()
        self.assertFalse(self.draft["draft"])
        self.assertFalse(self.draft["prerelease"])
        self.assertEqual(self.writes.count("publish"), 1)

    def test_refuse_stale_incomplete_failed_or_mismatched_qualification(self):
        self.stage()
        for updates in [dict(conclusion="failure"), dict(status="completed"), dict(event="pull_request"),
                        dict(run_attempt=2), dict(head_sha="c" * 40), dict(head_branch="main"), dict(id=42)]:
            with self.subTest(updates=updates), patch.dict(self.run, updates), self.assertRaises(ValueError):
                release.publish()
        for conclusion in ("skipped", "failure", "cancelled"):
            with patch.dict(self.jobs["jobs"][1], conclusion=conclusion), self.assertRaisesRegex(ValueError, "incomplete"):
                release.publish()
        with patch.dict(self.jobs, jobs=self.jobs["jobs"][:-2]), self.assertRaisesRegex(ValueError, "incomplete"):
            release.publish()
        for changes in [dict(actions_artifact_ids=[0]), dict(run=42), dict(attempt=2), dict(revision="other")]:
            receipt = dict(release.read_receipt(), **changes)
            with patch.object(release, "staged_receipt", return_value=receipt), self.assertRaisesRegex(ValueError, "provenance"):
                release.publish()
        self.remote_tag = self.sha
        with self.assertRaisesRegex(ValueError, "remote tag"):
            release.publish()
        self.assertTrue(self.draft["draft"])

    def test_receipt_upload_must_succeed_and_supply_recovery_outputs(self):
        self.stage()
        for changes in [dict(RECEIPT_UPLOAD_OUTCOME="failure"), dict(RECEIPT_UPLOAD_OUTCOME="skipped"),
                        dict(RECEIPT_ID=""), dict(RECEIPT_ID="0"), dict(RECEIPT_ARTIFACT_SHA256=""),
                        dict(RECEIPT_ARTIFACT_SHA256="z" * 64)]:
            with self.subTest(changes=changes), patch.dict(os.environ, changes), self.assertRaises(ValueError):
                release.publish()
        self.assertTrue(self.draft["draft"])
        self.assertNotIn("publish", self.writes)

    def test_local_receipt_must_match_staged_bytes(self):
        self.stage()
        path = Path("draft.json")
        path.write_bytes(path.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "draft.json digest mismatch"):
            release.publish()
        self.assertTrue(self.draft["draft"])
        self.assertNotIn("publish", self.writes)

    def test_workflow_identity_and_tag_suffix(self):
        self.stage()
        path = self.workflow["path"]
        for suffix in ("@" + self.tag, "@" + self.ref):
            with self.subTest(suffix=suffix), patch.dict(self.run, path=path + suffix), redirect_stdout(io.StringIO()):
                release.check_qualification(self.tag, self.sha)
        for obj, updates in [(self.run, {"workflow_id": 42}), (self.workflow, {"id": 42}),
                             (self.workflow, {"path": ".github/workflows/other.yml"}),
                             (self.run, {"path": ".github/workflows/native.yml@" + self.tag}),
                             (self.run, {"path": path + "@main"}), (self.run, {"path": path + "@refs/heads/" + self.tag}),
                             (self.run, {"path": path + "@" + self.ref + "-rc1"})]:
            with self.subTest(updates=updates), patch.dict(obj, updates), self.assertRaisesRegex(ValueError, "workflow"):
                release.publish()
        self.assertTrue(self.draft["draft"])
        self.assertNotIn("publish", self.writes)

    def test_refuse_unexpected_draft_or_assets(self):
        self.stage()
        original = copy.deepcopy(self.draft["assets"])
        first, *others = original
        for assets in (others, original + [first], [dict(first, id=777), *others],
                       [dict(first, state="starter"), *others], [dict(first, digest="wrong"), *others]):
            with patch.dict(self.draft, assets=assets), self.assertRaisesRegex(ValueError, "unexpected asset"):
                release.publish()
        for update in (dict(draft=False), dict(id=32), dict(body="changed"), dict(prerelease=True)):
            with patch.dict(self.draft, update), self.assertRaises(ValueError):
                release.publish()
        for public in (False, True):
            with patch.dict(self.draft, draft=not public), self.assertRaisesRegex(ValueError, "already exists"):
                release.stage()
        self.assertEqual(len(self.writes), 8)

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
        for changes in [dict(GITHUB_EVENT_NAME="workflow_dispatch"), dict(GITHUB_EVENT_NAME="pull_request"),
                        dict(OFFICIAL_RELEASE="false"), dict(GITHUB_REPOSITORY="example/fork"), dict(GITHUB_REF="refs/heads/main"),
                        dict(IDENTIFIER="v0.2.0"), dict(CHECKSUM_ATTEMPT="2"), dict(SUMS_ID="15"),
                        dict(ARCHIVE_IDS="11,12"), dict(ARCHIVE_IDS="11,12,../13,14,15"),
                        dict(GITHUB_SHA="c" * 40), dict(SUMS_DIGEST="0" * 64)]:
            with self.subTest(changes=changes), patch.dict(os.environ, changes), self.assertRaises(ValueError):
                release.stage()
        Path("Cargo.toml").write_text('[workspace.package]\nversion = "0.2.0"\n')
        with self.assertRaisesRegex(ValueError, "mobile library must match"):
            release.stage()
        Path("mobile/Cargo.toml").write_text('[package]\nversion = "0.2.0"\n')
        with self.assertRaisesRegex(ValueError, "release tag push"):
            release.stage()
        self.assertEqual(self.writes, [])

    def test_reject_incomplete_corrupt_or_unsorted_download(self):
        file = self.directory / self.names[0]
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
                                f"https://github.com/{release.REPO}/releases/download/{self.tag}/{file.name}"])
        file.write_bytes((self.directory / file.name).read_bytes())

    def test_app_ssh_confirmation_and_existing_tags(self):
        self.remote_tag = self.local_tag = ""
        with patch.object(release, "gh", side_effect=AssertionError("local API access")):
            self.assertIn("declined", self.app(""))
            self.assertEqual(self.git_writes, [])
            output = self.app(f"release {self.tag} {self.sha}")
            self.assertIn("/actions/workflows/ci.yml", output)
            self.assertIn("/releases/tag/" + self.tag, output)
            with self.assertRaisesRegex(ValueError, "tag already exists"):
                self.app()
            self.local_tag = ""
            with self.assertRaisesRegex(ValueError, "tag already exists"):
                self.app()
        self.assertEqual(self.git_writes, ["tag", "push"])

    def test_app_unofficial_push_or_existing_local_tag(self):
        self.remote_tag = ""
        with self.assertRaisesRegex(ValueError, "tag already exists"):
            self.app()
        self.push_url += "\nhttps://github.com/example/fork"
        with self.assertRaisesRegex(ValueError, "origin"):
            self.app()
        self.assertFalse(self.git_writes)

    def test_app_changed_source_during_tag_confirmation(self):
        self.remote_tag = self.local_tag = ""

        def confirm(_):
            Path("Cargo.toml").write_text('[workspace.package]\nversion = "0.2.0"\n')
            return f"release {self.tag} {self.sha}"

        with redirect_stdout(io.StringIO()), patch("builtins.input", side_effect=confirm):
            with self.assertRaisesRegex(ValueError, "workspace version"):
                maintainer.main()
        self.assertFalse(self.git_writes)

    def test_lost_patch_response_and_public_download_failure(self):
        self.stage()

        def lost_response(path, *args):
            result = self.gh(path, *args)
            if "PATCH" in args:
                raise OSError("publication response lost")
            return result

        with patch.object(release, "gh", side_effect=lost_response), self.assertRaises(OSError):
            release.publish()
        self.assertFalse(self.draft["draft"])
        with self.assertRaisesRegex(ValueError, "already exists"):
            release.stage()
        with patch.object(release.subprocess, "run", side_effect=OSError("download interrupted")), self.assertRaises(OSError):
            release.verify_downloads()
        (self.directory / self.names[0]).write_bytes(b"changed")
        with patch.object(release.subprocess, "run", side_effect=self.public_download), self.assertRaisesRegex(ValueError, "manifest"):
            release.verify_downloads()
        self.assertEqual(self.writes.count("publish"), 1)
        self.assertFalse(self.draft["draft"])

    def test_only_new_upstream_tag_push_can_run_write_job(self):
        workflows = Path(os.environ.get("WORKFLOWS", Path(__file__).resolve().parents[2] / ".github/workflows"))
        native = (workflows / "native.yml").read_text()
        ci = (workflows / "ci.yml").read_text()
        readonly, publication = ci.split("  publish:\n")
        for workflow in (readonly, native):
            self.assertIn("permissions:\n  contents: read", workflow)
            self.assertNotIn(": write", workflow)
        self.assertIn("release-ref: ${{ steps.source.outputs.release-ref }}", readonly)
        self.assertIn("- id: source\n        run: bash tools/ci/source.sh", readonly)
        self.assertIn("needs: checksums", publication)
        self.assertIn("if: github.repository == 'peerunlock/peerunlock' && github.event_name == 'push' && "
                      "github.ref_type == 'tag' && github.ref == needs.checksums.outputs.release-ref && "
                      "github.event.created && !github.event.deleted && "
                      "!github.event.forced\n", publication)
        self.assertEqual(publication.count(": write"), 1)
        self.assertIn("contents: write", publication)
        self.assertIn("persist-credentials: false", publication)
        self.assertNotIn("candidate.py verify", publication)
        self.assertIn("skip-decompress: true", publication)
        self.assertIn("digest-mismatch: error", publication)
        stage, upload = publication.split("      - id: receipt\n")
        upload, promote = upload.split("      - name: Publish verified regular release as latest\n")
        self.assertIn('release.py stage >> "$GITHUB_OUTPUT"', stage)
        self.assertIn("uses: actions/upload-artifact@", upload)
        self.assertIn("path: ${{ runner.temp }}/draft.json", upload)
        self.assertIn("if-no-files-found: error", upload)
        self.assertNotIn("continue-on-error", upload)
        for binding in ("DRAFT_JSON_SHA256: ${{ steps.stage.outputs.digest }}",
                        "RECEIPT_UPLOAD_OUTCOME: ${{ steps.receipt.outcome }}",
                        "RECEIPT_ID: ${{ steps.receipt.outputs.artifact-id }}",
                        "RECEIPT_ARTIFACT_SHA256: ${{ steps.receipt.outputs.artifact-digest }}"):
            self.assertIn(binding, promote)
        commands = [line.strip() for line in publication.splitlines() if "run: python3 -B" in line]
        self.assertEqual([line.split("release.py ")[1].split()[0] for line in commands],
                         ["handoff", "stage", "publish", "verify-downloads"])


if __name__ == "__main__":
    unittest.main()
