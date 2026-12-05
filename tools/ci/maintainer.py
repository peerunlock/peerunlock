"""Interactive entry point for the reviewed checkout's release lifecycle."""
from pathlib import Path
import subprocess
import sys
import tempfile

import release
from release import REPO, REF, api, git, number, require


def upstream(revision):
    urls = {base + suffix for suffix in ("", ".git")
            for base in (f"https://github.com/{REPO}", f"git@github.com:{REPO}", f"ssh://git@github.com/{REPO}")}
    require(git("remote", "get-url", "--all", "origin") in urls
            and git("remote", "get-url", "--push", "--all", "origin") in urls,
            f"origin must fetch from and push only to github.com/{REPO}")
    git("fetch", "--no-tags", "origin", "refs/heads/main")
    git("merge-base", "--is-ancestor", revision, "FETCH_HEAD")


def confirm(action):
    try:
        return input(f"Type '{action}' to confirm, or press Enter to stop: ") == action
    except EOFError:
        return False


def listing(path, field):
    pages = api(path + "&per_page=100", "--paginate", "--slurp")
    items = [item for page in pages for item in page[field]]
    require(pages and all(page["total_count"] == len(items) for page in pages),
            f"incomplete {field} listing; run the release app again")
    return items


def find_receipt(tag, revision):
    workflow = api("actions/workflows/ci.yml")
    runs = listing(f"actions/workflows/{number(workflow['id'])}/runs?event=push&head_sha={revision}", "workflow_runs")
    matches = [r for r in runs if r["head_branch"] == tag]
    if not matches:
        print(f"Waiting for the {tag} CI push run. Resume with `nix run .#release` after CI starts.")
        return None
    require(len(matches) == 1, f"ambiguous CI runs for {tag} at {revision}")
    run = matches[0]
    release.check_run(run, workflow, revision)
    run_id, attempt = number(run["id"]), number(run["run_attempt"])
    url = f"https://github.com/{REPO}/actions/runs/{run_id}/attempts/{attempt}"
    print(f"Native qualification for {tag}, attempt {attempt}: {url}")
    if run["status"] != "completed":
        print(f"CI is {run['status']}. Resume with `nix run .#release` after qualification.")
        return None
    require(run["conclusion"] == "success", f"qualification finished with {run['conclusion']}; inspect {url}")
    name = f"draft-{run_id}-{attempt}"
    artifacts = listing(f"actions/runs/{run_id}/artifacts?name={name}", "artifacts")
    receipts = [a for a in artifacts if a["name"] == name]
    require(len(receipts) == 1 and not receipts[0]["expired"], f"expected exactly one unexpired {name} receipt")
    return number(receipts[0]["id"]), (revision, run_id, attempt)


def verify_downloads(tag, receipt):
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        for name in ["SHA256SUMS", *release.NAMES]:
            url = f"https://github.com/{REPO}/releases/download/{tag}/{name}"
            subprocess.run(["curl", "--disable", "--fail", "--silent", "--show-error", "--location",
                            "--proto", "=https", "--proto-redir", "=https", "--output", directory / name, url],
                           check=True)
        digest = receipt["assets"]["SHA256SUMS"][1].removeprefix("sha256:")
        hashes = release.distribution(directory, digest)
        require(all(receipt["assets"][name][1] == "sha256:" + value for name, value in hashes.items()),
                "public asset differs from the inspected receipt")
    print(f"Verified the public {tag} manifest and all five archive downloads.")


def main():
    require(not git("rev-parse", "--show-prefix"), "run nix run .#release from the reviewed repository root")
    tag = release.workspace_tag()
    revision = release.source()
    release.notes()
    upstream(revision)
    require(api().get("permissions", {}).get("push") is True, f"authenticate gh with maintainer access to {REPO}")
    ids = release.release_ids()
    require(len(ids) <= 1, f"ambiguous releases or drafts for {tag}")
    remote = release.remote_tags()
    if not remote:
        release.preflight()
        print(f"Create and push an annotated {tag} to {REPO} at reviewed commit {revision}.")
        if not confirm(f"tag {tag} {revision}"):
            print("Tag creation declined.")
            return
        upstream(revision)
        require(release.preflight() == revision, "reviewed checkout changed during confirmation")
        git("tag", "-a", tag, revision, "-m", f"PeerUnlock {tag}")
        tag_object = git("rev-parse", "--verify", REF + "^{tag}")
        require(git("rev-parse", "--verify", tag_object + "^{commit}") == revision, "wrong local tag revision")
        git("push", "--no-follow-tags", "origin", f"{tag_object}:{REF}")
        print(f"Pushed {tag}.")
    else:
        require(len(remote) == 1 and remote[0]["object"]["type"] == "tag", "expected one annotated upstream tag")
        tag_object = remote[0]["object"]["sha"]
        if not git("tag", "--list", tag):
            git("fetch", "--no-tags", "origin", f"{REF}:{REF}")
    require(release.check_tag(revision) == tag_object, "upstream tag object changed")
    public = bool(ids) and api(f"releases/{number(ids[0])}")["draft"] is False
    if public:
        print(f"{tag} is already published. Checking its receipt and public downloads.")
    selected = find_receipt(tag, revision)
    if selected is None:
        require(not public, "published release qualification could not be verified")
        return
    artifact_id, expected_run = selected
    receipt = release.inspect_or_publish(artifact_id, False, public=public, expected_run=expected_run)
    if public:
        require(api("releases/latest")["id"] == receipt["release"], "published release is not marked latest")
    else:
        print("Review the native qualification evidence, release notes and six assets above.")
        if not confirm(f"publish {tag}"):
            print("Publication declined. The verified draft remains private.")
            return
        require(find_receipt(tag, revision) == selected, "workflow attempt or receipt changed during confirmation")
        receipt = release.inspect_or_publish(artifact_id, True, expected_run=expected_run)
    verify_downloads(tag, receipt)


if __name__ == "__main__":
    if sys.argv[1:] == ["--help"]:
        print("Run nix run .#release from the clean, reviewed PeerUnlock checkout.")
        sys.exit(0)
    try:
        require(len(sys.argv) == 1, "usage: nix run .#release")
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"release: {error}")
