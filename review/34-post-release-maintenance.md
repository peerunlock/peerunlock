# Review 34 — Post-release maintenance

v0.1.1 is prepared for maintainer qualification. v0.1.0 was published from
`959981f267f26ac5c98270a6385e4d427caff89d` after the maintainer recovered
the verified draft. The five public archives and their manifest were verified.
The same-job receipt correction at `a0924c25b7796926856bf33955f2fe92a19585c8`
was accepted after that release. Exercising it through automatic promotion
and public download verification is the live objective for v0.1.1.
[v0.1.0 publication evidence](33-release-preparation.md#final-publication-and-manual-recovery) · [v0.1.1 release notes](../docs/releases/v0.1.1.md)

## Release authorization

The regular release tag is `v` plus the exact `workspace.package.version`
from the reviewed checkout. The maintainer command checks the release notes
for that tag, upstream main ancestry and tag availability, then rechecks the
confirmed version and revision before pushing the annotated object over SSH.
Local qualification is a separate maintainer gate. GitHub API access for
publication uses the temporary token in CI. [Release procedure](../docs/RELEASING.md)

The read-only checksum job emits the full release ref only for a newly created,
unforced upstream tag push. The ref must match Cargo, and the annotation must
name that tag and point directly to the reviewed commit on upstream main.
The write-enabled job requires the same push event and exact ref output.
Branch pushes, pull requests, dispatches and prerelease candidates cannot
authorize publication. The publisher independently reads Cargo for the tag,
notes, archive names and download URLs. [Workflow](../.github/workflows/ci.yml) · [Source check](../tools/ci/source.sh)

Before staging and again before promotion, the publisher checks the live
upstream tag object and peeled revision, the canonical workflow and active
attempt, and seven successful prerequisite jobs. The five archive IDs and
manifest ID must be distinct and bound to that attempt. Promotion verifies
the local staged JSON digest after a successful recovery artifact upload,
then checks the exact draft and its six live asset IDs and digests. The
workflow checks the regular/latest release and downloads all six public
files anonymously. [Publisher](../tools/ci/release.py)

## Version, licensing and documentation

Cargo regenerated the lockfile offline. Comparing parsed manifests and lock
records with the accepted revision found only the root workspace version and
the versions of its four local packages changed from 0.1.0 to 0.1.1.
Dependency versions, checksums, features, flake inputs and production recipes
match the prior revision. Remote unlocking has no functional changes.

The two changed reviewed input hashes are `3ad05dc2dc020ddcabb31bfffd785a1073fdd9d1791a37bbe60b85a0e5be1b74`
for Cargo.toml and `553e3dea9e0240f0fde10a2c9a03c435b0713a9d7669c1adb4c557211f93e6df`
for Cargo.lock. Every other reviewed input matched, including the expected
absence of local Cargo configuration. [Reviewed approvals](../nix/licenses/reviewed.json)

For each target, the licensing generator accepted both frozen production trees
(with and without proc macros), cached crate sources, the pinned Rust library
sources, hash-checked supplemental notices and the reviewed musl source for
Linux. Using the original runtime catalog reproduced all three v0.1.0 notice
digests. The new catalog labels the project's MIT and Apache grants
`PeerUnlock` across releases. Each proposed document matched its approved
predecessor byte for byte after substituting those two label lines. All
license bodies, copyright notices and third-party component associations
were preserved. A final run enforced the updated approvals. [Catalog](../nix/licenses/runtime.txt) · [Previous digests](33-release-preparation.md#build-inputs-and-licensing)

| LICENSES.txt target | Verified SHA-256 |
| --- | --- |
| x86_64 Linux | `d30035ade62ad4f39f31159c7a919f09ad33cee8494f8cdf01e6a5e092361d24` |
| aarch64 Linux | `865b7cfa48a8d9a60f911d17ac64084f007f5fa1bc2749c3ee21a884a98188d3` |
| aarch64 Darwin | `9d4950882ba57c5c1daec119c304d6dae7f39770284bca2d6a4ecf4b33d27ded` |

The design principles preserve operator choice, first-class desktop and laptop
clients, optional notifications independent of the unlocking device, and local
recovery. The roadmap records v0.1.0 completion and the next priorities
across releases. [Design principles](../docs/PRINCIPLES.md) · [Roadmap](../ROADMAP.md#current-priorities)

## Validation

| Check run in the jail | Result |
| --- | --- |
| `python3 -B nix/tests/candidate.py` | 11 passed. Includes five synthetic archive downloads, version display across successive workspace versions, exact ref selection and rejection of mismatched annotations. |
| `python3 -B nix/tests/publication.py` | 17 passed. Mock Git and GitHub exercised successive v0.1.1 and v0.1.2 releases with a prior public release present. Cases include stale tags, unauthorized events, wrong workflows, failed jobs, mixed attempts, modified receipts and changed assets. |
| `python3 -B nix/tests/licenses.py` | 4 passed, including workspace version changes and rejected input, graph or notice changes. |
| Locked offline Cargo workspace build, tests and doctests, all-target Clippy with warnings denied, and formatting | Passed on x86_64 Linux. Both executables reported `0.1.1-dev+ga0924c25b779.dirty`. |
| Actionlint 1.7.12 on both workflows, Bash syntax for the source check, release command help and `git diff --check` | Passed. |

Neither Nix qualification level ran in the jail. Before authorizing the
reviewed release, the maintainer runs the comprehensive `nix flake check -L`
and the published-stable gate `nix run .#qualify -- run stable-26.11 --confirm-release`
on the native qualification host and records the revisions and results.
For package or archive diagnosis on Linux, use
`nix build --no-link .#peerunlock .#peerunlockd .#candidate-archive`.
The existing physical and Secure Boot qualification limits still apply.
This maintenance work required no repeat physical deployment.

The historical release notes match the tagged v0.1.0 file. The local annotated
tag still resolves to object `d1340344ad8dafff8c842038a79f5063fd2380b5`.
The 111 repository-relative links in the ten changed Markdown files and the
rendered v0.1.1 release title and links passed local checks.

Live tagged native builds, automated staging and promotion, and anonymous
verification of the published v0.1.1 downloads remain pending. The maintainer
authorizes that lifecycle with `nix run .#release` once release preflight
is complete. Retain the attempt, receipt, six asset identities and public
download results with the release record. [Release procedure](../docs/RELEASING.md)
