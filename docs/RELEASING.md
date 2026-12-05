# Publishing PeerUnlock v0.1.0

**Pushing the annotated tag authorizes publication.** The maintainer selects the reviewed commit and completes the release-time checks. GitHub Actions then qualifies the tagged artifacts, stages a private draft, publishes it as the regular latest release and checks its public downloads. Use one release operator and restrict creation, movement and deletion of release tags to maintainers.

## Before authorizing the tag

1. Select the final reviewed commit on upstream main. Record its full SHA and the resolved Nixpkgs revisions alongside the qualification results. Review the release title and body in the tagged source. [Release notes](releases/v0.1.0.md)
2. Refresh RustSec and the relevant upstream transport, TLS/provider, native runtime and host advisories. Review the production graph, pins, inventories and license decisions. Hold the release for unresolved applicable advisories or redistribution questions. [Advisory and license assessment](../review/31-final-security-dependency-licensing.md) · [Notice review](../CONTRIBUTING.md#maintaining-the-archive-notices)
3. On the native KVM qualification host, run the existing comprehensive gate, `nix flake check -L`, at the clean final revision. Apply the existing published-stable policy with `nix run .#qualify -- run stable-26.11 --confirm-release` for changed production inputs. Retain the resolved stable revision. Reuse completed derivations with identical inputs. Hosted CI covers the applicable native host checks on the release platforms. The six Linux VM checks remain the maintainer's responsibility, including encrypted boot, the recovery reserve, smoke, connectivity and both unlock/cache configurations. The release app runs only Git preflight and tag authorization. [Qualification policy](../CONTRIBUTING.md#maintainer-qualification) · [Baseline reuse](../review/28-qualification-closure.md#release-handoff)

The maintainer reported a successful comprehensive run for the preceding implementation. Executable identification changes the final package inputs and their consumers. Record the new gate receipt. The pre-tag checkout builds the development identity for the reviewed SHA. The tag workflow checks the release identity and bytes on all three native platforms. Previous physical deployment, hybrid exchange, backend and Apple Silicon observations retain their recorded scope. Five fresh executable hashes are required in the tag evidence. The three reviewed license document digests still apply. [Review 33](../review/33-release-preparation.md)

## Authorize and follow publication

From the root of that clean checkout, with the official upstream as `origin` and its SSH push URL configured, run

```sh
nix run .#release
```

Compare the displayed tag and **full revision** with your review. Type `release v0.1.0 <full-revision>` exactly to authorize publication, or press Enter to decline. The app validates the fetch and push destinations, fetches main, checks ancestry, checks the workspace version and release notes, and requires the tag to be absent locally and upstream. It repeats preflight after confirmation and pushes that single annotated tag object using Git SSH authentication. The app prints the Actions and release URLs. An existing tag stops a repeated invocation.

Open the tag-push run in Actions. The canonical workflow requires all three native builds, all three fresh-runner executions and the checksum collector to succeed in the same attempt. Builders use the locked production recipe. Fresh runners check the exact archive set, executable bytes and modes, licensed contents and displayed versions. The collector binds the manifest to the immutable IDs of all five verified archives. Ordinary branch pushes, pull requests and candidate dispatches have read-only access.

Only the publication job has `contents: write`. It uses the temporary repository `GITHUB_TOKEN` and read access to the attempt and its artifacts. It checks the upstream tag and commit, canonical workflow and successful prerequisite jobs. It downloads the five archives and manifest by immutable ID and checks their bytes before creating the private draft. Uploaded asset IDs and SHA-256 digests must match the verified set. The job retains a receipt, checks its artifact ID and digest, rechecks the draft and tag, and promotes the exact release ID with `draft=false`, `prerelease=false` and `make_latest=true`. A separate step checks all six anonymous HTTPS downloads. Executable testing takes place on read-only runners.

Retain the successful tag-push URL, full commit, attempt, three native evidence bundles and the `draft-<run>-<attempt>` receipt from Actions before the 14-day retention expires. Record the public URL, release ID and the successful download verification step. GitHub's automatic source archives are separate from the six uploaded assets. [Native workflow](../.github/workflows/native.yml) · [Publication workflow](../.github/workflows/ci.yml)

## Failure and recovery

- **Interrupted tag push.** Inspect the exact local annotation, peeled commit and upstream ref. Use `git ls-remote --tags origin refs/tags/v0.1.0 'refs/tags/v0.1.0^{}'` and check the Actions and Releases pages. If the reviewed local tag exists and upstream creation definitely failed, complete the original non-forced push with `git push --no-follow-tags origin refs/tags/v0.1.0:refs/tags/v0.1.0`. A conflicting object or an unexplained release requires investigation.
- **Failed qualification.** Inspect the failed step. After a transient failure, select **Re-run all jobs** on the original tag-push run. The collector and publisher reject mixed attempts. A dispatch remains available for diagnosis.
- **Incomplete private draft or missing receipt.** Staging refuses an existing draft or release for the tag. In the repository Releases view, confirm ownership, release ID, tag, uploaded assets and that the release is still private. Discard only that failed draft, keep the tag and re-run all jobs for its original push.
- **Lost publication response.** Inspect the Releases page, regular/latest classification, asset IDs and digests against the retained receipt before taking further action. Public metadata is available from the repository's anonymous Releases API. A confirmed private draft follows the private-draft procedure. If public, verify the six downloads using the receipt from that exact attempt.
- **Public download failure.** Treat publication as public with verification failed or incomplete. From the reviewed checkout, extract the retained receipt's single `draft.json` into an evidence directory. Run `RUNNER_TEMP=/absolute/path/to/evidence python3 -B tools/ci/release.py verify-downloads` to repeat just the anonymous download check. Record its outcome separately from the original run. Investigate a mismatch, unexpected public release or moved tag. Preserve the public release and assets. Any source correction requires a new reviewed release decision.
