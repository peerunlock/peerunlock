# Publishing PeerUnlock v0.1.0

Run the release app from the root of the clean, reviewed upstream checkout.

```sh
nix run .#release
```

Use your existing Git push credentials and GitHub CLI maintainer login. Nix supplies the tools. Before confirming the tag, compare the displayed full commit with the maintainer review and complete the release-date advisory, licensing and comprehensive qualification checks below. The app reads the workspace version, checks upstream main ancestry and asks for explicit confirmation to create and push the annotated tag.

Run the same command again after CI finishes. It prints the native run link and finds the successful attempt's immutable draft receipt. Review the native evidence, including the five executable comparisons and three license digests, and the displayed release notes and six asset digests. A second confirmation publishes the verified draft as a regular, latest release. The app downloads the public manifest and five archives without credentials and verifies their bytes. Repeating the command on a public release repeats verification while the Actions receipt is available.

Use a single release operator. Restrict release tag creation to maintainers and protect tags against movement or deletion. The reviewed workflow and GitHub's artifact service are trusted inputs. Only the tag's draft job has `contents: write`. PeerUnlock remains experimental. The current draft workflow authorizes `v0.1.0` as a regular release.

## Detailed procedure for troubleshooting and recovery

The reference commands below use Bash, Python 3.11 or later and an authenticated GitHub CLI.

### Select and qualify the source

Start in the project root with the final reviewed changes committed on the upstream main branch. Confirm that `origin` is the official repository. Enter the **full SHA from the maintainer review**. Run these blocks in order and stop on any failure. Keep the evidence directory outside the checkout.

```bash
set -euo pipefail
repo=peerunlock/peerunlock
tag=v0.1.0
evidence=$(mktemp -d)
git remote get-url origin
git fetch origin main
read -r reviewed_sha
[[ $reviewed_sha =~ ^[0-9a-f]{40}$ ]]
test "$(git rev-parse HEAD)" = "$reviewed_sha"
git merge-base --is-ancestor "$reviewed_sha" origin/main
python3 -B tools/ci/release.py preflight
```

Preflight checks the clean checkout, workspace version, release notes title, and absence of the tag locally and remotely and of any release or draft for it. The canonical release description is the tagged [release notes file](releases/v0.1.0.md). Its heading becomes the title and the remaining Markdown becomes the body, with documentation links resolved against the tag.

Refresh RustSec and the applicable upstream advisories for the shipped transport, TLS/provider, native runtime and host prerequisites at the release date. Review changes since the licensed candidate, including new advisories on unchanged pins. Compare package inventories, source pins and notices with the accepted licensing decisions. Record dispositions with the resolved source and baseline. Hold publication if an applicable advisory or redistribution question is unresolved. [Advisory and license assessment](../review/31-final-security-dependency-licensing.md) · [Notice maintenance](../CONTRIBUTING.md#maintaining-the-archive-notices)

```bash
cargo audit --json > "$evidence/cargo-audit.json"
git diff bf269e3d59756307f8d12809b5df871ba61f5821 "$reviewed_sha" -- \
  Cargo.toml Cargo.lock crates flake.lock nix/rust-builds.nix nix/licenses nix/candidate-archive.nix
nix flake check -L 2>&1 | tee "$evidence/locked-gate.log"
```

Apply the existing comprehensive gate on the required baselines and applicable native platforms. Retain successful derivations for identical inputs. For an applicable published-stable rerun use `nix run .#qualify -- run stable-26.11 --confirm-release`. The prior physical unlocks, Apple Silicon client and encrypted-boot receipts carry their recorded scope. The tag run verifies the three approved notice digests again. [Baseline and reuse policy](../CONTRIBUTING.md#qualify-a-nixpkgs-baseline) · [Scope of earlier qualification](../review/28-qualification-closure.md#release-handoff)

### Request the tagged build

Once authorized to tag, recheck preflight and push only the new annotated tag, without force. The native workflow checks the peeled commit, exact version and clean source. The draft step also checks that the commit is on the history of upstream main. An existing or moved tag requires investigation.

```bash
test "$(git rev-parse HEAD)" = "$reviewed_sha"
python3 -B tools/ci/release.py preflight
git tag -a "$tag" "$reviewed_sha" -m "PeerUnlock $tag"
test "$(git rev-parse "refs/tags/$tag^{commit}")" = "$reviewed_sha"
git push origin "refs/tags/$tag:refs/tags/$tag"
gh run list --repo "$repo" --workflow ci.yml --event push --commit "$reviewed_sha" \
  --json databaseId,headBranch,headSha,status,url
```

Choose the run for the tag and the reviewed SHA from the listing. Enter its numeric run ID. Confirm all eight jobs passed on the same attempt. The per-system `evidence-<system>-<run>-<attempt>` bundles identify the checks, package outputs, locks, executable hashes, audit inventories and native inspections. Match their archive IDs with the verifier logs and compare the five executable hashes and three license digests with the accepted candidate. Investigate any differences. Archive names for this run contain the tag. [Previous five archive receipts](../review/31-final-security-dependency-licensing.md#five-archive-receipts)

```bash
read -r run_id
gh run watch "$run_id" --repo "$repo" --exit-status
gh run view "$run_id" --repo "$repo" --json attempt,headSha,jobs,url > "$evidence/run.json"
attempt=$(jq -er .attempt "$evidence/run.json")
gh run view "$run_id" --repo "$repo" --attempt "$attempt" --log > "$evidence/jobs.log"
gh api "repos/$repo/actions/runs/$run_id/artifacts?per_page=100" > "$evidence/artifacts.json"
```

Retain the three evidence bundles and draft receipt before the 14-day Actions retention expires. For each zipped evidence artifact take the numeric ID from its successful producer's upload log, and download it using `gh api "repos/$repo/actions/artifacts/$id/zip" > "$evidence/$id.zip"`. Its SHA-256 must match the artifact index for that ID.

### Inspect the draft and authorize publication

Open the tagged run's summary. It supplies the numeric **draft receipt artifact ID**. The receipt binds the GitHub release ID and its six asset IDs and digests to the verified source, run and attempt. Enter that ID and inspect the draft from the same clean checkout.

```bash
read -r receipt_id
python3 -B tools/ci/release.py inspect "$receipt_id" | tee "$evidence/inspection.txt"
gh api "repos/$repo/actions/artifacts/$receipt_id/zip" > "$evidence/draft-receipt.zip"
```

In the repository's Releases view, inspect the draft title, notes and six uploaded assets. Expect two Linux client tarballs, two Linux daemon tarballs, one Apple Silicon client ZIP and the sorted `SHA256SUMS`. The archives each contain the executable and `LICENSES.txt`. GitHub supplies its own source archives. Keep the engineering evidence in Actions.

**Only after the maintainer approves publication**, run the following command. It rechecks the tag object and peeled SHA, successful attempt, receipt, draft ID, notes and exact asset IDs and digests. It publishes by release ID and checks GitHub's latest-release pointer. No workflow event performs this public transition.

```bash
python3 -B tools/ci/release.py publish "$receipt_id"
```

### Verify the public downloads

From a new directory, use the ordinary public download URLs without credentials. Authenticate the downloaded manifest against the receipt just inspected, then check every archive against that manifest. All five checksum rows must pass. Equality with the fresh runners' archive bytes carries forward their executable, membership, mode and license checks. SHA-256 alone does not authenticate the publisher or provide an independent signature.

```bash
mkdir "$evidence/public"
(
  cd "$evidence/public"
  base="https://github.com/$repo/releases/download/$tag"
  curl --fail --silent --show-error --location "$base/SHA256SUMS" -o SHA256SUMS
  awk '$1 == "SHA256SUMS" && $3 == "asset" {sub(/^sha256:/, "", $2); print $2 "  SHA256SUMS"}' \
    "$evidence/inspection.txt" | sha256sum --check --strict -
  while read -r digest archive; do
    curl --fail --silent --show-error --location "$base/$archive" -o "$archive"
  done < SHA256SUMS
  sha256sum --check --strict SHA256SUMS
)
```

## Failure and recovery

- If a push was interrupted and only a local tag exists, inspect its annotation, peeled commit, upstream tag and release state before completing the exact tag push in the reference procedure. An ambiguous run, draft or receipt requires investigation. After receipt expiry, use the retained inspection and receipt for public-download verification.
- For a failed build, fresh verification or checksum job, inspect the log. After a transient failure, use `gh run rerun "$run_id" --repo "$repo"` to re-run **all** jobs. The handoffs reject earlier attempts' outputs. Dispatches remain useful for diagnosis. The release requires the tag-push run.
- A failed upload, interrupted job or missing receipt can leave a private incomplete draft. The next staging attempt refuses an existing draft or public release. Inspect the release ID, tag and assets in Releases. Only after confirming ownership and that it is still a draft, discard that failed draft through GitHub, keeping the tag. Re-run all jobs for the original tag push. Use the new successful attempt's receipt.
- If the publication request times out, inspect `gh release view "$tag" --repo "$repo" --json isDraft,isPrerelease,tagName,assets,url` and `gh api "repos/$repo/releases/latest"` before any further action. If public, verify the downloads. If still a draft, inspect again before authorizing publication. For an unexpected public release, moved tag or public checksum discrepancy, stop and investigate. Never replace published assets in place or move the tag to repair a build. A source correction requires a new reviewed release decision.
