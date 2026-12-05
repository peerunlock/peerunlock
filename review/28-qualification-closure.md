# 28. Experimental v0.1.0 qualification closure

**Proceed to release preparation.** The maintainer completed the intended practical Linux and Apple Silicon qualification. The five candidate executables passed native build and download verification. The maintainer accepts the gaps in ARM64 Linux encrypted boot and physical ARM64 server deployment for this experimental release. Final publication and qualification of the files users will receive remain open.

This review began on 2026-12-04 at `cf231574e4ce3b22434b93e21180e0488fb1d4ce` on `main`, level with local `origin/main`, with a clean index and working tree including untracked files. This is also the exact source of the hosted candidate.

## Platform qualification matrix

| Distribution target | Native build | Automated checks | Standalone execution | Encrypted boot | Public-network interoperability | Physical deployment |
| --- | --- | --- | --- | --- | --- | --- |
| x86_64 Linux, static musl CLI and daemon | Both packages, Ubuntu 24.04.5 | Workspace, package, initrd and installer checks. Maintainer comprehensive KVM suite on locked unstable and published 26.11 | Both downloaded programs on fresh Linux. Maintainer also ran an earlier Linux candidate | Installed encrypted root/swap, remote unlock, stage 2 and disconnected console recovery | Unrestricted and enforced relay-only hybrid lab unlocks. Earlier physical cellular status sampled direct | x86_64 NixOS server migrated to hybrid, remote and local unlock confirmed |
| aarch64 Linux, static musl CLI and daemon | Both packages, Ubuntu 24.04.5 | Native workspace, package and host-side initrd-module checks | Both downloaded programs on fresh ARM Linux | Outstanding | No ARM Linux public-network run recorded | Physical ARM server outstanding |
| aarch64 macOS, standalone CLI | Native ARM64 CLI, macOS 15.8.2 | CLI/core/protocol workspace tests, packaged CLI PTYs, Mach-O and signature checks | Fresh hosted Mac and maintainer's MacBook Air M5 | Client observed the Linux target open. No separate stage-2 receipt for this interaction | Authenticated status sampled relay. Interactive hybrid submission succeeded, route unmeasured | M5 client operated the physical x86_64 server with two authorized clients configured |

Intel macOS is outside the distribution scope. The M5 ran the then-current macOS. Its exact OS version, CLI source revision and executable digest were unrecorded. The hosted OS and executable identities below apply only to the hosted run.

## Hosted receipts independently inspected

GitHub recorded successful manual dispatch 47434673368, attempt **1**, on the clean candidate revision above. The `linux-x64`, `linux-arm` and `mac` workflows each passed both `build` and fresh-runner `verify`. The final `checksums` job passed. The three downloaded evidence bundles matched GitHub's SHA-256 digests. Their provenance and Nix build results show Nix 2.36.0 and these selected checks. [Run and artifact index](https://github.com/peerunlock/peerunlock/actions/runs/47434673368/attempts/1)

- All three built `peerunlock`, `formatting`, `clippy`, `workspace-tests` and the platform's `candidate-archive`.
- Both Linux builders also built `peerunlockd`, `qualify` and `initrd-module`. x86_64 added `lab-installer`. The ELF receipts show the expected architecture and no interpreter or needed shared libraries. All five executable inventories include Iroh and Noq 1.6.0, aws-lc-rs 1.19.0 and aws-lc-sys 0.47.0. The hosted jobs exercised host-side checks only.
- Each verifier downloaded its build's artifacts by ID, checked the archive and executable hashes, flat membership, modes and license bytes, and ran each program's `--version` and the CLI's offline `list`. Each fresh native host used an empty home and system-only PATH, with Nix and the qualified store outputs absent. [Native workflow](../.github/workflows/native.yml) · [Verifier](../tools/ci/candidate.py)

The three receipts agree with the checkout. Cargo.lock SHA-256 is `896ee81f28946c3e8cc8094fb9b681fd256b1705b83542f8d9418d4b5a35f900`. Root flake.lock SHA-256 is `3bbd1b2985ccbd56d16f1ed8ef22a2c8950b569e56a869c8c41051b6a972658f`, pinning Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2` and Crane `95e62def851e9d650f0eab63cb4f59a3306e20bd`.

| Candidate archive | Executable SHA-256 | Archive SHA-256 |
| --- | --- | --- |
| `peerunlock-cf231574e4ce-x86_64-linux-musl.tar.gz` | `b6388ea1a299477c1553ecd4d71a277c1974dd203ffdbe33eca00374284bf067` | `ac62f1b38f14781979bfc502ab375d4599170121d4206825c0c6b8cb020e0a89` |
| `peerunlockd-cf231574e4ce-x86_64-linux-musl.tar.gz` | `2174c89f42280a12da35f3aa48cea87c5acbf578248628f74626a90cb4b52e0f` | `7514009ef2135ff7399b13e1993e47ef6f3386420f02340c32650112f5a9f4a1` |
| `peerunlock-cf231574e4ce-aarch64-linux-musl.tar.gz` | `6732fd785b3a25413319ca7ec522cb2da660fdd7afeda1ec7e83e24fd947044e` | `b9a2830423fc7f0206abef1dd05459a7c60975dd034c14acc891fa32f5666046` |
| `peerunlockd-cf231574e4ce-aarch64-linux-musl.tar.gz` | `c029fdbcb72903d6c184e53cc7f02169c1b7531a9ac4417093109c9c37643b04` | `6fb3a7aa2ee5c0682f5d864dd6da6ec1e060cc307f7e6802a51add1875a748c8` |
| `peerunlock-cf231574e4ce-aarch64-darwin.zip` | `69af4c26cad8b36871b1118b4cb7314482000aedefba5120940ea0ddbc66d041` | `61cb44f375170a2d88fc264ad18d4515ad7d3e92d37a4872aea089cd5a060047` |

The sorted five-line manifest reconstructed from these values matches the published `SHA256SUMS` digest, `0283e57d7e7449789032503599fbaf16f78163174cfcb375bbe2c3cec4ee3461`. The package identities below are the hash components of the Nix store paths in each bundle's `check-outputs.json` and `build.json`. Linux uses separate outputs of one release derivation per architecture.

| System | Release derivation hash | CLI output hash | Daemon output hash |
| --- | --- | --- | --- |
| x86_64-linux | `qfkjqiqwwr26l39jb8pwb3ms1sw58h2j` | `2kwk5csdmby7mahr8ik8q5qnhx7yamkw` | `y7d8l151i6madkmijg2r37hypwh4mdwz` |
| aarch64-linux | `78klf6qw68q7k0smnxrjcc2y2rlsx40j` | `f99vbl3sglnxccjr09dd0jyv9za87vbx` | `39y66h3qkwmq41fclw1qza6pkfh83qfk` |
| aarch64-darwin | `wdfnyr0if66p579mp1z92hs51c1h9rsn` | `xv12sm02l3h32ljbqbffgy9zxqwadm5x` | — |

The Darwin receipt identifies a thin arm64 Mach-O, system dyld, libSystem, libiconv, libobjc and the CoreFoundation, Foundation, Security and SystemConfiguration frameworks. It declares macOS 14.0 and SDK 14.4. The build host ran macOS 15.8.2 (24H232). Strict signature verification passed on the package and after download. The signature was ad hoc with no Team ID. Independent inspection of the hosted ZIP confirmed the executable digest above, mode 0755 and both project licenses at the root. Execution on older macOS versions remains unqualified.

## Maintainer's standalone and physical observations

The maintainer directly downloaded this run's x86_64 CLI tarball and confirmed its flat layout with `peerunlock`, `LICENSE-MIT` and `LICENSE-APACHE`. An earlier downloaded Linux candidate also executed successfully. Its exact source and digest were unrecorded.

The maintainer transferred a prebuilt CLI to the MacBook Air M5 using LocalSend and ran it without a local build or Nix installation. The executable permission needed manual correction, and macOS displayed a verification warning requiring additional Gatekeeper approval. Both are distribution usability observations. Explicit `--identity-file` and `--enrollment-dir` worked. Authenticated status returned `awaiting unlock` and sampled relay. The interactive unlock verified `X25519MLKEM768` separately for status and submission, reported the target observed unlocked with the causal attempt unknown, and exited 0.

The physical server's NixOS configuration authorized distinct Linux laptop and Mac public keys. The Mac authenticated and unlocked the server while both keys were in the allowlist. This qualifies physical operation with multiple enrolled clients. Concurrent transactions and selective revocation have separate automated coverage. [Physical deployment](23-physical-deployment.md) · [Authorization tests](01-authenticated-connectivity.md#qualification) · [Transaction tests](18-concurrency-and-protocol.md)

## Applicability of earlier runs

- **Linux baselines.** The maintainer confirmed comprehensive x86_64 passes on locked unstable and published NixOS 26.11. The published-stable run lacks a retained receipt identifying the resolved Nixpkgs and PeerUnlock revisions. The later locked comprehensive rerun passed after the unlock CLI test isolated its listeners. The fixture correction is recorded in `83d1fae0e025e478265833cddcc6a1db00f3ef97`. The rerun has no exact checkout/derivation receipt. [Baseline record](05-encrypted-boot.md#nixpkgs-baselines) · [Fixture and rerun](27-native-nix-ci.md#hosted-rerun-and-comprehensive-gate)
- **Source comparison by the agent.** From the fixture commit to this candidate, the root locks, Rust sources, production package recipe, NixOS module and VM fixtures match. Archive assembly, handoff and its deterministic `qualify` checks changed. The candidate ran those checks and the revision-sensitive x86_64 lab-installer check. This supports carrying the earlier locked boot results forward as behavioral evidence. The hosted receipts identify no VM derivations, and the historical stable run cannot establish exact input equality with today's stable channel.
- **Hybrid behavior.** Review 26 records the adopted implementation at `8515ae57f584f9bc2955b01ccc6b46fd4d19f0e9`, hybrid status and submission on unrestricted and enforced relay-only public lab boots, and independent offline console recovery. Dual-stack UDP filtering covered the restricted submission. The relay boot and the later unrestricted remote and disconnected boots have independent stage-2 root and swap checks. The measured installed stage-2 daemon and the CLI resolved after the remote run at `54d0ab9` match the respective hosted x86_64 executable digests above. The running initrd daemon and the invoked client had no contemporaneous digest. [Hybrid lab receipts](26-hybrid-key-establishment.md#original-maintainer-public-discovery-boots)
- **Physical and transport history.** Review 23 records initial physical deployment at `c130391`, corrected transport at `c397c21`, then maintainer-confirmed hybrid migration with remote and local unlocking at an unrecorded revision. The earlier cellular direct status and disconnected physical recovery retain their original conditions. Review 25 also records an agent-run controlled relay Pong. A separate public direct Pong, manual Mac SSH session and hosted partial-rerun exercise have no receipts. These narrower scenarios add no prerequisite to the demonstrated release workflows. [Physical runs](23-physical-deployment.md) · [Controlled relay exchange](25-sec-006-007-transport-remediation.md#local-evidence) · [Historical security dispositions](24-final-security-assessment.md#final-disposition)

## Release handoff

No repeat Mac, physical-server or lab test is needed to close practical qualification. Retain the ARM64 Linux boot and hardware limits in the release notes. At the final release revision, retain the primary locked `nix flake check -L` receipt and reuse successful derivations on the qualified baselines. A repeat of the published-stable gate requires a changed baseline, material inputs or a release claim that needs an exact stable receipt. Compare final package identities and check the five actual publication downloads against their manifest, license contents and native execution receipts. Requalify affected behavior if production, boot or dependency inputs change. [Maintainer qualification](../CONTRIBUTING.md#maintainer-qualification)

If release preparation needs exact locked VM derivation identities, this Fish command on the maintainer's x86_64 Linux host evaluates just the six checks omitted from hosted CI. Compare the fixture commit with the candidate (or final release SHA). Equal paths establish equal derivation inputs. A historical pass still needs its own run record.

```fish
for rev in 83d1fae0e025e478265833cddcc6a1db00f3ef97 cf231574e4ce3b22434b93e21180e0488fb1d4ce
    echo $rev
    nix eval --no-write-lock-file --option allow-import-from-derivation false --json \
        "git+file://$PWD?rev=$rev#checks.x86_64-linux" \
        --apply 'c: builtins.mapAttrs (_: v: v.drvPath) { inherit (c) smoke connectivity unlock unlock-cache encrypted-boot initrd-recovery-reserve; }'
end
```

Release preparation still owns the final dependency and direct upstream advisory assessment, all third-party and native licenses, notices and trust-root obligations, distribution and publication infrastructure, user installation and usage guides, release notes, security reporting and public compatibility policy. Organizing practical guides under `docs/guides/` belongs to that work. Notarization, scripted secret submission, password manager integration and changes to the successful hybrid negotiation diagnostic are deferred.
