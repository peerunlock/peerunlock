# Review 36 — Limine and UEFI Secure Boot

## Final decision and closure

The maintainer accepted recommendation B. The stock NixOS systemd-boot
installer retains managed `identityFile` support with the hardened Bootspec
appender and all SEC-001 protections. Managed Limine and Lanzaboote provisioning
is deferred. For future Secure Boot and TPM deployments, the preferred
PeerUnlock interface is `runtimeIdentityFile`. [SEC-001 qualification](08-sec-001-provisioning.md) · [Identity provisioning](../docs/NIXOS.md#provision-and-enroll)

The operating system owns authenticated boot, credential delivery and recovery.
PeerUnlock will rely on upstream installers and will not maintain a private
installer, fork or Nixpkgs backport. Secure Boot integration is outside the
v0.1.2 release criteria. Review 37 is the next implementation milestone and
covers declarative installation of official prebuilt release binaries.
[Design principles](../docs/PRINCIPLES.md) · [Roadmap](../ROADMAP.md#current-priorities)

## Boot and provisioning alternatives

| Alternative | Assessment |
| --- | --- |
| Stock NixOS systemd-boot | The qualified installer invokes the generation's Bootspec appender at installation time. Only the dedicated server seed is managed this way. Its source stays outside the Nix store. A generic `boot.initrd.secrets` copy with a separate pathname check would not preserve the existing source validation. |
| Limine with UEFI Secure Boot | Limine can bind the kernel and initrds to an enrolled configuration in a signed EFI loader. Managed provisioning would also require a qualified installer for the selected generation, its updates and local recovery. The review compared the Python installer on locked unstable and NixOS 26.11 with the opt-in Rust installer 0.1.0 available on sampled newer unstable revisions. |
| Lanzaboote v1.2.0 | Lanzaboote boots through systemd-boot but supplies its own installer. Its signed generation stub binds the external kernel and completed initrd by digest. Its use of the Bootspec appender makes it a candidate for managed provisioning. Credential policy and same-generation rotation remain relevant to that decision. |
| Conventional signed Unified Kernel Image (UKI) | One signed EFI file can bind the kernel, initrd and command line for a generation. A store-built UKI can contain public boot inputs and use a separately delivered runtime identity. Embedding a private seed would require supported installation-time assembly and signing outside the store. |
| External runtime provisioning | A deployment can supply the dedicated identity before daemon startup independently of the bootloader. An OS-managed encrypted credential, potentially bound to a TPM, is a future producer for this interface. |

The module requires exactly one identity source. For `runtimeIdentityFile`, the
deployment must supply a literal, normalized initrd path below `/run`, outside
`boot.initrd.secrets`. The deployment owns the producer, its startup ordering
and cleanup. Independent local console unlocking must remain available.
[Module assertions](../nix/modules/peerunlock.nix) · [Runtime provisioning contract](../docs/NIXOS.md#provision-and-enroll)

Secure Boot authenticates boot contents. A seed embedded in a signed image
still needs protection against reading or copying. Clients continue to pin the
server's public identity and operators explicitly authorize disk unlocking.
Remote attestation remains a separate research question. Future qualification
must cover credential recovery, authorized updates, rollback and independent
manual LUKS unlocking. [Threat model](../docs/THREAT-MODEL.md) · [Deployment hardening](../ROADMAP.md#deployment-hardening)

## Public upstream record

- **Nixpkgs Limine installer.** Upstream documented the Rust installer and its
  improved reporting of external-command failures. A separate Python installer
  PR describes duplicate initrd secret archives and their effect on rotation.
  An earlier fix addressed creation of the parent directory.
  [Rust installer](https://github.com/NixOS/nixpkgs/pull/589509) · [Release notes](https://github.com/NixOS/nixpkgs/blob/3292cb2ad17bfbd00472ce61326c1d78315ae24a/nixos/doc/manual/release-notes/rl-2705.section.md#L45) · [Archive correction](https://github.com/NixOS/nixpkgs/pull/597007) · [Parent-directory report](https://github.com/NixOS/nixpkgs/issues/428963) · [Fix](https://github.com/NixOS/nixpkgs/pull/429081)
- **Lanzaboote.** Upstream documents that changing a secret while reinstalling
  the same generation can retain its old contents. The proposal to remove
  plaintext initrd secrets and the encrypted-credential proposal were policy
  discussions at the time of review.
  [Rotation report](https://github.com/nix-community/lanzaboote/issues/644) · [Plaintext secret policy](https://github.com/nix-community/lanzaboote/issues/590) · [Encrypted credentials proposal](https://github.com/nix-community/lanzaboote/pull/681)
- **Operating-system support.** The roadmap tracks native end-to-end boot
  security in NixOS and systemd's facilities for early-boot encrypted credentials.
  [NixOS tracking issue](https://github.com/NixOS/nixpkgs/issues/549372) · [systemd-creds](https://github.com/systemd/systemd/blob/v262.2/man/systemd-creds.xml)

## Qualification carried forward

The December 6, 2026 investigation compared locked unstable (`78cc855faf438`,
Limine 12.11.1) and published NixOS 26.11 (`dd3cfcafd316`, Limine 12.11.2).
It recorded 14 passing PeerUnlock provisioning tests, 7 upstream Rust installer
tests and 11 Lanzaboote shared-library tests. The installer tests used ordinary
directories with signing and enrollment disabled. The Lanzaboote tests exercised
library behavior. [Baseline decision](35-nixpkgs-baseline-assessment.md#final-decision-and-closure)

The existing SEC-001, encrypted-root and physical console results carry forward
for their recorded systemd-boot environments. Review 36 added no Nix build,
signed EFI boot, privileged VM or hardware qualification. The reported physical
Limine configuration was a prospective qualification target. Managed Limine,
Lanzaboote, conventional UKIs and TPM-backed identity delivery remain
unqualified by this review. [Installed provisioning](08-sec-001-provisioning.md) · [Encrypted-root qualification](05-encrypted-boot.md) · [Physical deployment](23-physical-deployment.md)
