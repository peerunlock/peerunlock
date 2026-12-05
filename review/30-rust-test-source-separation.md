# 30. Rust production and test source separation

All six inline unit-test modules now live in ordinary Rust child files. Their 12 tests retain their names, module paths, attributes and access to private items. Extraction removed 426 physical lines from the six production files, reducing their combined length from 1,344 to 918 lines. The protocol implementation occupies 165 lines, with its five wire-format tests in the adjacent file.

The starting revision was `5f6a3eafa8569c50a8792a64aa59d9fafee193e1` on `main`, equal to the local `origin/main`. The index and working tree were clean, including untracked files. Review 29 was the last numbered report. This investigation added only this report. [Development rules](../AGENTS.md) · [Contributor workflow](../CONTRIBUTING.md)

## Investigation baseline

Cargo metadata, the Rust sources and the Linux test harnesses agree on **48 unit tests, 33 integration tests and four doctests**. Counts below refer to distinct discovered tests. Some tests re-execute themselves in child processes.

| Package | Inline unit tests | Existing external unit tests under `src/` | Integration targets under crate-level `tests/` | Doctests |
| --- | ---: | --- | --- | ---: |
| `peerunlock` (cli) | 1, binary | `network/tests.rs` 2, library | `commands.rs` 3, `enrollment.rs` 5, `network.rs` 5, `unlock.rs` 11 | 1 |
| `peerunlockd` (daemon) | 4, binary | `network/tests.rs` 21, `systemd/tests.rs` 13 | `commands.rs` 2 | 0 |
| `peerunlock-core` | 2, library | — | `identity.rs` 7 | 1 |
| `peerunlock-protocol` | 5, library | — | — | 2 |

### Exact extractions and resulting layout

Each row moves only the named inline `tests` module's contents. Paths are relative to `crates/`. Line ranges include the opening attribute and closing brace at the starting revision. The function names below are the complete inline unit-test inventory.

| Before, including line range | New child file | Functions |
| --- | --- | --- |
| `cli/src/enrollment.rs` 193–213 | `cli/src/enrollment/tests.rs` | `unmapped_owner_is_accepted_only_for_a_protected_process_root` |
| `daemon/src/main.rs` 189–234 | `daemon/src/tests.rs` | `serve_listener_arguments` |
| `daemon/src/systemd/target.rs` 205–290 | `daemon/src/systemd/target/tests.rs` | `acceptance_distinguishes_held_and_poisoned_backend_lock`, `rejects_wrong_volume_or_unsupported_header`, `mapping_requires_luks_uuid_single_source_and_active_table` |
| `core/src/lib.rs` 24–47 | `core/src/tests.rs` | `core_protection_in_child` |
| `core/src/network.rs` 137–232 | `core/src/network/tests.rs` | `hybrid_group_on_full_and_confirmed_resumed_handshakes` |
| `protocol/src/lib.rs` 164–328 | `protocol/src/tests.rs` | `wire_vectors`, `fixed_unlock_frame_vectors`, `rejects_malformed_padded_submissions`, `unlock_result_vectors`, `rejects_unknown_ambiguous_and_inconsistent_payloads` |

Illustrative tree of the affected files, with paths relative to each crate's `src/`. Braces mark inline modules on the left. Indentation denotes filesystem directories on the right.

```text
Before                            After
cli/                              cli/
  enrollment.rs {tests}             enrollment.rs
                                    enrollment/tests.rs
daemon/                           daemon/
  main.rs {tests}                   main.rs
                                    tests.rs
  systemd/                          systemd/
    target.rs {tests}                 target.rs
                                      target/tests.rs
    tests.rs                          tests.rs
core/                             core/
  lib.rs {tests}                    lib.rs
                                    tests.rs
  network.rs {tests}                network.rs
                                    network/tests.rs
protocol/                         protocol/
  lib.rs {tests}                    lib.rs
                                    tests.rs
```

At each original location replace the block with the existing project convention. The new file starts with the former block's contents, including its imports.

```rust
#[cfg(test)]
mod tests;
```

For a crate root (`lib.rs` or `main.rs`) Rust resolves this declaration to `src/tests.rs`. For an ordinary module it resolves to `<module>/tests.rs`. The compiler still sees the same private child of the same parent in the same test harness. This preserves `super`, `crate`, and the exact `tests::core_protection_in_child` name that the core test passes to its child process. Each destination is free. Ordinary module lookup suffices.

### Production-file line accounting

Counts are physical lines, including comments and blank lines. The columns partition each file. “Unit block” includes the complete inline module. “Support” includes other test-gated items and branches with their attributes. “Register” counts an existing external module's two-line declaration. “Doc” counts the fenced compile-fail examples, which also serve as public documentation. Blanks between items count toward production.

| File under `crates/` | Production | Unit block | Support | Register | Doc | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `cli/src/enrollment.rs` | 192 | 21 | 0 | 0 | 0 | 213 |
| `cli/src/network.rs` | 292 | 0 | 0 | 2 | 0 | 294 |
| `cli/src/secret.rs` | 20 | 0 | 0 | 0 | 4 | 24 |
| `daemon/src/backend.rs` | 55 | 0 | 14 | 2 | 0 | 71 |
| `daemon/src/main.rs` | 188 | 46 | 0 | 0 | 0 | 234 |
| `daemon/src/network.rs` | 141 | 0 | 0 | 2 | 0 | 143 |
| `daemon/src/systemd.rs` | 352 | 0 | 0 | 2 | 0 | 354 |
| `daemon/src/systemd/target.rs` | 190 | 86 | 14 | 0 | 0 | 290 |
| `core/src/lib.rs` | 23 | 24 | 0 | 0 | 0 | 47 |
| `core/src/network.rs` | 132 | 96 | 0 | 0 | 4 | 232 |
| `protocol/src/lib.rs` | 155 | 165 | 0 | 0 | 8 | 328 |

The six unit blocks occupy 438 lines today. Six two-line registrations account for the 12 lines that would still appear in their parents. The three existing `mod tests;` declarations already provide this separation.

### Fixtures, imports and exceptions

- **Client.** The enrollment unit test owns its synthetic owner/mode cases and `OsStr` import. The separate network unit suite owns its loopback peer and response frames. Integration helpers live with their targets: subprocess invocation in `commands.rs`, CLI/output/ID helpers in `enrollment.rs`, local endpoints, relay listener and CLI helper in `network.rs`, and the synthetic peer `Fixture`, request ID, sample, `pty::Input`, private-session and prompt helpers in `unlock.rs`. The seven nested `pty::` tests already live in the integration target.
- **Daemon.** The inline suites own the listener parser closure and temporary backend, header and sysfs fixtures. The external network suite owns the loopback endpoints, server tasks, exchange/observation helpers, disposable input and request IDs. The external systemd suite owns `Fixture`, `mode`, `empty` and the source/ID/sample constants for temporary publications, fake procfs, history files and Unix sockets. The command integration suite owns its subprocess helper.
- **Shared target fixture.** Keep the separate `#[cfg(test)] impl Target` at `daemon/src/systemd/target.rs` lines 190–203. Both `systemd::target::tests` and `systemd::tests` call `Target::unavailable_fixture`. Moving the impl one level down would narrow its existing `pub(super)` method to the `target` scope and break the sibling caller. Keeping those 14 lines preserves the visibility declaration and both call sites.
- **Backend simulator.** `daemon/src/backend/simulator.rs` is already a 63-line test-only child with `Simulation`, its acceptance counter and gate, and `Observation`. In `backend.rs` the gated declarations are `pub(super) mod simulator;`, the `Backend::Simulated` and `Submission::Simulated` variants, match arms in `status`, `accept` and `result`, and the simulated deadline in `deadline`. Extracting variants or individual branches would require rewriting their enclosing items. Keep these hooks and the existing simulator path.
- **Core and protocol.** Core's inline tests own the self-spawn setup, loopback handshake/resumption closures and synthetic handshake metadata. The identity integration target creates disposable identities and filesystem fixtures inside its tests. Protocol vectors and malformed-frame fixtures are local to its five tests. All six inline suites carry their own test imports, including function-local imports. There is no separate `#[cfg(test)] use` in a production module. Preserve the Linux-only core assertion, FIFO imports/cases in core identity and CLI enrollment, and the platform-specific PTY expectations in CLI unlock.
- **Doctests.** Keep all four `compile_fail` fences on the types whose `Debug` formatting they reject: CLI `secret::Passphrase` (line 5), core `network::Payload` (98), protocol `UnlockFrame` (52) and `UnlockRequest` (65). They belong to the three library rustdoc harnesses. Moving them into private test files would lose the documented contract.

## Cargo and Nix consequences

The manifests use standard Cargo targets. Each file directly under a crate's `tests/` is a separate integration harness. Child modules under `src/` enter their existing unit harness through `mod tests;` only when `cfg(test)` is active. The proposal requires no manifest, feature, dependency, public API or integration-target changes. [Workspace manifest](../Cargo.toml)

The Nix Rust fileset includes the **entire `crates/` tree**, root manifest, lockfile and optional Cargo config. All six new files would be production derivation inputs even though release compilation excludes their modules. The filtered source and real package derivation identities therefore change. Linux builds both executable outputs from one derivation, so both store paths change. Formatting, workspace tests, Clippy and downstream consumers that reference the changed source or package paths can rebuild. The installer/system source also includes `crates/`. This report falls outside the Rust fileset. [Source filters](../nix/source.nix) · [Package outputs](../nix/package.nix) · [Flake checks](../flake.nix)

Crane's release and development `buildDepsOnly` archives use a dummy workspace derived from manifests, lock/config and Cargo target roots. The new child files introduce no targets. With the same toolchain and platform, the vendor input and both dependency derivations should retain their identities. This is a source-based prediction. The real builds restore the archives and compile the actual workspace. [Rust build definitions](../nix/rust-builds.nix) · [Pinned Crane dummy-source implementation](https://github.com/ipetkov/crane/blob/95e62def851e9d650f0eab63cb4f59a3306e20bd/lib/mkDummySrc.nix)

`workspace-tests` runs Cargo unit, integration and documentation tests. It sets `PEERUNLOCK_TEST_CLI` at compile time so the unlock/PTY integration target drives the installed release CLI. Direct Cargo uses its `CARGO_BIN_EXE_peerunlock` fallback when the override is absent. Keep this target, its exact-name child re-execution and the existing qualification commands. Darwin's workspace selection excludes the daemon. [CLI selection and PTY harness](../crates/cli/tests/unlock.rs) · [Workspace test derivation](../nix/rust-builds.nix)

## Implementation and validation plan

1. On the baseline and candidate, use the same native toolchain and target. Capture `cargo test --locked --workspace -- --list` with harness headers and compare sorted fully qualified names **per package and target**, including the four rustdoc entries. Ignore executable hash suffixes in the headers. On Darwin add `--exclude peerunlockd` and compare against the native Darwin baseline.
2. Extract each block in place as specified, register the new files with `git add --intent-to-add -- <paths>`, and compare each child against the baseline block interior after removing its outer indentation and applying the same rustfmt. A rustfmt preview on stdin rewrapped two protocol vectors and one core `let … else`. Check literal bytes, attributes, assertions, helpers and comments as well as names. The only parent diffs should replace the six blocks with declarations.
3. Compare full `cargo test --locked --workspace` results, including child runs and compile-fail tests. Run the contributor build, workspace formatting, all-target Clippy and `git diff --check`. For the mechanical change, the maintainer's acceptance command is `nix run .#qualify -- quick`. The existing comprehensive gate remains `nix flake check -L` at its documented triggers. [Contributor commands and platform selections](../CONTRIBUTING.md)
4. For a byte comparison on Linux, obtain both revisions' outputs with `nix build -L --no-link --print-out-paths .#peerunlock .#peerunlockd` on the same locked native builder. Hash the installed `bin/peerunlock` and `bin/peerunlockd` separately with SHA-256. On Darwin compare the installed CLI. Record the package paths separately from the file hashes. If bytes differ, locate the differing sections and check build IDs, embedded paths/locations, audit metadata or signing as applicable. A mismatch requires an explanation before drawing a behavioral conclusion.

**Investigation validation.** On x86_64 Linux, offline locked Cargo metadata and test listing succeeded. The full baseline `cargo test --offline --locked --workspace --quiet` passed all 85 discovered tests. No relocation, Nix build, privileged operation or before/after binary comparison was performed.

## Implementation results

Implementation began on `main` at `5f6a3eafa8569c50a8792a64aa59d9fafee193e1`, level with the local `origin/main`. This report was the sole working-tree change, already registered with intent-to-add. The six source and destination pairs in the extraction table above are the completed moves. The six new files were registered with intent-to-add, and the permanent convention was added to [AGENTS.md](../AGENTS.md#implementation-and-review).

For each pair, a byte comparison against the recorded line range from the starting commit verified that the parent differs only by the two-line registration and that the child equals the original block interior after removing one indentation level and applying rustfmt. The only additional reflow was in the two protocol vectors and one core `let … else`. This comparison covers every assertion, fixture, import, attribute and comment. It also verifies the original location and visibility of `Target::unavailable_fixture`. The Rust diff is confined to the twelve paths in the table.

Both `cargo test --locked --workspace -- --list` captures used Cargo 1.99.0 and rustc 1.99.1 on `x86_64-unknown-linux-gnu`. Matching Cargo executable artifacts to packages and target source paths distinguished the two `commands` harnesses. The sorted inventories matched byte-for-byte across all 14 harnesses, including fully qualified names and rustdoc source locations.

| Linux inventory | Before | After |
| --- | ---: | ---: |
| Unit tests | 48 | 48 |
| Integration tests | 33 | 33 |
| Compile-fail doctests | 4 | 4 |
| **Total** | **85** | **85** |

All candidate checks passed: `cargo build --locked --workspace`, `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace` (85 passed, zero failed or ignored), and `git diff --check`.

**Comprehensive qualification passed.** The maintainer reported a successful `nix flake check`. Fish recorded 846.49 seconds elapsed, 82.87 seconds of user CPU time and 5.21 seconds of system CPU time.

**Packaged executable comparison.** The maintainer hashed the installed x86_64 Linux musl executables from the baseline and the candidate. Both digests changed. Each SHA-256 below covers the executable file at the indicated path.

| Build | Executable path | SHA-256 |
| --- | --- | --- |
| Before | `/nix/store/gdrr9d0582dvviz1nlkds2xi188i7vhl-peerunlock-static-x86_64-unknown-linux-musl-0.1.0/bin/peerunlock` | `1e960ef005a865367ea5ec36976982c825672b38abd7089db57a97c3783473db` |
| After | `/nix/store/xlj5xbpqs593mfq0n6pxjq2v6bicbxwa-peerunlock-static-x86_64-unknown-linux-musl-0.1.0/bin/peerunlock` | `2d54d329b682067f087617896ffe3b44e670aa4e0eeaab80595040e4dde663e2` |
| Before | `/nix/store/0h07r7nf2ab1zpwmif1bpf4dqkmcjz62-peerunlock-static-x86_64-unknown-linux-musl-0.1.0-daemon/bin/peerunlockd` | `2174c89f42280a12da35f3aa48cea87c5acbf578248628f74626a90cb4b52e0f` |
| After | `/nix/store/11cjj479rfcgl93s3j28d4ii7mkbknsh-peerunlock-static-x86_64-unknown-linux-musl-0.1.0-daemon/bin/peerunlockd` | `3bdb27e1ea0ca4f8dd5e77282440eab3bc1aacd64048b3bb0bff731cc82ace56` |

**Both x86_64 Linux mismatches are explained.** The four supplied ELF copies matched the packaged hashes above. In each before/after pair, only the ordinary symbol table (`.symtab`) and its name string table (`.strtab`) had different section contents. Comparing decoded symbol records in any order found 188 renamed CLI symbols and 90 renamed daemon symbols. Normalizing just the trailing numeric `.llvm.<digits>` suffix made the complete symbol records match, including addresses, sizes and bindings.

Machine code, read-only and writable data, dynamic relocations and the embedded Cargo audit inventory (`.dep-v0`) matched byte-for-byte. The program headers were identical. Across all loadable segments the only changed byte was at file offset 40, in the ELF header's section-table offset (`e_shoff`). The different string-table lengths shifted that table's position in the file.

As an independent check, GNU `objcopy --strip-all` wrote temporary copies and `cmp` found each resulting pair byte-identical. The common SHA-256 was `de81dadafed3ff095fb1c2180d59e8c49d542826a8bdd8d063f30bed67c77f63` for the CLI and `c8a39337205e8426e47a878780e3f2069a96768dbb330e15f2daf024171909db` for the daemon. This closes the executable comparison for the supplied x86_64 Linux builds.
