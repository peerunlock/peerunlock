"""Stage, verify and publish the qualified files inside the authorized tag run."""
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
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
    require(not git("status", "--porcelain", "--untracked-files=all"), "expected a clean reviewed checkout")
    require(TAG == workspace_tag(), "workspace version differs from release tag authorized for publication")
    return git("rev-parse", "--verify", "HEAD")


def check_tag(revision):
    require(git("rev-parse", "--verify", REF + "^{commit}") == revision, "wrong tag revision")
    remote = api("git/ref/tags/" + TAG)
    tag_object = git("rev-parse", "--verify", REF)
    require(remote["ref"] == REF and remote["object"]["type"] == "tag" and remote["object"]["sha"] == tag_object,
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
            and env["GITHUB_REF"] == REF and env["IDENTIFIER"] == TAG and env["OFFICIAL_RELEASE"] == "true",
            "expected verified release tag push")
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
            and len({asset[0] for asset in assets.values()}) == 6 and assets == receipt["assets"], "release has unexpected asset identities or checksums")
    return record


def stage():
    verified_ids = handoff()
    env = os.environ
    revision = source()
    require(revision == env["GITHUB_SHA"], "checkout differs from native run")
    check_qualification(revision)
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


def check_qualification(revision):
    env = os.environ
    run_id, attempt = number(env["GITHUB_RUN_ID"]), number(env["GITHUB_RUN_ATTEMPT"])
    run = api(f"actions/runs/{run_id}")
    check_run(run, api("actions/workflows/ci.yml"), revision)
    require(run["id"] == run_id and run["run_attempt"] == attempt and run["status"] == "in_progress"
            and run["conclusion"] is None, "expected the active tag push attempt")
    jobs = api(f"actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100")
    expected = {f"{row} / {job}" for row in ("linux-x64", "linux-arm", "mac") for job in ("build", "verify")}
    expected.add("checksums")
    passed = {j["name"] for j in jobs["jobs"] if j["status"] == "completed" and j["conclusion"] == "success"}
    active = [j["name"] for j in jobs["jobs"] if j["status"] == "in_progress"]
    require(jobs["total_count"] == len(jobs["jobs"]) == len(expected) + 1
            and passed == expected and active == ["publish"], "incomplete qualification in publication attempt")


def staged_receipt():
    env = os.environ
    aid, run_id = number(env["RECEIPT_ID"]), number(env["GITHUB_RUN_ID"])
    artifact = api(f"actions/artifacts/{aid}")
    require(artifact["id"] == aid and not artifact["expired"]
            and artifact["name"] == f'draft-{run_id}-{env["GITHUB_RUN_ATTEMPT"]}'
            and artifact["workflow_run"]["id"] == run_id and artifact["workflow_run"]["head_sha"] == env["GITHUB_SHA"],
            "unexpected draft receipt artifact or attempt")
    data = gh(f"repos/{REPO}/actions/artifacts/{aid}/zip")
    require("sha256:" + hashlib.sha256(data).hexdigest() == artifact["digest"], "draft receipt digest mismatch")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        require(archive.namelist() == ["draft.json"], "unexpected draft receipt files")
        receipt = json.loads(archive.read("draft.json"))
    require(receipt == read_receipt(), "uploaded receipt differs from staged receipt")
    return receipt


def publish():
    ids = handoff()
    revision = source()
    require(revision == os.environ["GITHUB_SHA"], "checkout differs from native run")
    check_qualification(revision)
    receipt = staged_receipt()
    require((receipt["revision"], receipt["run"], receipt["attempt"], receipt["actions_artifact_ids"]) ==
            (revision, number(os.environ["GITHUB_RUN_ID"]), number(os.environ["GITHUB_RUN_ATTEMPT"]), ids),
            "draft receipt provenance mismatch")
    require(check_tag(revision) == receipt["tag_object"], "tag object changed since staging")
    record = check_release(receipt)
    result = api(f'releases/{record["id"]}', "-X", "PATCH", "-F", "draft=false",
                 "-F", "prerelease=false", "-f", "make_latest=true")
    require(result["id"] == record["id"] and not result["draft"] and not result["prerelease"],
            "inspect publication response before recovery")
    check_release(receipt, public=True)
    require(api("releases/latest")["id"] == record["id"], "published release is not latest")
    print(result["html_url"])


def read_receipt():
    return json.loads((Path(os.environ["RUNNER_TEMP"]) / "draft.json").read_text())


def verify_downloads():
    receipt = read_receipt()
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        for name in ["SHA256SUMS", *NAMES]:
            url = f"https://github.com/{REPO}/releases/download/{TAG}/{name}"
            subprocess.run(["curl", "--disable", "--fail", "--silent", "--show-error", "--location",
                            "--proto", "=https", "--proto-redir", "=https", "--output", directory / name, url],
                           check=True)
        hashes = distribution(directory, receipt["assets"]["SHA256SUMS"][1].removeprefix("sha256:"))
        require(all(receipt["assets"][name][1] == "sha256:" + digest for name, digest in hashes.items()),
                "public asset differs from the verified draft")
    print(f"Verified the public {TAG} manifest and all five archive downloads.")


if __name__ == "__main__":
    command, = sys.argv[1:]
    if command == "handoff":
        print("ids=" + ",".join(map(str, handoff())))
    elif command == "stage":
        stage()
    elif command == "publish":
        publish()
    elif command == "verify-downloads":
        try:
            verify_downloads()
        except (ValueError, OSError, subprocess.CalledProcessError) as error:
            sys.exit(f"{TAG} public download verification failed: {error}")
    else:
        sys.exit("expected handoff, stage, publish or verify-downloads")
