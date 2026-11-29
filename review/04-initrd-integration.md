# Milestone 3.1 initrd integration review

Base `65e567b90af70d63375b197935cf33ce7cb6881d`. The maintainer reported that `nix flake check` passed after the `directBind` fix. The Linux checks cover module evaluation, initrd image inspection, package builds and the connectivity, unlock and unlock-cache VM regressions. Nix evaluation, image builds, bootloader installation and encrypted boot were not executed in the agent environment.

## Change inventory

| Files | Responsibility |
| --- | --- |
| `flake.nix`, `nix/package.nix`, `nix/modules/peerunlock.nix` | Export the module, build against the importing Linux package set, derive the target and configure one optional initrd service. |
| `nix/tests/initrd-module.nix` | Positive and negative configuration checks, packaged generator, unit and image inspection, paired image-size measurements. Only public IDs and filenames enter the fixture. |
| `crates/daemon/src/systemd.rs`, `systemd/{target,tests}.rs` | Append-only retirement history, bounded restart validation and ordinary NixOS attach arguments. |
| `crates/daemon/src/network{.rs,/tests.rs}`, `crates/daemon/Cargo.toml` | Close admission on shutdown and allow an accepted result a short delivery window. Use Tokio's existing sync feature in the daemon. |
| `crates/cli/src/main.rs`, `crates/cli/tests/unlock.rs`, `nix/tests/unlock-fixture.py` | Return 0 for observed unlock, check the unknown-cause message and update the runtime VM expectation. Wire code 7 is unchanged. |
| `Cargo.lock` | Targeted security update to curve25519-dalek 5.1.0. No new crate, input or version change elsewhere. |
| `docs/{NIXOS,SYSTEMD,IDENTITIES,USER-FLOWS,PROTOCOL,THREAT-MODEL}.md`, `README.md`, `CONTRIBUTING.md`, `ROADMAP.md` | Installation, limitations, operating contract and qualification ownership. |

## Security and compatibility decisions

The module scopes its configuration to `boot.initrd.services.peerunlock`. The selected crypttab entry supplies the mapping and canonical LUKS UUID. The pinned NixOS LUKS module emits `-` for the empty keyfile, can omit all options, and emits discard/workqueue flags from the existing device settings. The systemd 262.2 generator emits six argv entries including the executable, even for empty options. It consumes the device job timeout itself. The NixOS per-device passphrase job timeout remains administrator-controlled. The default cache policy is untouched. [NixOS LUKS source](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/system/boot/luksroot.nix) · [Generator service writer](https://github.com/systemd/systemd/blob/v262.2/src/shared/generator.c)

The packaged generator launches its configured bindir's systemd-cryptsetup. Nixpkgs wraps this file to set the token library path. The module selects the known underlying executable in the initrd's selected systemd, and the daemon independently verifies the live inode and request descriptors. The check inspects generated ExecStart, the binary wrapper's embedded target path, the daemon's ELF interpreter/libraries and both network services in the cpio listing. N0 uses system DNS and compiled-in WebPKI roots. The module leaves NIC selection, addresses, routes, clock and physical connectivity to the host. [Pinned wrapper](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/os-specific/linux/systemd/default.nix#L678-L685) · [Locked relay TLS implementation](https://docs.rs/iroh-relay/1.5.0/src/iroh_relay/tls.rs.html)

The two identity interfaces cover ordinary installation-time append and externally managed stage-1 files or systemd credentials. The first opts into plaintext in a boot artifact. It contributes no secret source to the generic store-copy fallback. Signed workflows must supply an external runtime credential. An identity, its ancestors, its provisioning service, root and the initrd filesystems are trusted. Old generations can still authenticate revoked peers or expose an old seed. The unit uses UID 0 with core dumps disabled, a private umask and no new privileges. The service ordering and four-second stop limit are specified in the [integration guide](../docs/NIXOS.md).

On per-boot tmpfs, append before revalidation and before send. A stable locked inode retains every spent request and socket number, preventing an older publication from becoming eligible after a second handoff. An incomplete append prevents restart, a complete append retires the request even if send never ran, and no bytes appended means no delivery started. A header distinguishes a newly initialized history from an existing truncated file. The format includes redundant inverted fields and a 128-entry cap. An old 2.3 record needs local recovery or a new boot. Reliability depends on sole-writer ownership of the runtime file and directory. [Retirement format and recovery](../docs/SYSTEMD.md#outcomes-and-recovery)

A Tokio watch read guard spans only the synchronous acceptance call. Publishing shutdown therefore orders the admission cutoff with local handoff. Neither that guard nor the secret frame crosses an observation await. Incomplete workers abandon admission. Workers that already accepted can finish during the one-second grace period. A verified mapping, a new prompt and an interrupted result remain distinct. Root mounting, network teardown and switch-root can still outrun response delivery.

## Development evidence and live audit

The agent ran the locked workspace build, formatting check, Clippy on all targets with warnings denied, the workspace tests and `git diff --check` on x86_64 Linux with Rust 1.99.1. The 65 tests including doctests cover authenticated loopback, PTY exits, fixed protocol vectors, rejection, cancellation, timeouts, temporary Unix sockets and synthetic procfs/sysfs. Added cases exercise default/SSD attach arguments, partial writes, full-sized damaged entries, historical replay, capacity, restart exclusion and accepted versus interrupted shutdown. The runtime VM helper and embedded image-inspection Python parsed successfully with placeholder Nix interpolations. No host password-agent directory, encrypted device, production identity or public relay was used.

On 2026-11-29 cargo-audit 0.22.2 scanned 368 locked packages against 1,589 advisories at RustSec revision `ea5dfbd1213db9152043a034f2838f9cbf7a2585` (2026-11-29). The base lockfile exited 1 on the curve25519-dalek 5.0.0 AVX-512 scalar multiplication advisory. The native inverse tree includes Iroh and ed25519-dalek. Updating only that locked crate to 5.1.0 gave exit 0 and zero reported vulnerabilities. One informational unmaintained warning remains for chrono 0.4.45 through netwatch's Windows dependencies, including wmi. The native Linux inverse tree for chrono is empty. No advisory was suppressed and the Nix checks do not consult the live database. [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620) · [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)

## Size and maintainer qualification

The maintainer's first flake check stopped during evaluation of `directBind`, before the image check ran. The module now uses POSIX bracket expressions for IPv6 literals. An independent C++ extended-regex check reproduced the original invalid escape and passed three positive and six negative cases against the corrected module expression. The module check also exercises bracketed and unbracketed IPv6.

The local `cargo build --release --locked -p peerunlockd` binary was **17,953,496 bytes**. The executable plus unique regular ELF files listed by its interpreter totaled **22,184,928 bytes**, including glibc 2.44's loader, libc, libm and GCC 16.2's libgcc_s. Iroh, its QUIC/TLS stack and application code are linked into the executable. Nix package closure size also counts referenced store outputs.

The maintainer measured the Nix-packaged daemon and the paired compressed initrd images:

| Measurement | Bytes | MiB |
| --- | ---: | ---: |
| Packaged daemon executable | 17,669,432 | 16.85 |
| Complete Nix runtime closure | — | 63.8 |
| Initrd with PeerUnlock disabled | 32,674,891 | 31.16 |
| Initrd with PeerUnlock enabled | 39,046,415 | 37.24 |
| Additional compressed initrd size | 6,371,524 | 6.08 |

PeerUnlock increases the compressed initrd size by approximately 19.5%
under the qualified configuration. The measurement excludes
bootloader-appended secrets. These measurements establish a baseline for
future regression tracking; no size optimization is currently required.

Run on a native supported Linux Nix builder with KVM from the project root:

```sh
system="$(uname -m)-linux"
nix build .#peerunlock
daemon="$(nix build --no-link --print-out-paths .#peerunlockd)"
stat -Lc '%s' "$daemon/bin/peerunlockd"
nix path-info --closure-size "$daemon"
nix path-info --recursive --size "$daemon"

check="$(nix build -L --no-link --print-out-paths ".#checks.$system.initrd-module")"
cat "$check"/{daemon-bytes,disabled-initrd-bytes,enabled-initrd-bytes}
echo "$(( $(cat "$check/enabled-initrd-bytes") - $(cat "$check/disabled-initrd-bytes") )) additional compressed bytes"

nix build -L ".#checks.$system.connectivity"
nix build -L ".#checks.$system.unlock"
nix build -L ".#checks.$system.unlock-cache"
nix flake check -L
```

The image pair uses the same LUKS, networking, kernel and compression settings. The metric excludes bootloader-appended secrets. For Milestone 3.2, exercise a disposable encrypted root with separate shared-passphrase encrypted swap, local recovery with missing credentials/networking or failed service, incorrect input and renewal, switch-root with an active observer, post-switch absence of the daemon, lost results and the existing service-failure/deadline cases. Verify actual mapping contents and swap activation, the number of interactions, and timings on the slowest supported builder.
