# 32. Installation and usage guides for experimental v0.1.0

Started at `bf269e3d59756307f8d12809b5df871ba61f5821` on `main`, level with the local `origin/main`. The index and working tree were clean, including untracked files. Review 31's licensing implementation was present. The [Review 31 native candidate record](31-final-security-dependency-licensing.md#11-native-candidate-qualification) documents the separate three-platform run on that revision.

## What changed

The [repository README](../README.md) now points first-time users to the walkthrough and index. The following seven guides and this review are new. The follow-up also updates Review 31 with the existing candidate run’s receipts.

| Guide | Purpose |
| --- | --- |
| [Index](../docs/guides/README.md) | Pick a task, check platform coverage and understand what the peers and relay can learn. |
| [Quickstart](../docs/guides/QUICKSTART.md) | Pair the two machines, prove console recovery on the new entry, then unlock remotely and check the normal boot. |
| [NixOS](../docs/guides/NIXOS.md) | Add the exported module to an existing encrypted host, provision a dedicated identity, configure early networking, install or disable the service. |
| [Linux](../docs/guides/LINUX.md) and [Apple Silicon](../docs/guides/MACOS.md) | Select and verify one client archive with native tools. The Mac guide covers the executable bit and per-file Gatekeeper approval. |
| [Managing identities](../docs/guides/MANAGING-IDENTITIES.md) | Manage pins and allowlists, choose a direct route, replace a key or revoke a client across usable boot entries. |
| [Troubleshooting](../docs/guides/TROUBLESHOOTING.md) | Interpret the actual status and unlock results and recover independently. |

The walkthrough links to each installation procedure so readers need only their own platform's commands. The technical references retain the full backend option list, root/swap configuration, credential producer requirements and threat model. Examples use role labels, documentation addresses, public-ID placeholders and generic paths.

## Command and configuration checks

- Compared both programs' top-level and subcommand help, version output, identity defaults, argument handling and enrollment rules with the guides. Checked the target, terminal prompt, Pong, status rows, unlock strings and exit mappings against the implemented CLI. The result table uses the current short messages from Review 29. [CLI dispatch](../crates/cli/src/main.rs) · [Terminal](../crates/cli/src/terminal.rs) · [Enrollment](../crates/cli/src/enrollment.rs)
- Traced the host-flake example from the exported module and Linux package through the selected daemon's installed `bin/peerunlockd`. Checked target selection, authorized peers, identity source constraints, networkd/resolved requirements, UDP listener defaults and service lifetime against the module. Compared virtio/DHCP, ESP masks, root-first swap ordering, rebuild and independent boot checks with the working configurations and recorded procedures. [Flake](../flake.nix) · [Module](../nix/modules/peerunlock.nix) · [Installed guest](../nix/lab/guest.nix) · [EFI fixture](../nix/tests/encrypted-system.nix) · [Physical deployment](23-physical-deployment.md)
- Checked that the tag supplies the literal `v0.1.0` identifier in final archive names. Traced the flat executable and `LICENSES.txt` members, modes 0755/0644, Nix package executable paths and the two-space, five-row checksum manifest. The guides distinguish the Nix output layout from extracting a download into a user-chosen directory. [Tag selection](../tools/ci/source.sh) · [Naming](../tools/ci/build.sh) · [Assembly](../nix/tools/candidate-archive.py) · [Verification](../tools/ci/candidate.py) · [Package installation](../nix/rust-builds.nix)
- Checked manual approval against Apple's instructions and the actual standalone Mac observation. Reviewed platform and hybrid claims against Reviews 26–28, user-facing diagnostics against Review 29, and source layout and distribution limits against Reviews 30–31. [Apple's per-file approval](https://support.apple.com/en-us/102445) · [Mac and Linux qualification](28-qualification-closure.md#platform-qualification-matrix)

## Security and compatibility retained

The guides require independent verification of both public IDs, hybrid X25519 and ML-KEM-768 on both connections and a deliberate interactive passphrase entry. They explain classical endpoint authentication, extractable initrd identities, relay metadata and availability, the limits of peer authentication and the risk from older boot entries. An observed open mapping is distinct from the cause of activation and from completion of boot. An uncertain outcome calls for a local check before any new interaction.

The qualified server path uses x86_64 NixOS, systemd initrd and one directly backed LUKS2 target. Separate encrypted swap in the guest relies on systemd ordering and passphrase reuse. The host needs corrected cryptsetup 2.8.9 or equivalent backports in the actual initrd and must boot the rebuilt image. ARM64 Linux evidence covers native executables and host checks. Encrypted boot and physical ARM64 server deployment remain unqualified. Neoverse V1/V2/V3 guests that mask SHA3 are excluded. The Mac scope is the standalone Apple Silicon client with an ad hoc signature. Intel, older macOS execution, notarization and generic Linux daemon integration carry no new support claim. The guides ask for matching releases or pre-release source revisions. [Review 31 host prerequisites and CPU limit](31-final-security-dependency-licensing.md#arm-compatibility-and-host-maintenance)

## Validation and limits

- Ran `cargo build --locked --offline --workspace` and `cargo test --locked --offline --workspace` successfully on Linux, including enrollment, direct loopback and interactive terminal regressions. Invoked `--help` for both built executables and every subcommand and checked both `--version` strings.
- Used disposable private files outside the repository to exercise client and daemon `init` and `id`, two server pins, sorted `list` and selective `unpair`. No public IDs or private file contents were retained in the guides.
- Ran `python3 -B nix/tests/candidate.py` successfully (six tests). Separately generated fixture archives using the current assembler and final tag naming function. Confirmed single-archive GNU checksum success and corrupt-archive failure, exact Mac manifest-row selection, and flat tar/ZIP extraction for the three client names. The Linux environment had `unzip` but lacked `shasum`. The macOS invocation was checked against the contributor procedure. Gatekeeper approval was checked from documentation.
- Checked shell syntax in the guides and repository-relative file links and heading anchors in the changed Markdown. Ran `git diff --check`, registered the eight new files with intent to add, and verified the staged content diff was empty.

The separate Review 31 follow-up verified all five real SHA-named candidate archives, their executables and three notice documents. The maintainer-supplied archives and manifest remain untracked.

No unresolved documentation questions. Final release downloads and digests await publication. Host-specific substitutions, Nix evaluation and rebuilding, encrypted boots, physical networking and native macOS execution were outside this documentation run. Those procedures were checked against implementation and earlier qualification records. Neither Nix qualification level ran, and this milestone calls for no additional native qualification.
