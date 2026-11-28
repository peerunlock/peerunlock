# Contributing

Keep changes small, focused and auditable. Follow [ROADMAP.md](ROADMAP.md) and
the agreed MVP scope; discuss changes to that scope explicitly. Follow the
security requirements in [AGENTS.md](AGENTS.md), the
[threat model](docs/THREAT-MODEL.md) and [protocol](docs/PROTOCOL.md).
Preserve local console recovery when remote unlocking or its dependencies fail.
Never use real unlocking credentials or encrypted root devices in tests.

## Development validation

From the repository root, use the available Rust environment (`nix develop`
where available) and run the checks relevant to the change:

```sh
cargo build --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
git diff --check
```

Agents run these checks inside their available environment. Report the checks
actually executed, their results, unavailable tools and outstanding validation.
Do not claim network, initrd or encrypted-device coverage without exercising it
in the appropriate environment; privileged unlock tests belong in isolated VMs.

## Maintainer qualification

The human maintainer owns authoritative qualification by running
`nix flake check` outside the agent sandbox. It checks package compilation,
workspace tests, formatting and Clippy using the root flake's pinned tools and
locked dependencies. Cargo checks and CI provide development feedback; they do
not replace this gate. Nix checks do not establish remote-unlock or boot behavior.

Nix access is intentionally unavailable in the agent jail. Do not bypass that
restriction; report the exact commands the maintainer still needs to run,
including relevant package builds or VM tests. Update `Cargo.lock` when changing
dependencies and change `flake.lock` only intentionally.

Leave commits, pushes and releases to the maintainer unless explicitly authorized.
