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

- Preserve the workspace's unsafe-code prohibition. Review dependencies and
  feature flags when adding them, especially for the privileged initrd daemon.
- Keep protocol behavior, user-facing errors, tests and documentation aligned.
  If a security assumption or MVP boundary needs to change, flag it explicitly
  rather than silently changing the design.
- Add regression tests for security-sensitive changes, including rejection paths
  and failures. Use synthetic credentials and disposable encrypted volumes;
  never use real keys in tests. Exercise privileged unlocking in isolated VMs,
  not against a developer's actual encrypted root filesystem.
- Keep private identities, passphrases and generated secret material out of Git.
  Follow the project's [security reporting policy](SECURITY.md).

## Validation

Run the relevant checks from the repository root, using `nix develop` where
available:

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

For packaging or Nix changes, also run `nix flake check` and the relevant package
builds. Update and commit `Cargo.lock` when changing dependencies; update
`flake.lock` intentionally when changing flake inputs.

Report which checks were actually run and any failures or unavailable tools.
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
