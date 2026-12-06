# Review 37 — Installing official release binaries through Nix

**Closed.** The maintainer accepted recommendation F and the simplified binary distribution implementation. The official distribution repository is named `peerunlock/peerunlock-nixos`. It consumes published application releases, initially v0.1.1, and imports the NixOS module and helpers from the matching raw release source. Its main branch tracks reviewed adoptions. Immutable distribution tags start at `v0.1.1`. The application repository retains ownership of implementation, provisioning, source builds, qualification and releases.

The maintainer accepted the simplified installer at distribution commit `21641d1f472538c476a41d125f1dad43f21538b9`. The published distribution tag is `v0.1.1`. [Final closure](#final-closure)

## 1. Starting point and inspected inputs

On 6 December 2026, before creating this report, `HEAD`, local `main` and `origin/main` resolved to **`95c9e868246e3e86c7b1e2204a9873fb78cdcec9`**. `git status --porcelain=v1 --branch` printed only `## main...origin/main`. The index and working tree were clean. Review 36 had closed. The diff from the v0.1.1 commit to this checkout contains only guidance, documentation and Reviews 35–36. The flake, lock, module, Rust sources, archive recipe and release workflows are identical across those revisions. [Starting tree](https://github.com/peerunlock/peerunlock/tree/95c9e868246e3e86c7b1e2204a9873fb78cdcec9) · [Revision comparison](https://github.com/peerunlock/peerunlock/compare/33156ce712742e5de07cf8ff41c32e9747255601...95c9e868246e3e86c7b1e2204a9873fb78cdcec9)

| Inputs | Contract used in this investigation |
| --- | --- |
| [AGENTS.md](../AGENTS.md), [contributor qualification](../CONTRIBUTING.md#maintainer-qualification), [roadmap](../ROADMAP.md), [principles](../docs/PRINCIPLES.md), [Review 36](36-limine-secure-boot.md) | Change-based qualification, application ownership of boot integration, independent console recovery and the approved provisioning boundary. A separate packaging repository would be a deliberate distribution decision. |
| [Install policy](../README.md#install-and-configure), [Linux](../docs/guides/LINUX.md), [macOS](../docs/guides/MACOS.md), [NixOS](../docs/guides/NIXOS.md), [quickstart](../docs/guides/QUICKSTART.md), [technical guide](../docs/NIXOS.md) | Match client and booted daemon releases. Development peers use matching source revisions. Installation, enrollment and boot activation are separate operations. |
| [Review 20](20-static-linux-linking.md), [27](27-native-nix-ci.md), [28](28-qualification-closure.md), [31](31-final-security-dependency-licensing.md) | Static Linux closure, fresh native verification and qualification limits. Review 31 superseded the earlier two-license-file layout with one consolidated, platform-specific notice. |
| [Release procedure](../docs/RELEASING.md), [v0.1.1 notes](../docs/releases/v0.1.1.md), [Review 33](33-release-preparation.md), [34](34-post-release-maintenance.md), [35](35-nixpkgs-baseline-assessment.md) | Official identity and tag authority, same-attempt publication, notice approval and reuse of applicable evidence. The public tag run below supplies the publication evidence that was still pending in Review 34. |
| [Application lock](../flake.lock), [package selector](../nix/package.nix), [Rust derivations](../nix/rust-builds.nix), [archive derivation](../nix/candidate-archive.nix), [assembler](../nix/tools/candidate-archive.py) | The release used Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2` and Crane `95e62def851e9d650f0eab63cb4f59a3306e20bd`. Source and release packaging have different consumers. |

## 2. Observed release and package contract

**Public release.** The local annotated tag object `8a85a52bef78df75230e2cad533cf7131767a7e4` and the public Git tag API both identify commit **`33156ce712742e5de07cf8ff41c32e9747255601`**. GitHub reports the tag as unsigned. Release **470817315** was published at **2026-12-06 02:00:44 UTC**, regular and latest at inspection. Tagged run **47595244446**, attempt **1**, succeeded in all eight jobs, including three native builds, three fresh verifiers, checksums and publication. [Tag object](https://api.github.com/repos/peerunlock/peerunlock/git/tags/8a85a52bef78df75230e2cad533cf7131767a7e4) · [Release and six uploaded assets](https://api.github.com/repos/peerunlock/peerunlock/releases/470817315) · [Attempt and jobs](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47595244446/attempts/1/jobs)

Downloaded the five archives and `SHA256SUMS` anonymously from the release's version-specific download URLs, outside the checkout. Computed SHA-256 on the downloaded bytes, compared sizes and digests to the release API, and ran `sha256sum -c SHA256SUMS` (five OK). All six digests also agree with the tagged Actions artifact listing. The 543-byte manifest itself hashed to `40f641885794b9eacd5530b96d970de4fb485a37201058a3abbcb3e626b090c5`. GitHub's generated source snapshots are separate. [Release downloads](https://github.com/peerunlock/peerunlock/releases/tag/v0.1.1) · [Published manifest](https://github.com/peerunlock/peerunlock/releases/download/v0.1.1/SHA256SUMS) · [Tagged artifact digests](https://api.github.com/repos/peerunlock/peerunlock/actions/runs/47595244446/artifacts)

| Official archive | SHA-256 of archive, flat file | SHA-256 of executable member |
| --- | --- | --- |
| `peerunlock-v0.1.1-x86_64-linux-musl.tar.gz` | `0270e75201d1342f62b06da61a6c77801e4111539cd70d122c670ab1aae472c5` | `c69c994ae6e752f2e45191329abd815359842b6ddd9315f7892a87eecbcfa466` |
| `peerunlockd-v0.1.1-x86_64-linux-musl.tar.gz` | `57bf54e64da9c7a48a96e996589d4265b7e7b78662a67070b2330555de398864` | `adb0ba043302a4c18d17a99ee579df734ce72bbfa89c2d829d0ced564cca925a` |
| `peerunlock-v0.1.1-aarch64-linux-musl.tar.gz` | `cbc6fb70564b5c34d582c4a1d4be41ac19c0db51af43861b7100fa227f4c9474` | `d9fb28a1f95cf2caf3d90e2858c3fa47c5239013687346aecf6f268d67ccbfce` |
| `peerunlockd-v0.1.1-aarch64-linux-musl.tar.gz` | `be9fce7aaa72b6f12009d33a4cd33f1609c04c27210760c5aff04c8ed4d20b8f` | `178859c652bef6ea86bb36212b38267168aa70bd1041decba09bee1d4a1f9403` |
| `peerunlock-v0.1.1-aarch64-darwin.zip` | `023117fdb62fb1dd85a77f4769d10177a58e42b0e708e74223aa91d5267b1db2` | `c96ef535bb86be045b7e497421f595be5d3867bf2abe82082abcfbf0a7d5d970` |

Every archive has exactly two regular files at the root. The first is `peerunlock` or `peerunlockd` (0755), the second is `LICENSES.txt` (0644). Checked tar member types and ZIP Unix attributes, hashed the uncompressed members, and matched each notice to the approval in the tagged source. The Linux client and daemon on each architecture have identical notices. Each complete text covers the project's MIT-or-Apache-2.0 choice and the applicable third-party licenses and attributions. [Tagged notice digests](https://github.com/peerunlock/peerunlock/blob/33156ce712742e5de07cf8ff41c32e9747255601/nix/licenses/reviewed.json) · [Notice contents and grants](31-final-security-dependency-licensing.md#notices-delivered-to-users)

| Nix system | Notice bytes | SHA-256 of complete `LICENSES.txt` |
| --- | ---: | --- |
| `x86_64-linux` | 551065 | `d30035ade62ad4f39f31159c7a919f09ad33cee8494f8cdf01e6a5e092361d24` |
| `aarch64-linux` | 548450 | `865b7cfa48a8d9a60f911d17ac64084f007f5fa1bc2749c3ee21a884a98188d3` |
| `aarch64-darwin` | 470682 | `9d4950882ba57c5c1daec119c304d6dae7f39770284bca2d6a4ecf4b33d27ded` |

**Execution and inspection.** Both extracted x86_64 programs ran locally with `--version`, printing exactly `peerunlock 0.1.1` and `peerunlockd 0.1.1`. For ARM Linux the successful tagged verifier required those same two lines, and for Darwin it required `peerunlock 0.1.1` and successful strict Apple signature verification. Local `readelf -Whld` inspection found x86-64 static PIE and AArch64 ELF executables with neither `PT_INTERP` nor `DT_NEEDED`. The ZIP executable has a thin arm64 Mach-O header, macOS minimum 14.0, SDK 14.4 and an embedded CodeDirectory with the ad-hoc flag. Native ARM execution and Darwin signature verification here are evidence from CI. Existing exclusions include ARM Linux Neoverse V1/V2/V3 guests masking SHA3, unqualified ARM encrypted boot and physical servers, Intel macOS, and unqualified older macOS releases. [Tagged native verifier](https://github.com/peerunlock/peerunlock/blob/33156ce712742e5de07cf8ff41c32e9747255601/tools/ci/candidate.py#L127-L144) · [Supported configurations](../docs/releases/v0.1.0.md) · [Apple Silicon guide](../docs/guides/MACOS.md)

**Application flake.** `packages.<system>.default` selects the source-built client. `peerunlock` and Linux `peerunlockd` select separate outputs of one Crane production derivation. The Linux root check explicitly requires equal `drvPath` and different `outPath`. Cargo vendoring, compiled dependency archives, AWS-LC, linker inspection and final fixups belong to this recipe. Ordinary builds, even a normal flake install at the application tag, use a development display identity (for that clean tag, `0.1.1-dev+g33156ce71274`). Tagged CI selects `lib.releaseFor.<full-sha>."v0.1.1"` after authorizing the event. Candidate assembly copies each qualified executable with the generated notice, and CI gives that archive its public filename. Replacing the ordinary packages with archive fetches would break the shared-derivation assertion and make release assembly depend on its own downloads. [Flake outputs and checks](../flake.nix) · [Build identity](../crates/core/build.rs) · [Tag guard](../tools/ci/source.sh) · [Build and archive handoff](../tools/ci/build.sh)

**Module consumption.** Source inspection supports a minimal derivation. The `types.package` option defaults to a daemon built with the importing host's `pkgs`. The module constructs `${cfg.package}/bin/peerunlockd`, places that path and the host requester in `boot.initrd.systemd.storePaths`, and uses the same executable in `ExecStart`. It reads no Crane attribute, named `daemon` output, sibling client or build receipt. An explicit package definition overrides the lazy source default. The guide's enrollment commands also use only the configured package's `bin/peerunlockd`. The existing module fixture can take `daemonOverride`, compares the packed daemon bytes, and checks both service arguments and host requester. The option therefore accepts this layout by inspection. The maintainer subsequently exercised the binary package on the physical server. [Option](https://github.com/peerunlock/peerunlock/blob/33156ce712742e5de07cf8ff41c32e9747255601/nix/modules/peerunlock.nix#L162-L170) · [Store paths and service](https://github.com/peerunlock/peerunlock/blob/33156ce712742e5de07cf8ff41c32e9747255601/nix/modules/peerunlock.nix#L232-L260) · [Module fixture](../nix/tests/initrd-module.nix) · [Server guide](../docs/guides/NIXOS.md)

## 3. Distribution architectures

All archive-based options can use the same five flat hashes. The alternatives differ in which ref the consumer updates, where the module comes from and what Nix must realize to install a single package.

| Architecture | What a consumer update selects | Costs, module pairing and disposition |
| --- | --- | --- |
| **A. Binary outputs on application main** | A lock pins a development commit and the release named in its manifest. Updating main can change development code, module, locks and tooling while leaving the packaged application version unchanged. | Smallest initial diff. Add `peerunlock-bin` and `peerunlockd-bin` alongside current names. Lazy independent recipes can avoid realizing Rust despite the Crane lock node. To guarantee pairing, import the module from the manifest's release commit or expose a distinct release-module adapter. An exact packaging commit works, but main is a poor release-only update stream. |
| **B. Application repository, packaging tags** | `github:peerunlock/peerunlock/nix-v0.1.1` selects one ref. Updating its lock resolves that same ref. Nix does not enumerate tags, compare semvers, or switch it to `nix-v0.1.2`. The consumer edits the URL for each upgrade. | Viable manual pins. Tag a reviewed post-publication commit based on the released module, or explicitly pin the module source. Tagging arbitrary main after module development risks mismatch. Adding outputs to the full flake retains its development input graph. A bare `nix-v*` tag misses the existing push filter `v[0-9]*` and creates no GitHub Release or latest pointer. Leave the application tag guard, authorization command and publisher alone. |
| **C. Distribution branch or subflake in the application repository** | An explicit branch such as `github:peerunlock/peerunlock/nix-packages` tracks reviewed packaging commits if maintained for that purpose. Immutable `nix-v*` pins are optional. A subflake on main (e.g. `?dir=distribution`) still resolves main's revision on update. | A branch with a lightweight root flake and a raw, pinned module source can match the proposed dependency graph. No second repository to administer. It adds a long-lived packaging base for reviews, shared tag naming/rules and branch-specific CI handling. A branch carrying application snapshots also needs discipline to sync exactly the release's module and helpers. A subflake reduces declared inputs but shares repository fetches and development cadence. |
| **D. Trusted binary cache of source outputs** | A lock selects an exact derivation. Substitution works when its output path exists in an available trusted cache. Changing Nixpkgs, overlays, source revision or build identity can yield a miss and a local Rust build. | Useful for accelerating development, where CI builds these derivations anyway. Even a hit on the ordinary tagged source package returns a development executable. To serve the official bytes, cache the authorized release view and supply the consolidated notices assembled separately. Requires publishing and retaining store objects, hosting/storage/bandwidth, upload credentials and cache signing/key rotation. Consumers configure a substituter and trust its key. Host-package defaults and consumers' `follows` choices can defeat hits. Archive fetching already solves this installation problem across package sets. [Nix cache trust](https://nix.dev/guides/recipes/add-binary-cache.html) |
| **E. Standalone versioned expression in a consumer or Nixpkgs** | A consumer can use `callPackage` on a pinned expression. A Nixpkgs submission would follow the downstream channel and lock. | Fixed-output fetching and a per-system table are established patterns worth reusing. Local copies duplicate review and module pairing. A downstream submission adds a second adoption cadence. Making each release archive a flake would change its published layout and still require choosing a ref for updates. [Nixpkgs per-system binary example](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/by-name/bu/bun/package.nix) |
| **F. Dedicated distribution repository** | Its default branch contains approved packaging only. `nix flake update peerunlockDist` discovers the newest approved branch commit. `github:peerunlock/peerunlock-nixos/v0.1.1` or its full commit selects one packaging snapshot. | Ordinary package names, namespace and packaging-only reviews/checks. Its two inputs are locked Nixpkgs and the exact application source declared with `flake = false` for the module. No Crane node or copied module. Adds repository access control, review ownership, one lock and docs to maintain. One human-reviewed commit per adoption suffices, without cross-repository tokens or automation. **Recommended.** |

The branch and separate repository offer equally reproducible packages and equally good branch-based updates. Prefer F because both the default URL and the ordinary version tags have the meaning a package consumer expects, and the application CI never sees a packaging PR or tag. If maintaining a second repository is the deciding cost, choose C with the same recipe and module import. Tags alone solve explicit selection, but leave each consumer responsible for discovering the next version. [Nix flake references and locks](https://nix.dev/manual/nix/2.34/command-ref/new-cli/nix3-flake) · [Named-input updates](https://nix.dev/manual/nix/2.34/command-ref/new-cli/nix3-flake-update) · [Existing workflow triggers](../.github/workflows/ci.yml)

## 4. Versioning and consumer interface

In the examples, `peerunlockDist` is an output argument of the consumer flake. The repository name and tag convention are approved. With the following input, the consumer's committed `flake.lock` pins the packaging revision and source hashes until an intentional update.

```nix
inputs.peerunlockDist.url = "github:peerunlock/peerunlock-nixos";
```

**Install only the client on NixOS.** Add this module to the existing host's `nixosSystem.modules` list within the scope of `peerunlockDist`.

```nix
({ pkgs, ... }: {
  environment.systemPackages = [
    peerunlockDist.packages.${pkgs.stdenv.hostPlatform.system}.peerunlock
  ];
})
```

**Install only the client with Home Manager.** Use this module in the existing Home Manager configuration's modules list in the same flake scope. The existing `home.packages` option provides client installation without a new Home Manager input or module.

```nix
({ pkgs, ... }: {
  home.packages = [
    peerunlockDist.packages.${pkgs.stdenv.hostPlatform.system}.peerunlock
  ];
})
```

**Temporary use and profile install.** These direct commands select the approved distribution tag independently of any host flake lock. Profiles persist across shells. `meta.mainProgram` allows `nix run` to use the package directly. [Nix run lookup](https://nix.dev/manual/nix/2.34/command-ref/new-cli/nix3-run) · [Profile add](https://nix.dev/manual/nix/2.34/command-ref/new-cli/nix3-profile-add.html)

```sh
nix shell github:peerunlock/peerunlock-nixos/v0.1.1#peerunlock --command peerunlock --version
nix run github:peerunlock/peerunlock-nixos/v0.1.1#peerunlock -- --version
nix profile add github:peerunlock/peerunlock-nixos/v0.1.1#peerunlock
```

**Daemon only.** On Linux, selecting `#peerunlockd` the same way installs or runs just that package. For deployment, import the distribution module into the already configured server. The example sets the option explicitly. Omitting the assignment selects the same daemon through the adapter's default.

```nix
modules = [
  ./configuration.nix
  peerunlockDist.nixosModules.default
  ({ pkgs, ... }: {
    boot.initrd.services.peerunlock.package =
      peerunlockDist.packages.${pkgs.stdenv.hostPlatform.system}.peerunlockd;
  })
];
```

Use the adapter as the single PeerUnlock module import. The existing guide supplies `enable`, target, verified public peers, networking, identity provisioning and local console recovery. Installing a profile package alone does not install an initrd service. For a release deployment, select the same approved version on the client and the server and boot the intended generation. The host still selects the kernel, initrd systemd and cryptsetup. [Server setup](../docs/guides/NIXOS.md) · [Host compatibility](../docs/SYSTEMD.md#host-compatibility)

**Update, pin and roll back.** For the default-branch input run `nix flake update peerunlockDist` in the consumer repository, review the new packaging commit, manifest version and lock diff, then deploy the reviewed lock to the client and server. A full `nix flake update` also updates other eligible inputs. An upstream application release becomes discoverable this way **only after** packaging main adopts it. A packaging correction may advance the lock with the same application version.

For an explicit pin, set `inputs.peerunlockDist.url = "github:peerunlock/peerunlock-nixos/v0.1.1";` and lock it. To move to a future approved `v0.1.2`, edit the ref to `v0.1.2` and update that input. Restore the earlier input declaration and lock for an exact rollback, or pin the earlier distribution commit in the URL. If the profile was installed directly, a branch-based entry can use `nix profile upgrade` with its name from `nix profile list`. A tag-based entry needs explicit selection of the new tag. `nix profile rollback` restores the prior retained profile generation. Coordinate the booted daemon and clients, and review old generations for obsolete identities or revoked peers before use. [Profile generations](https://nix.dev/manual/nix/2.34/command-ref/new-cli/nix3-profile) · [Installation and rotation](../docs/NIXOS.md#installation-and-rotation)

## 5. Package implementation

Each independent `stdenvNoCC` derivation selects one program and system from `release.nix`. It fetches the version-specific official archive with `fetchurl` and the reviewed flat SHA-256. The install phase streams the expected executable and `LICENSES.txt` with GNU tar/gzip on Linux or unzip on Darwin. After both member hashes match, it installs them under `bin/<program>` and `share/licenses/<program>/LICENSES.txt` with modes 0755 and 0644. Nix canonicalizes the store permissions while preserving the executable bit. The install-only phase preserves the release bytes, including the embedded Apple signature. Each Linux output requires an empty set of store references.

The flake exports the five supported program/system pairs and selects the client as each system's default. Package metadata includes the executable's `mainProgram`, supported platforms, project licenses and binary provenance. The recipe rejects an unavailable pair. Its build inputs cover archive fetching and installation. Qualification tools belong to the separate checks.

The raw module input deliberately uses the readable application tag, `github:peerunlock/peerunlock/v0.1.1`, with `flake = false`. The committed distribution lock supplies the exact revision and NAR hash. During adoption the maintainer verifies the locked revision against the official peeled tag. The adapter imports the module from that tree and uses `lib.mkDefault` to select the matching prebuilt daemon. Ordinary host package assignments override it. The module's provisioning helpers resolve relative to the same locked source.

## 6. Release lifecycle and metadata maintenance

The application repository publishes the archives and their manifest through its tagged workflow. After publication, the distribution maintainer updates the version and reviewed hashes, pins the module to the released application source, runs the ordinary distribution check and tags the reviewed distribution commit on `main`. A packaging-only correction can advance `main` while the existing distribution tag stays fixed. [Application release and handoff](../docs/RELEASING.md#adopt-the-published-release-in-the-distribution-repository) · [Distribution adoption procedure](https://github.com/peerunlock/peerunlock-nixos/blob/main/CONTRIBUTING.md)

## 7. Security and trust

Consumers trust the organization and the reviewed distribution commit that selects the fetch URL, digest, module revision and install recipe. The consumer lock pins the distribution flake and its inputs by revision and content hash. The fixed-output hash pins the downloaded archive bytes. Verification ties those bytes back to the named application tag, successful workflow attempt, five verified native artifacts, reviewed notices and public release. Keep that provenance with the packaging review. Pinning an executable and module together matters because both affect early boot. Importing a NixOS module gives the selected code influence over the generated initrd and service arguments. Review the adapter and its upstream pin with that authority in mind. Enrollment and identity provisioning remain explicit host configuration.

SHA-256 establishes equality with the reviewed bytes and detects changed downloads, including replacement at the same URL. It cannot identify the publisher, establish that the original build was benign, or make GitHub retain an asset. The manifest and archives share a publication authority. The application tag API identifies the v0.1.1 annotation as unsigned. The release API reports `immutable: false` for that existing release. The maintainer confirmed that GitHub release immutability is enabled for future application releases. Both repositories protect `v*` tags against updates, force pushes and deletion. Authentication depends on trusted review, repository/tag controls, authorized CI and the provenance comparison. Apple's ad-hoc signature provides an integrity check and carries no Developer ID identity or notarization. Use versioned URLs, checked-in hashes and locked source. Evaluation has no need to query GitHub latest, retrieve live checksums or select a fallback version. [Release provenance](../docs/RELEASING.md) · [Release record](https://api.github.com/repos/peerunlock/peerunlock/releases/470817315)

## 8. Distribution qualification

The ordinary distribution gate is `nix flake check -L`. It exercises the packaging checks for the host system. On Linux these include client and daemon coexistence, module package selection and the upstream initrd fixture. The distribution reuses upstream native release verification when the installed executable is byte-identical. Additional checks depend on the change being made or a problem observed. [Upstream initrd fixture](../nix/tests/initrd-module.nix)

## 9. Repository responsibilities

| Location | Responsibility |
| --- | --- |
| Distribution `flake.nix`, `flake.lock` | Two locked inputs, supported systems, package exports, short upstream-module adapter and check exports. Start the packaging tool baseline at the reviewed Nixpkgs revision. |
| Distribution `release.nix`, `package.nix` | One approved version and per-program/system archive metadata, plus one small install-only expression. Git history and immutable pins preserve older versions. |
| Distribution `tests/`, `README.md`, `CONTRIBUTING.md` and packaging licenses | Package/fixture checks, reuse of upstream module test, consumer examples, reviewed update procedure, provenance and qualification limits. Upstream archive notices ship with each package. |
| Application [installation overview](../README.md#install-and-configure), [client guides](../docs/guides/README.md), [NixOS guide](../docs/guides/NIXOS.md), [release guide](../docs/RELEASING.md) | Recommend the official distribution for published releases, document paired client and server installation, and describe the handoff after application publication. Keep the source flake available for development. |

## 10. Initial implementation and qualification evidence

**Baseline.** The distribution checkout began this simplification clean on `main` at `49310e31d332e7342b26076b734559c7a4a5585a`. The maintainer reports that `nix flake check` passed for that commit. The report did not identify the native system. Application `main` was at `95c9e868246e3e86c7b1e2204a9873fb78cdcec9`. Review 37 already had intent-to-add status and the maintainer's jail configuration edit was present.

**Changes.** Removed the fetch, consumer-history and synthetic archive scripts, their fixture check and its test inputs. The installer streams two named members to controlled temporary files and checks both digests before installation. Archive admission and the independent contents check verify complete membership and layout. The contributor guide now covers release adoption and change-specific qualification. Ordinary install, update and rollback instructions remain in the distribution README.

**Source selection.** Verified that the committed lock records `v0.1.1` as the original raw-source ref and that its resolved revision is `33156ce712742e5de07cf8ff41c32e9747255601`, the commit identified by the application tag. The lock also pins its NAR hash. This is an adoption-time comparison. There is no duplicate revision in the release manifest or assertion in the adapter.

**Agent validation (before publication).** Reused the five downloaded official v0.1.1 archives. Verified the public checksum manifest and all five archive hashes, then ran the simplified installer and independent contents verifier directly on each. All executable and notice bytes, modes, headers and reviewed digests matched. The four Linux programs had no interpreter or needed shared libraries. Both x86_64 Linux programs reported the exact release version. For each archive, requesting an absent executable or supplying a wrong executable or notice digest failed before output installation. Shell syntax and `git diff --check` passed. These were unprivileged checks outside Nix.

## Final closure

**Maintainer qualification and deployment.** The maintainer confirmed that `nix flake check -L` passed for the simplified distribution. The separate `nix flake check --all-systems --no-build --no-update-lock-file` passed evaluation for x86_64 Linux, ARM64 Linux and Apple Silicon. The maintainer migrated an existing NixOS client and a physical server to the distribution flake. Both the remote unlock and the independent local console unlock succeeded, and the server reached normal operating state after each boot.

**Publication.** The maintainer published `peerunlock/peerunlock-nixos`, configured its immutable version-tag ruleset and published distribution tag `v0.1.1`. That tag selects the packaging commit for the existing application release. The application repository hosts all six release assets. [Distribution tag](https://github.com/peerunlock/peerunlock-nixos/tree/v0.1.1) · [Distribution tag rules](https://api.github.com/repos/peerunlock/peerunlock-nixos/rulesets/28883972) · [Application tag rules](https://api.github.com/repos/peerunlock/peerunlock/rulesets/28882034)

**Independent source review.** The published distribution tag resolves to `971e8a1a6951f15f1c7d234e508bcb65e936d338`. Only the README and contributor guide changed after the accepted installer commit `21641d1`. The tagged flake imports the module from the locked application v0.1.1 commit and defaults to its matching prebuilt daemon. The published metadata matches the five archive hashes, five executable hashes and three notice hashes recorded in section 2. [Distribution comparison](https://github.com/peerunlock/peerunlock-nixos/compare/21641d1f472538c476a41d125f1dad43f21538b9...971e8a1a6951f15f1c7d234e508bcb65e936d338) · [Tagged flake](https://github.com/peerunlock/peerunlock-nixos/blob/v0.1.1/flake.nix) · [Source lock](https://github.com/peerunlock/peerunlock-nixos/blob/v0.1.1/flake.lock) · [Release metadata](https://github.com/peerunlock/peerunlock-nixos/blob/v0.1.1/release.nix)

**Platform limits.** The all-systems result covers evaluation only. Native ARM Linux execution and Apple Silicon execution and signature checks come from the application's tagged release workflow. Native distribution builds on ARM Linux and Apple Silicon remain unverified. ARM Linux encrypted boot and physical server deployment remain unqualified. [Application platform limits](../docs/guides/README.md#qualified-platforms)

**Agent validation at closure.** Documentation link checks and `git diff --check` passed for the application documentation changes. The archive and installer checks in section 10 were run before publication. The distribution flake check and physical boot results above were reported by the maintainer.
