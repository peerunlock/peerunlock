"""Authorize publication by pushing one annotated tag over SSH."""
import subprocess
import sys

from release import REPO, git, notes, require, source, workspace_tag


def preflight(tag):
    revision = source(tag)
    notes(tag)
    ssh = {base + suffix for suffix in ("", ".git")
           for base in (f"git@github.com:{REPO}", f"ssh://git@github.com/{REPO}")}
    fetch = ssh | {f"https://github.com/{REPO}", f"https://github.com/{REPO}.git"}
    require(git("remote", "get-url", "--all", "origin") in fetch
            and git("remote", "get-url", "--push", "--all", "origin") in ssh,
            f"expected official origin and an SSH push URL for {REPO}")
    git("fetch", "--no-tags", "origin", "refs/heads/main")
    git("merge-base", "--is-ancestor", revision, "FETCH_HEAD")
    require(not git("tag", "--list", tag) and not git("ls-remote", "--refs", "origin", "refs/tags/" + tag),
            "release tag already exists; inspect the original push")
    return revision


def main():
    require(not git("rev-parse", "--show-prefix"), "run from the reviewed repository root")
    tag = workspace_tag()
    ref = "refs/tags/" + tag
    revision = preflight(tag)
    print(f"Authorize CI to publish {tag} from {revision} after qualification.")
    action = f"release {tag} {revision}"
    try:
        confirmed = input(f"Type '{action}' to confirm, or press Enter to stop: ") == action
    except EOFError:
        confirmed = False
    if not confirmed:
        print("Release declined.")
        return
    require(preflight(tag) == revision, "reviewed checkout changed during confirmation")
    git("tag", "-a", tag, revision, "-m", f"PeerUnlock {tag}")
    tag_object = git("rev-parse", "--verify", ref + "^{tag}")
    require(git("rev-parse", "--verify", tag_object + "^{commit}") == revision, "wrong local tag revision")
    git("push", "--no-follow-tags", "origin", f"{tag_object}:{ref}")
    print(f"Pushed {tag}.\nhttps://github.com/{REPO}/actions/workflows/ci.yml"
          f"\nhttps://github.com/{REPO}/releases/tag/{tag}")


if __name__ == "__main__":
    if sys.argv[1:] == ["--help"]:
        print("Run nix run .#release from the clean, reviewed PeerUnlock checkout.")
        sys.exit(0)
    try:
        require(len(sys.argv) == 1, "usage: nix run .#release")
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"release: {error}")
