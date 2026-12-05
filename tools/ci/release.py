"""Stage v0.1.0 in tag CI. Inspect or explicitly publish it from the reviewed checkout."""
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import zipfile

from candidate import SYSTEMS, filenames, manifest_text, require, sha256


REPO = "peerunlock/peerunlock"
TAG = "v0.1.0"
REF = "refs/tags/" + TAG
NAMES = sorted(name for system in SYSTEMS for name in filenames(system, TAG).values())


def gh(endpoint, *args):
    return subprocess.check_output(["gh", "api", "--hostname", "github.com", endpoint, *args])


def api(path="", *args):
    endpoint = f"repos/{REPO}/{path}" if path else f"repos/{REPO}"
    return json.loads(gh(endpoint, *args))


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def number(value):
    require(re.fullmatch(r"[1-9][0-9]*", str(value)), "expected a positive numeric ID")
    return int(value)


def release_ids():
    pages = api("releases?per_page=100", "--paginate", "--slurp")
    return [r["id"] for page in pages for r in page if r["tag_name"] == TAG]


def workspace_tag():
    version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    return "v" + version


def source():
    require(not git("status", "--porcelain"), "expected a clean reviewed checkout")
    require(TAG == workspace_tag(), "workspace version differs from release tag authorized for draft CI")
    return git("rev-parse", "--verify", "HEAD")


def check_tag(revision):
    require(git("rev-parse", "--verify", REF + "^{commit}") == revision, "wrong tag revision")
    remote = api("git/ref/tags/" + TAG)
    tag_object = git("rev-parse", "--verify", REF)
    require(remote["ref"] == REF and remote["object"]["sha"] == tag_object,
            "remote tag differs from reviewed tag")
    return tag_object


def notes():
    title, body = Path(f"docs/releases/{TAG}.md").read_text().split("\n\n", 1)
    require(title == f"# PeerUnlock {TAG}" and body.strip(), "incorrect release title or empty notes")
    # A Releases page has no repository-relative Markdown base.
    body = body.strip().replace("](../", f"](https://github.com/{REPO}/blob/{TAG}/docs/")
    return dict(name=title[2:], body=body, tag_name=TAG, draft=True, prerelease=False)


def handoff():
    env = os.environ
    require(env["GITHUB_REPOSITORY"] == REPO and env["GITHUB_EVENT_NAME"] == "push"
            and env["GITHUB_REF"] == REF and env["IDENTIFIER"] == TAG, "expected release tag push")
    require(env["CHECKSUM_ATTEMPT"] == env["GITHUB_RUN_ATTEMPT"], "re-run all jobs")
    ids = [number(i) for i in [*env["ARCHIVE_IDS"].split(","), env["SUMS_ID"]]]
    require(len(ids) == len(set(ids)) == 6, "expected six distinct verified artifact IDs")
    return ids


def distribution(directory, manifest_digest):
    names = [*NAMES, "SHA256SUMS"]
    require(sorted(p.name for p in directory.iterdir()) == sorted(names), "incorrect release download set")
    for name in names:
        path = directory / name
        require(path.is_file() and not path.is_symlink(), f"expected a regular file: {name}")
    hashes = {name: sha256(directory / name) for name in NAMES}
    manifest = manifest_text(hashes).encode()
    hashes["SHA256SUMS"] = sha256(directory / "SHA256SUMS")
    require(hashes["SHA256SUMS"] == manifest_digest and (directory / "SHA256SUMS").read_bytes() == manifest,
            "downloaded bytes differ from the verified checksum manifest")
    return hashes


def check_release(receipt, *, public=False):
    rid = number(receipt["release"])
    require(release_ids() == [rid], "unexpected existing release or draft")
    record = api(f"releases/{rid}")
    expected = dict(notes(), id=rid, draft=not public)
    require(all(record[k] == v for k, v in expected.items()), "release identity, notes or classification changed")
    assets = {a["name"]: [a["id"], a["digest"]] for a in record["assets"] if a["state"] == "uploaded"}
    require(len(record["assets"]) == 6 and sorted(assets) == sorted([*NAMES, "SHA256SUMS"])
            and assets == receipt["assets"], "release has unexpected asset identities or checksums")
    return record


def stage():
    verified_ids = handoff()
    env = os.environ
    revision = source()
    require(revision == env["GITHUB_SHA"], "checkout differs from native run")
    tag_object = check_tag(revision)
    temp = Path(env["RUNNER_TEMP"])
    directory = temp / "release"
    hashes = distribution(directory, env["SUMS_DIGEST"])
    require(not release_ids(), "release or draft already exists")
    metadata = notes()
    draft = api("releases", "-X", "POST", "-f", f'tag_name={TAG}', "-f", f'target_commitish={revision}',
                "-f", f'name={metadata["name"]}', "-f", f'body={metadata["body"]}',
                "-F", "draft=true", "-F", "prerelease=false")
    rid = number(draft["id"])
    require(draft["draft"] is True and not draft["assets"] and draft["tag_name"] == TAG,
            "expected a new empty draft")
    assets = {}
    for name, digest in hashes.items():
        endpoint = f"https://uploads.github.com/repos/{REPO}/releases/{rid}/assets?name={name}"
        uploaded = json.loads(gh(endpoint, "-X", "POST", "-H", "Content-Type: application/octet-stream",
                                 "-H", f"Content-Length: {(directory / name).stat().st_size}",
                                 "--input", str(directory / name)))
        assets[name] = [number(uploaded["id"]), "sha256:" + digest]
    receipt = dict(release=rid, revision=revision, tag_object=tag_object, run=number(env["GITHUB_RUN_ID"]),
                   attempt=number(env["GITHUB_RUN_ATTEMPT"]), actions_artifact_ids=verified_ids, assets=assets)
    check_release(receipt)
    (temp / "draft.json").write_text(json.dumps(receipt))


def check_run(run, workflow, revision):
    path = workflow["path"]
    require(path == ".github/workflows/ci.yml" and run["workflow_id"] == workflow["id"]
            and run["path"] in (path, f"{path}@{TAG}", f"{path}@{REF}"),
            "unexpected release workflow or ref")
    require(run["event"] == "push" and run["head_branch"] == TAG and run["head_sha"] == revision,
            "expected a tagged native CI push for this checkout")


def inspect_or_publish(artifact_id, publish, *, public=False, expected_run=None):
    require(not (public and publish), "release is already public")
    revision = source()
    artifact = api(f"actions/artifacts/{artifact_id}")
    run_id = number(artifact["workflow_run"]["id"])
    run = api(f"actions/runs/{run_id}")
    attempt = number(run["run_attempt"])
    if expected_run is not None:
        require((revision, run_id, attempt) == expected_run, "receipt differs from selected workflow attempt")
    check_run(run, api("actions/workflows/ci.yml"), revision)
    require(run["status"] == "completed" and run["conclusion"] == "success", "expected a successful native CI run")
    jobs = api(f"actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100")
    expected_jobs = {f"{row} / {job}" for row in ("linux-x64", "linux-arm", "mac") for job in ("build", "verify")}
    expected_jobs.update(("checksums", "draft"))
    passed = {j["name"] for j in jobs["jobs"] if j["status"] == "completed" and j["conclusion"] == "success"}
    require(jobs["total_count"] == len(expected_jobs) and passed == expected_jobs,
            "incomplete native build, verification or draft jobs in this attempt")
    require(artifact["id"] == artifact_id and not artifact["expired"]
            and artifact["name"] == f"draft-{run_id}-{attempt}" and artifact["workflow_run"]["head_sha"] == revision,
            "unexpected draft receipt artifact or attempt")
    data = gh(f"repos/{REPO}/actions/artifacts/{artifact_id}/zip")
    require("sha256:" + hashlib.sha256(data).hexdigest() == artifact["digest"], "draft receipt digest mismatch")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        require(archive.namelist() == ["draft.json"], "unexpected draft receipt files")
        receipt = json.loads(archive.read("draft.json"))
    require((receipt["revision"], receipt["run"], receipt["attempt"]) == (revision, run_id, attempt),
            "draft receipt provenance mismatch")
    record = check_release(receipt, public=public)
    require(check_tag(revision) == receipt["tag_object"], "tag object changed since staging")
    print(f'{record["name"]}\n{record["body"]}\n\nRevision {revision}, run {run_id}, attempt {attempt}')
    for name, (asset_id, digest) in sorted(receipt["assets"].items()):
        print(f"{name}  {digest}  asset {asset_id}")
    if publish:
        result = api(f'releases/{record["id"]}', "-X", "PATCH", "-F", "draft=false",
                     "-F", "prerelease=false", "-f", "make_latest=true")
        require(result["draft"] is False and result["prerelease"] is False
                and api("releases/latest")["id"] == record["id"], "check public release status")
        print(result["html_url"])
    return receipt


def remote_tags():
    return [r for r in api("git/matching-refs/tags/" + TAG) if r["ref"] == REF]


def preflight():
    revision = source()
    print(f"Selected {revision} for {TAG}")
    notes()
    require(not release_ids(), "existing release or draft")
    require(not remote_tags() and not git("tag", "--list", TAG),
            "release tag already exists")
    return revision


if __name__ == "__main__":
    args = sys.argv[1:]
    if args == ["preflight"]:
        preflight()
    elif args == ["handoff"]:
        print("ids=" + ",".join(map(str, handoff())))
    elif args == ["stage"]:
        stage()
    elif len(args) == 2 and args[0] in ("inspect", "publish"):
        inspect_or_publish(number(args[1]), args[0] == "publish")
    else:
        sys.exit("expected preflight, handoff, stage, inspect RECEIPT_ID or publish RECEIPT_ID")
