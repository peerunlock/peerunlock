# 33. Release preparation and publication infrastructure

**v0.1.0 was published on 5 December 2026 as the regular latest release.** The maintainer promoted the verified draft after the tag workflow stopped. An independent anonymous download of the manifest and all five archives matched the original staging receipt. [Final publication and manual recovery](#final-publication-and-manual-recovery)

The maintainer confirmed that comprehensive qualification passed on both the locked baseline and published NixOS 26.11 for the preflight of `99ab5762fb18347c2c837c3830eed2c9748d74ae`. The full native dispatch verified the development identity and approved notices in all five downloads. The preflight identified no remaining release blocker. [Final preflight](#final-preflight)

The final corrections began at clean `b53681203bcb8c44f1a890327a9239ca2e3e6054`. The original preparation began at `fcbe4ce2911c24f88ae66dd1788cd5cc8071f39e`. At that time the checkout and public GitHub listings showed no v0.1.0 tag or public release. A private draft is visible to the publication job using the repository token.

## Reader-facing changes

The README leads with the new tagline, downloads and the first-unlock walkthrough. The three installation steps cover the standalone client, server setup and pairing. The platform table retains the x86_64 NixOS profile and links to the detailed limits. The security section explains harvest-now, decrypt-later protection under the TLS and hybrid assumptions, classical endpoint authentication, and end-to-end encryption on both paths in the diagram. Contributing and roadmap links return under Learn more. The guides identify their shell assumptions, use release-oriented download instructions and explicitly read the verified replacement server ID into a fresh variable.

The permanent [v0.1.0 release notes](../docs/releases/v0.1.0.md) are also the source for the GitHub release title and body. Their relative guide and technical links work in the repository and become tag-qualified URLs in the draft. They cover interactive unlocking, peer authorization, networking, mandatory hybrid key establishment, installation, matching builds and experimental compatibility. They disclose the ARM64 boot and CPU restrictions, Apple Silicon client/signing limits, generic Linux integration gap, deployed cryptsetup requirement, boot trust and independent console recovery.

## Tag authorization and publication

`nix run .#release` reads the workspace version, checks the clean checkout and release notes, verifies the official fetch and SSH push destinations, fetches upstream main, checks ancestry and requires the exact tag to be unused locally and upstream. The maintainer confirms the tag and full SHA once. The app repeats preflight, creates the annotated tag and pushes the verified tag object without force. It prints the Actions and release URLs. It has no GitHub API or qualification responsibilities. Its runtime tools are Python, Git and OpenSSH. [Local app](../tools/ci/maintainer.py)

The protected upstream tag push authorizes the public transition after qualification. PRs and main pushes retain ordinary CI. Dispatches and version tags use the existing three native builders and fresh-runner verifiers. Only creation of the exact upstream v0.1.0 tag reaches the write-enabled job. Detached source, annotated tag, tag/workspace equality and upstream main ancestry are checked before selecting the release build. Trusted inputs include the reviewed workflow, protected tag, pinned actions and GitHub's artifact service. [Native jobs](../.github/workflows/native.yml) · [Source checks](../tools/ci/source.sh)

The publish job uses a temporary repository token with `contents: write` and `actions: read`. The native jobs have read-only contents permission. Downloaded programs run there. The publisher treats downloads as data, checks the exact file set and sorted manifest, and refuses an existing release or draft. Both before staging and before promotion it resolves the canonical workflow ID and verifies the active tag-push attempt, the six successful native jobs and successful checksum job. The eighth job is the running publisher itself. The handoff binds the five archive IDs, manifest ID and digest to this attempt. [CI workflow](../.github/workflows/ci.yml) · [Checksum collector](../tools/ci/candidate.py)

In the tagged implementation, staging recorded the annotated tag object, peeled SHA, run and attempt, artifact IDs, release ID and six asset IDs and digests. Before promotion, the publisher required an immediate REST lookup and download of its own receipt artifact. Promotion also required checks of the live tag, title, notes, draft classification and exact uploaded assets before the regular/latest PATCH. Subsequent checks covered public state, the latest pointer and all six anonymous downloads. [Tagged release helper](https://github.com/peerunlock/peerunlock/blob/v0.1.0/tools/ci/release.py) · [Same-job correction](#same-job-publication-receipt-correction)

## Package version and executable identity

Previously both Clap commands displayed `CARGO_PKG_VERSION`, so ordinary builds and the release were indistinguishable. The root Cargo workspace remains the canonical package version. Both commands now use one compile-time string from the shared core crate. The application protocol and matching-build policy are unchanged. [Workspace](../Cargo.toml) · [Build script](../crates/core/build.rs)

| Build source | Example display after the program name |
| --- | --- |
| Verified official tag push | `0.1.0` |
| Clean Git checkout, flake or branch candidate | `0.1.0-dev+g0123456789ab` |
| Dirty source with known base commit | `0.1.0-dev+g0123456789ab.dirty` |
| Archive or standalone import without revision | `0.1.0-dev+unknown` |
| Known dirty state without a usable base commit | `0.1.0-dev+unknown.dirty` |

Ordinary Cargo inspects the workspace's Git HEAD and porcelain status, including untracked files. Its build script resamples direct builds so an index change, checkout or new untracked file cannot silently reuse an old clean display. Resampling can rebuild first-party Cargo targets while external dependencies remain cached. Nix takes `rev` or `dirtyRev` from flake source metadata. Its dirty state describes the Git source Nix imported. Untracked files omitted from that source can still dirty a direct Cargo checkout. An all-zero revision is unavailable. A local checkout at a release tag and a dispatch on a tag both use development identification. An archive without reliable history cannot recover the release identity from a filename.

For the verified tag push, the native script selects the same flake outputs keyed by the full clean revision and exact workspace tag. The final Cargo derivation receives `PEERUNLOCK_BUILD_ID` explicitly. The build script accepts the matching tag and full revision for a release display. No Git lookup in a Nix build, clock, nearest-tag search, compilation-time download, VERSION file or lock change is involved. The flake module and installed and lab fixtures pass the identity through when reconstructing the daemon from filtered sources. Candidate filenames still use the existing tag or branch identifier. Archive evidence still includes the full Nix revision and checked output paths. The fresh runner independently derives the expected display from its checkout, event classification and full commit. [Flake](../flake.nix) · [Package recipe](../nix/rust-builds.nix) · [Native build](../tools/ci/build.sh)

## Build inputs and licensing

The changed executable inputs are the core build script and shared constant, the two Clap call sites, filtered workspace sources and final production environment. The release tag and full revision select the release form. Changing a clean revision, even for documentation, or crossing the clean/dirty boundary can invalidate final packages. Both Linux outputs still share one Cargo build. The Rust source filter, manifest-based dependency archives, Cargo flags, auditable wrapper, static linkage and Darwin fixup/signing path retain their existing roles. The identity is supplied after `buildDepsOnly`, so it does not key the release or development dependency archives. Crane's dummy source can change once when a workspace build-script target is added. Workspace tests consume the production CLI. Archives, initrds, systems, VM checks and the lab installer consume their selected production outputs. Actual derivation paths and native hashes require Nix.

The license derivation also takes the workspace crate sources and build recipe, so it must reproduce its notices for the new inputs. The licensing generator reviews `nix/rust-builds.nix`. Its SHA-256 changed from `f6455d0c8728264adba362da059e731b0954a3fd6b4990019d554896250ac9d8` to `4d427338f09dd9d657cc2dcf2b2059b6ec2943c92c2daeb2bdaa9b5b2c0273b0`. The recipe diff adds the identity argument and production environment field. No package, feature, native code selection or license source changed. Before updating that single reviewed input, the generator was run with a temporary proposed recipe digest, the actual frozen normal and non-proc-macro Cargo graphs, cached registry sources, pinned Rust library sources, hash-checked musl 1.2.6 and all hash-checked supplemental notices. It accepted the existing component selections and produced these previously approved document digests. The committed approvals were checked again after the update. [Licensing recipe](../nix/licenses/default.nix) · [Reviewed inputs and digests](../nix/licenses/reviewed.json)

| LICENSES.txt target | SHA-256 |
| --- | --- |
| x86_64 Linux | `d8af2b1dc839cc9e41df801c100c7bdc647d792865f7b5492d321059215015ce` |
| aarch64 Linux | `5aa1ee46c45a9cffb19fcf46d2baeee54a03f0a8f2a3e41494f2cda7f484f428` |
| aarch64 Darwin | `cd1c9f0d85d94a518c1637544aeac8366cac5ddc4b5d53dcfcf0e3c421ce385d` |

Review 31 dispatch **47541483198**, attempt **1**, verified five archives and the platform notices at `bf269e3d59756307f8d12809b5df871ba61f5821`. Its five executable hashes remain historical. Physical, hybrid, backend and Apple Silicon evidence carries forward within the original platform and behavioral limits. The pre-tag hashes are recorded below. The tag workflow will collect the release executable hashes and verify the publication files. [Candidate receipts](31-final-security-dependency-licensing.md#five-archive-receipts) · [Qualification limits](28-qualification-closure.md#release-handoff)

Earlier preparation also checked 96 repository-relative links and anchors, six versioned notes links and Bash syntax in 30 documentation blocks. Review of the previous local-promotion implementation passed 8 candidate and 16 publication/lifecycle fixtures. Those results describe the superseded workflow.

## Historical publication API observations

The independent review of `9c2ee5361ebcd95d8d5d264896e3c4e7f576a688` passed the original eight candidate and seven publication tests. The following read-only REST observations on 2026-12-05 informed the final workflow identity check.

| API field | Observed value |
| --- | --- |
| Workflow ID and path | Looking up PeerUnlock's `ci.yml` by filename returned numeric ID `433919456` and path `.github/workflows/ci.yml`. The main push for the reviewed commit returned the same `workflow_id` and bare `path`, `head_branch: main`, the full reviewed SHA and numeric `run_attempt: 1`. [Workflow](https://api.github.com/repos/peerunlock/peerunlock/actions/workflows/ci.yml) · [Main push](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47547662778) |
| Tag push and head SHA | PeerUnlock's 67 listed CI runs were main pushes or dispatches. In ripgrep's successful push for annotated tag `16.0.0`, `head_branch` was `16.0.0`, `path` was `.github/workflows/release.yml`, `workflow_id` was `772960` and `run_attempt` was `1`. Its `head_sha` matched the peeled commit `669cb4c755db20b26c3af3d923c042ae224c7496`. A bat push likewise reported the short, v-prefixed `v0.27.0` and bare `.github/workflows/CICD.yml`. [ripgrep run](https://api.github.com/repos/BurntSushi/ripgrep/actions/runs/45080355946) · [Annotated tag object](https://api.github.com/repos/BurntSushi/ripgrep/git/tags/68069f88a80c072663be2c3405aa0fc724d6a796) · [bat run](https://api.github.com/repos/sharkdp/bat/actions/runs/46120803830) |
| Reusable jobs and attempt | PeerUnlock dispatch `47541483198`, attempt `1`, returned six completed, successful jobs named `linux-x64 / build`, `linux-x64 / verify`, `linux-arm / build`, `linux-arm / verify`, `mac / build` and `mac / verify`, plus `checksums`. The earlier local-promotion design required a completed eighth job named `draft`. The final workflow verifies its prerequisites while `publish` is active. [Attempt jobs](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47541483198/attempts/1/jobs?per_page=100) |
| Actions artifact | Artifact `15942230762` had name `evidence-aarch64-darwin-47541483198-1`, size 8425 bytes, `expired: false` and digest `sha256:21fe3f7ef25696d3581b32c9a6b595687ec6120ad55dc4c593f9f6a255db48d6`. Its nested `workflow_run` supplied numeric ID `47541483198`, `head_branch: main` and `head_sha: bf269e3d59756307f8d12809b5df871ba61f5821`. The anonymous ZIP request returned HTTP 401. Byte-for-byte digest verification used the offline receipt fixture. [Artifact metadata](https://api.github.com/repos/peerunlock/peerunlock/actions/artifacts/15942230762) |

GitHub's workflow-run example includes `.github/workflows/build.yml@main`. The observed tag runs used bare paths. The publication helper now resolves the repository's `ci.yml`, checks its canonical path and requires the run's workflow ID to match. It accepts that exact path alone or with either exact tag suffix, `@v0.1.0` or `@refs/tags/v0.1.0`. Both suffixed forms were exercised with mocks. The earlier inspector also checked the completed run. The in-workflow publisher now checks the seven completed prerequisites in the active attempt, its receipt and the matching live tag object. [Workflow-run API](https://docs.github.com/en/rest/actions/workflow-runs#get-a-workflow-run) · [Workflow lookup by filename](https://docs.github.com/en/rest/actions/workflows#get-a-workflow)

The existing asset upload invocation is supported. GitHub CLI 2.106.1 sent the following request shape to a local Unix-socket capture using a synthetic `GH_TOKEN`. The capture verified the `uploads.github.com` host, release path and name query, POST method, authorization header, media type, byte count and exact binary input, including NUL and non-UTF-8 bytes. All requests to GitHub during this check were reads. Live draft staging and publication remain release-time checks. [CLI manual](https://cli.github.com/manual/gh_api) · [Release asset upload API](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset)

```sh
gh api --hostname github.com "https://uploads.github.com/repos/$repo/releases/$release_id/assets?name=$name" \
  -X POST -H 'Content-Type: application/octet-stream' -H "Content-Length: $size" --input "$file"
```

After the correction, `python3 -B nix/tests/candidate.py` passed 8/8, `python3 -B nix/tests/publication.py` passed 8/8 and `git diff --check` passed. The new regression rejects an unrelated workflow ID, a different workflow path, a branch suffix (including a same-named branch) and a different tag suffix before publication.

## Final correction validation

- On Linux, the locked offline Cargo workspace build and tests, formatting and all-target Clippy with warnings denied passed. All 85 top-level workspace tests and doctests passed. Both built commands printed `0.1.0-dev+gb53681203bcb.dirty` after the program name.
- The candidate suite passed 11 tests, including an incremental Cargo fixture that actually builds clean, dirty, unknown and explicit version inputs. It exercises both development executables, exact workspace/tag matching, tag dispatch rejection of release-marked bytes, and clean annotated source selection with mocked tag queries.
- The publication suite passed 13 tests using mocked Git and GitHub operations. Cases cover SSH-only authorization, refusal and repeat invocation, workflow permissions, canonical workflow and attempt identity, missing or failed prerequisites, immutable receipt identity, verified six-asset drafts, regular/latest promotion, interrupted upload, lost publication response and failed public downloads. Source attribution and archive checks used disposable files.
- The four license tests and 14 offline lab tests passed. The qualification wrapper tests passed 16 with one existing GNU cpio case skipped in the jail. Actionlint 1.7.12, ShellCheck 0.11.0, Bash syntax checks, the release app help and `git diff --check` passed. Only intent-to-add was used for the new build script.
- The jail run used no Nix evaluation, hosted run, KVM, physical deployment or GitHub mutation. Actual tagged native artifacts, GitHub API transitions and public downloads remain release-time observations.

## Final preflight

### Native dispatch and artifact receipts

GitHub CI run **47557083912**, attempt **1**, completed successfully on 5 December 2026 at 19:09:51 UTC. It was a manual dispatch on `main` at `99ab5762fb18347c2c837c3830eed2c9748d74ae`. The three build jobs, three fresh-runner verification jobs and checksum job passed. GitHub skipped publication as required for a dispatch. All three producer receipts identify a clean checkout, matching Cargo and flake locks, and package outputs present in the native check results. [Workflow attempt](https://github.com/peerunlock/peerunlock/actions/runs/47557083912/attempts/1) · [Job records](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47557083912/attempts/1/jobs) · [Artifact records](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47557083912/artifacts)

| Fresh native verifier | Verified CLI output | Verified daemon output |
| --- | --- | --- |
| [x86_64 Linux](https://github.com/peerunlock/peerunlock/actions/runs/47557083912/job/145792021858) | `peerunlock 0.1.0-dev+g99ab5762fb18` | `peerunlockd 0.1.0-dev+g99ab5762fb18` |
| [aarch64 Linux](https://github.com/peerunlock/peerunlock/actions/runs/47557083912/job/145791513817) | `peerunlock 0.1.0-dev+g99ab5762fb18` | `peerunlockd 0.1.0-dev+g99ab5762fb18` |
| [Apple Silicon](https://github.com/peerunlock/peerunlock/actions/runs/47557083912/job/145792378944) | `peerunlock 0.1.0-dev+g99ab5762fb18` | Client-only platform |

Each successful verification step executed the downloaded programs and required an exact `--version` match. It also hashed every extracted `LICENSES.txt` against the approved platform digest. The three values in the licensing table above match Review 31 and the checked-out approvals. [Verifier at this revision](https://github.com/peerunlock/peerunlock/blob/99ab5762fb18347c2c837c3830eed2c9748d74ae/tools/ci/candidate.py#L76-L147) · [Previously approved notices](31-final-security-dependency-licensing.md#notices-delivered-to-users)

| Download | GitHub artifact ID | Archive SHA-256 | Executable SHA-256 |
| --- | ---: | --- | --- |
| `peerunlock-99ab5762fb18-x86_64-linux-musl.tar.gz` | 15948542298 | `0ceec31003c5175ec854296d6115a31e77dffec1cf3bcd77924cea9696eb65d0` | `2cfdfb14db36f361c764dfe034e1bebae166960f5af730d6910b8cc75be2383d` |
| `peerunlockd-99ab5762fb18-x86_64-linux-musl.tar.gz` | 15948691768 | `12e8e3d84a272c840ae2d37d433fb085ba110e18630b52d56548dd6d4a7af84d` | `e990492948c4e0f5de9d3f0b8fee2a7500d3f4f18bb3c29f8e833bcf165ee3a1` |
| `peerunlock-99ab5762fb18-aarch64-linux-musl.tar.gz` | 15948018427 | `185c86d0bd94833de629d9cd4e4191c2a99769401e5622a8297a53918252ab35` | `d2f0e3a9c0f993e123a0673db7a1076ed01503aa602a3a2f45150bd096bd6a6a` |
| `peerunlockd-99ab5762fb18-aarch64-linux-musl.tar.gz` | 15948078153 | `8b17d00e27f5b8c81b5a39b0b6358d06001a826f15feab9af4b4b0c272e0da02` | `43e67f6b084a3165590af7d6b0d9056141492e7d7f9fe6abf86cacc6d8c26af8` |
| `peerunlock-99ab5762fb18-aarch64-darwin.zip` | 15948443656 | `d0fa9c3db418648070cc0a8dabf05de645c6c9381c3d4b78cb1927d16b16f994` | `842fd4eca8c21c325473746dd5b23ddd5c7c03d2c944424c03e45a0973bb92ef` |

| Producer evidence ZIP | GitHub artifact ID | Independently measured SHA-256 |
| --- | ---: | --- |
| `x86_64-linux` | 15948398362 | `dac90c7682bad1a6a02d317ca4cfb8f6394b4efed84cb9be89e796847d7150e5` |
| `aarch64-linux` | 15947399451 | `3b4192a937245d5c581acfb522d1b01fa08b13cdef93ac73d0eb41e928413e1d` |
| `aarch64-darwin` | 15948627233 | `d6b017345de3e97344cfea53a8a1c65f7c34cb6e59f3b05364e70a1f6f268bac` |

All three evidence ZIPs matched GitHub’s digests. Their producer receipts bind the five executable hashes to the archive IDs and digests above. Reconstructing the sorted five-row manifest from those receipts yielded 573 bytes and SHA-256 `d310030ff5a594aec5014233323213cef745907023fac2cda37480d81592f099`, matching GitHub’s `SHA256SUMS` artifact **15948189137**. Independent inspection also matched the Darwin ZIP, its executable and its notice to their expected hashes. For the four Linux tarballs, the public API exposed metadata and the anonymous download returned HTTP 401. The executable and notice checks for those tarballs come from the successful native verifiers.

### Advisory refresh on 5 December 2026

- **RustSec.** A fresh `cargo audit` 0.22.2 scan of the 374 locked packages used database revision `7720381ba9643c278c87f0a39c94c5e129d1522d` (1,617 advisories). It reported zero vulnerabilities and one unmaintained warning, RUSTSEC-2026-0543 for chrono 0.4.45. Review 31 traced chrono to a Windows-only dependency. All five current executable inventories exclude it and match their respective Review 31 inventories byte for byte. [Database snapshot](https://github.com/RustSec/advisory-db/tree/7720381ba9643c278c87f0a39c94c5e129d1522d) · [Chrono advisory](https://rustsec.org/advisories/RUSTSEC-2026-0543.html)
- **Transport and crypto.** The upstream Iroh and Noq advisory ranges end before the shipped 1.6.0 versions. The Rustls, WebPKI, AWS-LC and binding advisory feeds and release notes disclosed no new applicable blocker since Review 31. Its assessment of Rustls 0.23.46 and its exclusion of Neoverse V1/V2/V3 guests with masked SHA3 still apply. The Dalek, Tokio, Hyper and Reqwest advisory feeds also yielded no change to the disposition. [Iroh](https://github.com/n0-computer/iroh/security/advisories) · [Noq](https://github.com/n0-computer/noq/security/advisories) · [Rustls](https://github.com/rustls/rustls/security/advisories) · [WebPKI](https://github.com/rustls/webpki/security/advisories) · [AWS-LC](https://github.com/aws/aws-lc/security/advisories) · [Bindings](https://github.com/aws/aws-lc-rs/security/advisories) · [Version-specific assessment](31-final-security-dependency-licensing.md#4-dated-dependency-and-upstream-review)
- **Native runtime and host.** The Rust and musl advisories, musl maintainer list, systemd advisories, Linux 6.18.y updates and cryptsetup 2.8 release notes yielded no new blocker for the downloads. The locked host recipe selects cryptsetup 2.8.8. Deployed initrds require 2.8.9 or equivalent backports for the LUKS2 activation fixes, as the release notes specify. [Rust](https://github.com/rust-lang/rust/security/advisories) · [musl](https://musl.libc.org/releases.html) · [musl list](https://www.openwall.com/lists/musl/2026/12/) · [systemd](https://github.com/systemd/systemd/security/advisories) · [Kernel](https://cdn.kernel.org/pub/linux/kernel/v6.x/ChangeLog-6.18.66) · [cryptsetup](https://www.kernel.org/pub/linux/utils/cryptsetup/v2.8/v2.8.9-ReleaseNotes) · [Deployment limits](../docs/releases/v0.1.0.md#deployment-limits)

### Qualification and tag decision

The maintainer confirmed a successful comprehensive `nix flake check -L` following the reviewed commit. The locked Nixpkgs revision is `78cc855faf4382e44b781c23bf9f456b924ef0e2`. This records the maintainer’s result for the primary gate, including its Linux VM checks. The hosted run supplies separate native build and execution evidence. This preflight reused the successful builds and tests.

The maintainer also confirmed that `nix run .#qualify -- run stable-26.11 --confirm-release` passed, completing published NixOS 26.11 qualification for this preflight. The confirmation supplied the command and result. The stable run’s resolved Nixpkgs SHA and release artifact URL remain unrecorded. [Release procedure](../docs/RELEASING.md#before-authorizing-the-tag)

The advisory and notice reviews identified no blocker for the five candidate downloads within the documented platform limits. Upstream `main` still pointed at the reviewed commit when checked. The local and upstream tag listings had no `v0.1.0`, and the public releases list was empty. The maintainer owns the tag decision. An authorized tag push will produce its own bare `0.1.0` executable receipts, manifest and public download verification. Those results belong to the tag attempt. [Publication and recovery](../docs/RELEASING.md)

## Final publication and manual recovery

The upstream annotated tag `v0.1.0` resolves to tag object `d1340344ad8dafff8c842038a79f5063fd2380b5` and commit `959981f267f26ac5c98270a6385e4d427caff89d`. Both match the receipt and the local tag. Tag-push run **47574276591**, attempt **1**, passed three native builds, three fresh-runner verifications and the checksum job. The publisher staged and verified the six assets and uploaded its recovery receipt. The promotion step failed and Actions skipped anonymous download verification. The public job record identifies the failed step but supplies no underlying REST error. [Tag ref](https://api.github.com/repos/peerunlock/peerunlock/git/ref/tags/v0.1.0) · [Tag object](https://api.github.com/repos/peerunlock/peerunlock/git/tags/d1340344ad8dafff8c842038a79f5063fd2380b5) · [Publisher job](https://github.com/peerunlock/peerunlock/actions/runs/47574276591/job/145846468201)

The maintainer confirmed verification of the upstream tag, the draft manifest and all five archives before manually publishing the existing draft. GitHub records publication at **2026-12-05 22:19:14 UTC**. Independent anonymous reads of the tag release and latest-release endpoints both returned ID **470693603**, tag `v0.1.0`, `draft=false` and `prerelease=false`. The public title matched the tagged source and the notes matched after normalizing CRLF line endings. All six assets were in the uploaded state with the IDs and digests in the original receipt. [Public release](https://github.com/peerunlock/peerunlock/releases/tag/v0.1.0) · [Release by tag](https://api.github.com/repos/peerunlock/peerunlock/releases/tags/v0.1.0) · [Latest release](https://api.github.com/repos/peerunlock/peerunlock/releases/latest)

The recovered `draft-47574276591-1` ZIP (artifact **15955422886**, 680 bytes) matched GitHub’s recorded SHA-256 `c956dd84327f28ae2395d0e31e7665a5dffb9a3f49d74ab7e8330fbfa228a7a0`. Its sole member was the original 1,056-byte `draft.json`, SHA-256 `0bfde14d6de5ff22a3dfb0b1e99769c1066fff0ff9d4a3830fc0c42c0ad67019`, measured at recovery. The release helper’s `verify-downloads` command used this JSON to verify six fresh anonymous HTTPS downloads, including the manifest’s own digest and its exact sorted contents. A separate check matched the maintainer’s local copies and the tag run’s six input artifacts to the same receipt. [Receipt artifact metadata](https://api.github.com/repos/peerunlock/peerunlock/actions/artifacts/15955422886) · [Run artifacts](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47574276591/artifacts)

| Verified public download | Actions input ID | Release asset ID | SHA-256 |
| --- | ---: | ---: | --- |
| `SHA256SUMS` | 15955268258 | 838433760 | `234de839167aa1ce35a2accbbd5467550db346a4d2d3e9b5e547265470fd0e54` |
| `peerunlock-v0.1.0-aarch64-darwin.zip` | 15955727684 | 838433494 | `2b515a5743b83f9ee3937c64f6a96c4c9723c4ef2b92fb3631fe99c1afc02783` |
| `peerunlock-v0.1.0-aarch64-linux-musl.tar.gz` | 15955822049 | 838433537 | `66688b2518182ee26bae0844833801067b85acb15b8dc625669dfa39b24f72ce` |
| `peerunlock-v0.1.0-x86_64-linux-musl.tar.gz` | 15955373485 | 838433593 | `87f874faabdaa03ddfee1f7b3175941fe90c7dd42ae1b05054c9efd27710f6ad` |
| `peerunlockd-v0.1.0-aarch64-linux-musl.tar.gz` | 15955627383 | 838433657 | `8452bb9b2371eb01c0e72ad34c66e17f5b5478e1515ccd22473a6d4bb3816f23` |
| `peerunlockd-v0.1.0-x86_64-linux-musl.tar.gz` | 15956175985 | 838433716 | `81b4e21b712f76ccc5004489e797ed8cf67c7aea7e1d8ab8c08dd8a0038ba907` |

The five executables in the receipt-matched archives had the following digests. Each archived `LICENSES.txt` matched its platform’s approved digest above. The tag attempt’s fresh native verifiers checked the release version on their respective platforms. The closure inspection hashed archive members without executing them. [Native job results](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47574276591/attempts/1/jobs)

| Program | Platform | Executable SHA-256 |
| --- | --- | --- |
| `peerunlock` | `aarch64-darwin` | `112295a7079a428e728c82c64a1c01a3e3254aeb85d79d199fb171d117901d4b` |
| `peerunlock` | `aarch64-linux` | `56e65d4a094810ab8d1ed65d5aea4fb14bdcb96200c2004af8ff965d05228bc8` |
| `peerunlock` | `x86_64-linux` | `87acf628231152c9b3bf6919dc6652cff839ae1133e82540ed6f06f1fd4209df` |
| `peerunlockd` | `aarch64-linux` | `642679f6e1dc27679cfa377b7e5f28a36b4324e906265de3f04673772cd42510` |
| `peerunlockd` | `x86_64-linux` | `9b67193b63a0cf388c15243e1aeeb4e2cc597c6ba9f7a8685296638cb08f72ed` |

## Same-job publication receipt correction

The proposed correction uses the SHA-256 of the verified JSON bytes emitted by staging. Promotion requires a successful receipt upload, a positive artifact ID and a ZIP digest. The job summary records both the recovery artifact identity and the separate local JSON digest. The publisher hashes and parses the same local bytes, then checks the workflow attempt, six input artifact IDs, tag, release state and live asset identities and digests before issuing the PATCH. The artifact service retains the ZIP for recovery. The same-job path performs no receipt artifact lookup or download. [Workflow](../.github/workflows/ci.yml) · [Release helper](../tools/ci/release.py) · [Release procedure](../docs/RELEASING.md)

Local regression results were **15/15 publication tests** and **11/11 candidate tests**. Actionlint 1.7.12 passed on the publication workflow, and `git diff --check` passed. The publication fixtures exercise failed and skipped receipt uploads, missing or malformed recovery outputs, changed local JSON bytes, changed live drafts and anonymous download failures. The v0.1.0 tag attempt ran the original publisher. Validation of the proposed change used the offline publication fixtures. [Publication tests](../nix/tests/publication.py)
