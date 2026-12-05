# Development guidance

## Project direction

PeerUnlock is a narrowly scoped, peer-to-peer remote disk unlocking tool.
Read [ROADMAP.md](ROADMAP.md) for current priorities and
[docs/USER-FLOWS.md](docs/USER-FLOWS.md) for intended user behavior. Read
[docs/THREAT-MODEL.md](docs/THREAT-MODEL.md) and
[docs/PROTOCOL.md](docs/PROTOCOL.md) before changing authentication, networking,
protocol messages, secret handling or unlocking.

- Target a Linux CLI and a systemd-based NixOS initrd first.
- Work in milestone order: authenticated connectivity, unlock protocol, early-boot
  integration, then an experimental release. The first networking milestone
  must work without root privileges or disk secrets.
- Keep TPM-specific provisioning, remote attestation, post-boot presence,
  mobile clients, Termux compatibility and alternative discovery/transports
  outside the MVP unless the roadmap is explicitly revised.
- Keep changes small and auditable. Do not add dependencies, abstractions or
  platform requirements without a concrete use case. Follow the existing Rust
  workspace and Nix development conventions.

## Pre-release compatibility

Until the first public v0.1.0 release, PeerUnlock does not maintain
compatibility with historical development revisions. Prefer clean protocol
assignments, CLI interfaces, configuration and internal APIs over retaining
unpublished legacy behavior.

Do not introduce reserved wire codes, compatibility shims, deprecated options,
historical configuration migrations or protocol version increments solely to
accommodate pre-release development revisions. Require matching client and
daemon builds. Do not imply interoperability between incompatible historical
builds.

Preserve security invariants, safe deployment behavior and independent local
recovery regardless of backward compatibility policy. At release time,
establish an explicit public compatibility policy and revisit this instruction.

## Security rules

- Do not implement custom cryptography. Use established transport authentication
  and cryptographic libraries. Treat discovery and relays as untrusted for
  confidentiality and integrity.
- Pin server identities, enforce the client allowlist before application request
  handling, and never silently accept identity changes or downgrade protection.
  Peer authentication is not proof of hardware identity, boot integrity or
  physical location.
- Use a dedicated early-boot server identity. Support externally provisioned
  credentials; never silently generate a replacement or fall back to an
  unprotected identity when loading the configured credential fails.
- Never put disk secrets or client private keys in the initrd or Nix store.
  Never put plaintext server private keys in the Nix store.
- Never log secrets, including through tracing, debug formatting or errors.
  Do not pass unlocking secrets through command-line arguments or environment
  variables, or persist/cache them. Minimize secret copies and lifetime.
- Bound untrusted input, network waits and concurrent work. Validate request
  state before submitting a secret to the local unlock mechanism. Never
  automatically resend a passphrase after an ambiguous outcome.
- Do not add remote shells, arbitrary commands, user-selected device paths,
  file transfer or network forwarding. Preserve local console unlocking even
  if the remote daemon, networking or identity provisioning fails.
- Do not claim unlock success without verifying the actual local device state
  and the attempt outcome. Treat ambiguous results as unknown, and distinguish
  disk unlocking from boot completion.

## Implementation and review

Prefer straightforward, idiomatic and readable Rust over clever or highly abstract
implementations. Avoid unnecessary generics, traits, macros and lifetime complexity.
Favor explicit control flow and ownership boundaries, particularly in security-sensitive
code. Explain non-obvious Rust-specific design decisions in implementation reports.

Prioritize maintainability and ease of human review over implementation
cleverness or premature optimization.

- Preserve the workspace's unsafe-code prohibition. Review dependencies and
  feature flags when adding them, especially for the privileged initrd daemon.
- Keep protocol behavior, user-facing errors, tests and documentation aligned.
  If a security assumption or MVP boundary needs to change, flag it explicitly
  rather than silently changing the design.
- Put Rust unit tests in external child modules registered with `#[cfg(test)] mod tests;`.
  Preserve normal Rust visibility, crate-level integration tests, doctests and
  necessary test-only hooks in production modules.
- Add regression tests for security-sensitive changes, including rejection paths
  and failures. Use synthetic credentials and disposable encrypted volumes;
  never use real keys in tests. Exercise privileged unlocking in isolated VMs,
  not against a developer's actual encrypted root filesystem.
- Keep private identities, passphrases and generated secret material out of Git.
  Follow the project's [security reporting policy](SECURITY.md).

### Privacy and publication hygiene

PeerUnlock is a public repository. Describe qualification hosts and clients by
their roles. Use disposable identities in tests and generic examples in docs.
Keep real credentials and private identities out of every publication. Include
personal hostnames, usernames, network identifiers or infrastructure details
only when technically necessary and explicitly authorized.

Review copied logs and command output before publication. Historical reports
may be anonymized. Preserve software versions, measurements, reproducible
procedures, security findings, accepted risks and qualification limits.

### Git review

- Register newly created project files with `git add --intent-to-add -- <path>` so they appear in the maintainer's regular `git diff`.
- Only register files intentionally created as part of the current task. Do not include generated artifacts, ignored files, secrets or unrelated files.
- Do not stage file contents, commit or push changes unless explicitly authorized by the maintainer.
- Run `git diff --check` before reporting completion.

## Validation

Run `nix run .#qualify -- quick` for ordinary implementation changes and routine
acceptance. On Linux this builds both production packages, deterministic workspace
and host checks, and a two-boot encrypted-root smoke check. Native Darwin runs
the client, workspace tests, formatting and Clippy.

Run the comprehensive root gate, `nix flake check -L`, at milestone completion,
before release, and after material changes to protocol, authentication, daemon
admission or transactions, retirement or duplicate delivery, systemd request
recognition or local delivery, identity provisioning, initrd or boot integration,
resource containment or restart policy. Kernel, systemd, Nixpkgs or transport
dependency changes, significant packaging or toolchain changes, and changes to
comprehensive qualification fixtures also require this gate.

Include every mandatory deterministic regression in the applicable root checks.
Keep each check independently executable and select the quick subset deliberately
from those same outputs. An additional mandatory command outside the two levels
requires maintainer approval. Report which level ran. Targeted checks supplement diagnosis. Release uses comprehensive
qualification on the required baselines and applicable native platforms.

Prefer extending the existing qualification infrastructure. Reuse derivations,
compiled artifacts, VM installations and test fixtures wherever security isolation
and test correctness permit. Avoid redundant compilation, equivalent derivations
and unnecessary VM runs. Account for build time, resource consumption, test
maintainability and developer experience. Preserve coverage when reducing
execution time.

Keep manual hardware, public-network and cellular qualification separate where
automation is impractical. Keep optional benchmarks, resource characterization
and exploratory measurements separately invokable.

The human maintainer executes authoritative Nix builds and privileged VM
qualification outside the agent jail. Both levels default to the revision
in `flake.lock`. Agents run relevant Cargo checks and `git diff --check`
in their available environment. Report a check as passing only after it has run
successfully. For Nix changes, report the root command and relevant package
build commands for diagnosis. Follow the [contributor workflow](CONTRIBUTING.md)
for development checks and reporting.

The `qualify` app also supports alternative
baselines, exact-revision runs, individual checks and log retrieval. Keep its
deterministic behavioral tests in the Linux flake checks. Mock Nix commands
and channel requests so those tests run offline and never launch a nested build.

Do not claim that network, initrd, TPM or encrypted-device behavior was tested
unless it was exercised in the appropriate environment.

## Development environment

The optional development environment in `tools/agents/` provides a jailed
coding agent with the project's Rust toolchain. Nix access is intentionally
disabled inside the jail.

Run Cargo builds, formatting, linting and tests directly. If a change
requires Nix evaluation, Nix package builds, privileged operations or
encrypted VM integration tests, document the commands that the maintainer
needs to run.

Do not attempt to bypass sandbox restrictions. Never use real disk-unlocking
credentials, production identities or actual encrypted root devices in tests.
