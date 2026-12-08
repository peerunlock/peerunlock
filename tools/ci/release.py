"""Stage, verify and publish the qualified files inside the authorized tag run."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib

from candidate import SYSTEMS, filenames, manifest_text, require, sha256


REPO = "peerunlock/peerunlock"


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


def archive_names(tag):
    return sorted(name for system in SYSTEMS for name in filenames(system, tag).values())


def release_ids(tag):
    pages = api("releases?per_page=100", "--paginate", "--slurp")
    return [r["id"] for page in pages for r in page if r["tag_name"] == tag]


def workspace_tag():
    version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    require(re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version),
            "regular publication requires a major.minor.patch workspace version")
    mobile = tomllib.loads(Path("mobile/Cargo.toml").read_text())["package"]["version"]
    require(mobile == version, "mobile library must match the workspace version")
    return "v" + version


def source(tag):
    require(not git("status", "--porcelain", "--untracked-files=all"), "expected a clean reviewed checkout")
    require(tag == workspace_tag(), "workspace version differs from release tag authorized for publication")
    return git("rev-parse", "--verify", "HEAD")


def check_tag(tag, revision):
    ref = "refs/tags/" + tag
    require(git("rev-parse", "--verify", ref + "^{commit}") == revision, "wrong tag revision")
    remote = api("git/ref/tags/" + tag)
    tag_object = git("rev-parse", "--verify", ref)
    require(remote["ref"] == ref and remote["object"]["type"] == "tag" and remote["object"]["sha"] == tag_object,
            "remote tag differs from reviewed tag")
    return tag_object


def notes(tag):
    title, body = Path(f"docs/releases/{tag}.md").read_text().split("\n\n", 1)
    require(title == f"# PeerUnlock {tag}" and body.strip(), "incorrect release title or empty notes")
    # A Releases page has no repository-relative Markdown base.
    body = body.strip().replace("](../", f"](https://github.com/{REPO}/blob/{tag}/docs/")
    return dict(name=title[2:], body=body, tag_name=tag, draft=True, prerelease=False)


def handoff(tag):
    env = os.environ
    require(env["GITHUB_REPOSITORY"] == REPO and env["GITHUB_EVENT_NAME"] == "push"
            and env["GITHUB_REF"] == "refs/tags/" + tag and env["IDENTIFIER"] == tag and env["OFFICIAL_RELEASE"] == "true",
            "expected verified release tag push")
    require(env["CHECKSUM_ATTEMPT"] == env["GITHUB_RUN_ATTEMPT"], "re-run all jobs")
    ids = [number(i) for i in [*env["ARCHIVE_IDS"].split(","), env["SUMS_ID"]]]
    require(len(ids) == len(set(ids)) == len(archive_names(tag)) + 1, "incorrect verified artifact IDs")
    return ids


def distribution(tag, directory, manifest_digest):
    archives = archive_names(tag)
    names = [*archives, "SHA256SUMS"]
    require(sorted(p.name for p in directory.iterdir()) == sorted(names), "incorrect release download set")
    for name in names:
        path = directory / name
        require(path.is_file() and not path.is_symlink(), f"expected a regular file: {name}")
    hashes = {name: sha256(directory / name) for name in archives}
    manifest = manifest_text(hashes).encode()
    hashes["SHA256SUMS"] = sha256(directory / "SHA256SUMS")
    require(hashes["SHA256SUMS"] == manifest_digest and (directory / "SHA256SUMS").read_bytes() == manifest,
            "downloaded bytes differ from the verified checksum manifest")
    return hashes


def check_release(tag, receipt, *, public=False):
    rid = number(receipt["release"])
    require(release_ids(tag) == [rid], "unexpected existing release or draft")
    record = api(f"releases/{rid}")
    expected = dict(notes(tag), id=rid, draft=not public)
    require(all(record[k] == v for k, v in expected.items()), "release identity, notes or classification changed")
    assets = {a["name"]: [a["id"], a["digest"]] for a in record["assets"] if a["state"] == "uploaded"}
    names = {*archive_names(tag), "SHA256SUMS"}
    require(len(record["assets"]) == len(names) and assets.keys() == names
            and len({asset[0] for asset in assets.values()}) == len(names) and assets == receipt["assets"],
            "release has unexpected asset identities or checksums")
    return record


def stage():
    tag = workspace_tag()
    verified_ids = handoff(tag)
    env = os.environ
    revision = source(tag)
    require(revision == env["GITHUB_SHA"], "checkout differs from native run")
    check_qualification(tag, revision)
    tag_object = check_tag(tag, revision)
    temp = Path(env["RUNNER_TEMP"])
    directory = temp / "release"
    hashes = distribution(tag, directory, env["SUMS_DIGEST"])
    require(not release_ids(tag), "release or draft already exists")
    metadata = notes(tag)
    draft = api("releases", "-X", "POST", "-f", f'tag_name={tag}', "-f", f'target_commitish={revision}',
                "-f", f'name={metadata["name"]}', "-f", f'body={metadata["body"]}',
                "-F", "draft=true", "-F", "prerelease=false")
    rid = number(draft["id"])
    require(draft["draft"] is True and not draft["assets"] and draft["tag_name"] == tag,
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
    check_release(tag, receipt)
    data = json.dumps(receipt).encode()
    (temp / "draft.json").write_bytes(data)
    return hashlib.sha256(data).hexdigest()


def check_run(run, workflow, tag, revision):
    path = workflow["path"]
    require(path == ".github/workflows/ci.yml" and run["workflow_id"] == workflow["id"]
            and run["path"] in (path, f"{path}@{tag}", f"{path}@refs/tags/{tag}"),
            "unexpected release workflow or ref")
    require(run["event"] == "push" and run["head_branch"] == tag and run["head_sha"] == revision,
            "expected a tagged native CI push for this checkout")


def check_qualification(tag, revision):
    env = os.environ
    run_id, attempt = number(env["GITHUB_RUN_ID"]), number(env["GITHUB_RUN_ATTEMPT"])
    run = api(f"actions/runs/{run_id}")
    check_run(run, api("actions/workflows/ci.yml"), tag, revision)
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
    require(env["RECEIPT_UPLOAD_OUTCOME"] == "success", "draft receipt upload failed")
    artifact_id = number(env["RECEIPT_ID"])
    artifact_digest = env["RECEIPT_ARTIFACT_SHA256"]
    require(re.fullmatch(r"[0-9a-f]{64}", artifact_digest), "invalid receipt artifact digest")
    digest = env["DRAFT_JSON_SHA256"]
    with open(env["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(f"Staged draft.json SHA-256: `{digest}`", file=summary)
        print(f"\nRecovery artifact ID: `{artifact_id}` (ZIP SHA-256: `{artifact_digest}`)", file=summary)
    data = (Path(env["RUNNER_TEMP"]) / "draft.json").read_bytes()
    require(hashlib.sha256(data).hexdigest() == digest, "staged draft.json digest mismatch")
    return json.loads(data)


def publish():
    tag = workspace_tag()
    ids = handoff(tag)
    receipt = staged_receipt()
    revision = source(tag)
    require(revision == os.environ["GITHUB_SHA"], "checkout differs from native run")
    check_qualification(tag, revision)
    require((receipt["revision"], receipt["run"], receipt["attempt"], receipt["actions_artifact_ids"]) ==
            (revision, number(os.environ["GITHUB_RUN_ID"]), number(os.environ["GITHUB_RUN_ATTEMPT"]), ids),
            "draft receipt provenance mismatch")
    require(check_tag(tag, revision) == receipt["tag_object"], "tag object changed since staging")
    record = check_release(tag, receipt)
    result = api(f'releases/{record["id"]}', "-X", "PATCH", "-F", "draft=false",
                 "-F", "prerelease=false", "-f", "make_latest=true")
    require(result["id"] == record["id"] and not result["draft"] and not result["prerelease"],
            "inspect publication response before recovery")
    check_release(tag, receipt, public=True)
    require(api("releases/latest")["id"] == record["id"], "published release is not latest")
    print(result["html_url"])


def read_receipt():
    return json.loads((Path(os.environ["RUNNER_TEMP"]) / "draft.json").read_text())


def verify_downloads():
    tag = workspace_tag()
    receipt = read_receipt()
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        for name in ["SHA256SUMS", *archive_names(tag)]:
            url = f"https://github.com/{REPO}/releases/download/{tag}/{name}"
            subprocess.run(["curl", "--disable", "--fail", "--silent", "--show-error", "--location",
                            "--proto", "=https", "--proto-redir", "=https", "--output", directory / name, url],
                           check=True)
        hashes = distribution(tag, directory, receipt["assets"]["SHA256SUMS"][1].removeprefix("sha256:"))
        require(all(receipt["assets"][name][1] == "sha256:" + digest for name, digest in hashes.items()),
                "public asset differs from the verified draft")
    print(f"Verified the public {tag} manifest and all {len(archive_names(tag))} archive downloads.")


if __name__ == "__main__":
    command, = sys.argv[1:]
    if command == "handoff":
        print("ids=" + ",".join(map(str, handoff(workspace_tag()))))
    elif command == "stage":
        print("digest=" + stage())
    elif command == "publish":
        publish()
    elif command == "verify-downloads":
        try:
            verify_downloads()
        except (ValueError, OSError, subprocess.CalledProcessError) as error:
            sys.exit(f"public download verification failed: {error}")
    else:
        sys.exit("expected handoff, stage, publish or verify-downloads")
