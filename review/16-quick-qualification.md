# A4.2 — Quick qualification and encrypted-boot smoke

Starting revision `9ea320a0ef5bbbe37b4aa64ad4dea313fe7097ab`, with locked Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2`. The maintainer approved two levels. Use **quick** for ordinary implementation acceptance and **comprehensive** at milestones, before release and after material changes to security, integration or the qualification fixtures. Release runs the comprehensive level on the required baselines and native platforms. The A4 proposals to redefine the root gate, shorten the installed sequence to four boots or shorten runtime observation have been superseded. [Contributor policy and triggers](../CONTRIBUTING.md#maintainer-qualification) · [Historical A4 proposal](15-qualification-efficiency.md)

| Native system | Quick · `nix run .#qualify -- quick` | Comprehensive · `nix flake check -L` |
| --- | --- | --- |
| x86_64-linux | `peerunlock`, `peerunlockd`, `formatting`, `clippy`, `workspace-tests`, `qualify`, `smoke` | All seven plus `connectivity`, `unlock`, `unlock-cache`, `initrd-module`, `encrypted-boot`, `initrd-recovery-reserve`, `lab-installer` |
| aarch64-linux | Same seven | Same as x86 Linux except `lab-installer` |
| aarch64-darwin, x86_64-darwin | `peerunlock`, `formatting`, `clippy`, `workspace-tests` | Same four native client checks |

The flake's native check attribute names supply the packaged qualifier's inventory. Quick passes explicit attributes from that set to **one** local `nix build`. Looking up the names leaves the comprehensive VM derivations unevaluated. A new exported check automatically belongs to comprehensive qualification. The Linux package still compares its listed names with the exports. Apple Silicon's `arm64` maps to Nix's `aarch64-darwin`. Native Linux requires KVM and the `kvm` and `nixos-test` features for both levels. The optional fresh installed measurement remains Linux-only.

The locked run reads the checkout's lock and rejects updates, including in-memory re-resolution. Alternative baselines still resolve once to an exact SHA. `run BASELINE` executes the full gate. `check smoke BASELINE` builds the same constituent check individually and `log smoke FULL_NIXPKGS_SHA` retrieves its log. Preserve the release announcement verification before `nix run .#qualify -- run stable-26.11 --confirm-release`. [Qualifier and baseline receipts](../CONTRIBUTING.md#qualify-a-nixpkgs-baseline)

## Fixture and evidence

One client start and two cold server starts use the ordinary NixOS test driver. The client formats **two new regular files** in guest scratch using cryptsetup's loop-device support, LUKS2 and Argon2id with 32 MiB, four iterations and two lanes. It creates an ext4 root (256 MiB raw image) with a marker tied to this run's server ID and a separate swap (64 MiB raw). It closes each mapping before exporting the sparse image. QEMU attaches those files as virtio block devices to a two-vCPU, 2 GiB server. Nixpkgs' direct-boot launcher supplies the generated kernel, initrd and stage-2 init path. The public Nix store is a separate read-only VM mount. Both boots must mount the prepared encrypted device as `/`. [Smoke VM](../nix/tests/smoke.nix) · [Pinned VM facilities](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/nixos/modules/virtualisation/qemu-vm.nix)

The packaged CLI generates its private identity inside the client. The driver generates a separate server identity with the packaged daemon and gives the client its independently obtained public pin. The module emits literal authorized peer IDs into its unit. To enroll a fresh client without rebuilding the system inside a VM, the driver takes the generated initrd unit and substitutes its single reserved public ID. A private, ordinary newc suffix supplies the enrolled unit in systemd's higher-priority initrd unit directory and the credential source. Systemd delivers the latter via `LoadCredential` to the module's supported `runtimeIdentityFile`. The base image, the unit's executable, target, dependencies, containment and restart settings all come from the NixOS configuration. The fixture uses direct-only authenticated Iroh on the test VLAN. Private images and keys stay in the disposable VM or driver state. [Driver](../nix/tests/smoke.py) · [systemd unit search order](https://github.com/systemd/systemd/blob/v262/src/libsystemd/sd-path/path-lookup.c)

| Boot | Input and independent evidence required |
| --- | --- |
| Remote | In the systemd initrd both mappings start absent. Authenticated status for the pin must report an eligible request on a direct path. The existing PTY helper enters one disposable passphrase into the real CLI and requires its observed-unlocked diagnostic and exit 0. The guest checks the service start and the 64-byte, single-retirement history. The CLI reports no passphrase causality. |
| Manual | After a verified poweroff, the same disks boot under a different kernel boot ID. The client is off. The driver drops the NIC links and waits for the initrd to observe a disconnected VLAN, the root's pending publication and the stock serial agent reading with echo disabled. It enters one local answer. The expected history is its eight-byte header. An absent file is accepted only on the manual boot with no recorded service start. |
| Both | Check the locked-start marker from this boot, root and swap dm UUIDs, backing devices and unsuspended mappings. Require a read-write root on the expected device, its per-run marker, active encrypted swap and `multi-user.target`. Check for a surviving daemon process, UDP socket on port 4477 or unit credential. A new kernel loses the previous boot's mappings and password cache. |

The direct boot avoids EFI installation, an installer guest, an offline enrolled system build and copying a Nix store onto root. A minimal installed fixture would pay those setup costs again. A secondary-disk fixture would miss both switch-root and recovery of the encrypted root. The existing installed tests still verify an encrypted store, stock EFI publication, prior/current generations, invalid identities, offline recovery, interrupted submissions, shutdown, rate limiting and both OOM/KDF profiles. The runtime checks retain their real expiry waits, rejection, cache and race scenarios. Discovery, public relay, cellular and physical-system qualification retain their separate manual records.

## Reuse and performance

Quick targets the same package outputs, Cargo checks and smoke derivation exported by the root flake. The Linux packages share a release derivation with distinct outputs. Tests and Clippy continue to use the existing development dependency artifact. Smoke references the production outputs, imported module, generated system and individual fixture files, without a checkout path, revision string or additional Crane artifact. Relevant package, module or fixture changes can invalidate it. A documentation-only edit can reuse it. The qualifier reports the actual checkout, patch digest for tracked edits, native builder, resolved baseline, selected checks and elapsed time even when outputs are reused.

The previous comprehensive gate passed in **577 s**. The installed encrypted-boot fixture took about **467 s** and the runtime unlock fixture about **213 s**. These are historical measurements on overlapping work. The changed-Rust quick goal is **60–90 s**, with about **120 s** acceptable initially. An unchanged rerun may realize everything from cache and start zero guests.

After the console observer fix, the maintainer's x86_64-linux quick run passed in **85 s** (**86.28 s** wall time in Fish). The subsequent `nix flake check -L` exited **0** in **43.68 s** with the quick outputs already available. Its live log includes the comprehensive-only `lab-installer` check invoking the packaged launcher's help. The excerpts do not give a per-derivation breakdown or a changed-Rust timing.

## Maintainer measurement (Fish, native Linux with KVM)

Run the following blocks from the implementation checkout, on a disk-backed builder. Stop on a failed command. Keep the evidence directory outside the checkout. The activity format and builder-interval extraction are the same as in A4. [A4 activity-log procedure](15-qualification-efficiency.md#one-maintainer-run-fish-native-linux-with-kvm)

```fish
set e (mktemp -d)
set native (uname -m)-linux
set names peerunlock peerunlockd formatting clippy workspace-tests qualify smoke
git rev-parse HEAD > "$e/commit"
git status --short --branch > "$e/status"
git diff --no-ext-diff --no-textconv --binary HEAD -- > "$e/checkout.patch"
sha256sum "$e/checkout.patch" flake.lock Cargo.lock > "$e/hashes"
nix flake metadata --no-write-lock-file --json . > "$e/flake.json"
nix --version > "$e/nix-version"
nix config show --json | jq 'with_entries(select(.key | IN("system","cores","max-jobs","system-features","builders","substituters")))' > "$e/builder.json"
echo "Evidence in $e"

function activity
    set -l label $argv[1]
    set -e argv[1]
    set -l started (date +%s)
    command $argv 2>&1 | awk '{print systime(), $0; fflush()}' > "$e/$label.activity"
    set -l rc $pipestatus
    printf 'nix=%s logger=%s wall_seconds=%s\n' $rc[1] $rc[2] (math (date +%s) - $started) | tee "$e/$label.result"
    test $rc[1] -eq 0; and test $rc[2] -eq 0
end
activity quick nix run --no-write-lock-file .#qualify -- quick --log-format internal-json
```

Inspect the successful quick run and save a separate, warm evaluation of exactly its selected outputs. A cached log describes the build that produced the output. Use the activity stream to distinguish local builds, substitutions and already-valid outputs.

```fish
set select 'cs: builtins.mapAttrs (_: c: { drv = c.drvPath; out = c.outPath; }) (builtins.intersectAttrs { peerunlock=null; peerunlockd=null; formatting=null; clippy=null; workspace-tests=null; qualify=null; smoke=null; } cs)'
function quick_logs --argument-names label
    begin
        time nix eval --no-write-lock-file --json ".#checks.$native" --apply "$select" > "$e/$label-paths.json"
    end 2> "$e/$label-evaluation.time"
    jq -e 'length == 7' "$e/$label-paths.json"; or return 1
    nix path-info (jq -r '.[].out' "$e/$label-paths.json") > "$e/$label-realized"; or return 1
    for c in $names
        nix log (jq -r --arg c "$c" '.[$c].drv' "$e/$label-paths.json") > "$e/$label-$c.log" 2> "$e/$label-$c.stderr"
    end
end
quick_logs quick
rg 'Smoke |Verified (remote|manual) boot' "$e/quick-smoke.log"
rg 'Finished .+profile|test result:|Doc-tests' "$e"/quick-{peerunlock,workspace-tests,clippy}.log
```

If the implementation run did not include a representative Rust rebuild, use a disposable clone with the same uncommitted patch. This changes a compiled CLI help string, saves the edited receipt and restores the file byte-for-byte. The implementation checkout stays fixed.

```fish
git clone --quiet --no-hardlinks . "$e/edit"
pushd "$e/edit"
if test -s "$e/checkout.patch"
    git apply --intent-to-add "$e/checkout.patch"
end
set src crates/cli/src/main.rs
cp "$src" "$e/original.rs"
sed -i 's/Print the existing public ID/Display the existing public ID/' "$src"
rg -F 'Display the existing public ID' "$src"
git diff --no-ext-diff --no-textconv --binary HEAD -- > "$e/edit.patch"
activity edited nix run --no-write-lock-file .#qualify -- quick --log-format internal-json
set edited_status $status
if test $edited_status -eq 0
    quick_logs edited
end
cp "$e/original.rs" "$src"
cmp "$src" "$e/original.rs"
popd
test $edited_status -eq 0
```

Run the comprehensive gate **once** on the original implementation. Compare exact derivations and output paths and inspect the activity for reuse. To time an unchanged quick rerun separately, repeat the quick command with the activity label `unchanged`.

```fish
activity comprehensive nix flake check --no-write-lock-file -L --log-format internal-json
nix eval --no-write-lock-file --json ".#checks.$native" --apply "$select" > "$e/comprehensive-overlap.json"
diff -u "$e/quick-paths.json" "$e/comprehensive-overlap.json"
for log in "$e"/*.activity
    jq -Rr 'capture("^(?<t>[0-9]+) @nix (?<json>.*)$") as $l | ($l.json | fromjson) as $e | select(($e.action=="start" and $e.type==105) or $e.action=="stop") | [$l.t,$e.action,$e.id,$e.fields[0]] | @tsv' "$log" | awk -F '\t' '$2=="start" {t[$3]=$1; drv[$3]=$4} $2=="stop" && ($3 in t) {print $1-t[$3], drv[$3]; delete t[$3]}' > "$log.build-seconds"
end
jq -r '.[].drv' "$e/quick-paths.json" | sort -u > "$e/quick-drvs"
rg -F -f "$e/quick-drvs" "$e/comprehensive.activity.build-seconds"
```

The final search should return no matches. Check both exit statuses in each receipt and the full activity for transfers and incomplete builds. Report the shared release build once, workspace compilation/link and harness execution, Clippy, smoke initrd/image prerequisites, preparation, each startup, and remote/manual unlock-to-verified-boot intervals. Report overall quick wall time directly. Keep unchanged, changed-source and historical log timings distinct. For diagnosis use `nix build --no-link -L .#peerunlock .#peerunlockd` or `nix run .#qualify -- check smoke locked-unstable`.

## Validation boundary

The 16 offline qualifier and smoke-helper tests passed, including SIGINT, all four native selections, exact build targets, archive ownership and enrollment, and remote/manual retirement evidence. The lab and provisioning suites passed. The resource evidence suite skipped its `ss` fallback case because `ss` was unavailable, and its other cases passed. Python compilation, Bash syntax, ShellCheck, Fish procedure syntax, Tree-sitter parsing of both changed Nix expressions, and `git diff --check` passed.

Locked offline Cargo build, formatting and all-target Clippy passed. The first workspace test run failed the existing `pty::hidden_input_cancel_eof_signals_and_overflow_restore_echo` expected-newline assertion. The focused retry and a subsequent complete locked workspace test passed on the same Rust source. The cause of the first failure is unresolved.

The first native x86_64-linux smoke run (`j95s1r3v5fbdn5rkspirfcac98qjq70a-vm-test-run-peerunlock-smoke.drv`) passed the remote boot assertions and entered the cold offline subtest at driver time 29.81 s. The stock console agent started, but the readiness observer timed out before the driver entered the local answer. Quick failed. The observer referenced GNU grep only from shell text and discarded its errors. The pinned initrd builder requires explicit inclusion of such tools. The correction matches the root request with Bash builtins, as the installed fixture does, and logs the outstanding readiness condition. An unprivileged probe exercised the corrected observer with a real PTY and synthetic request, network and agent state. [Pinned initrd builder](https://github.com/NixOS/nixpkgs/blob/78cc855faf4382e44b781c23bf9f456b924ef0e2/pkgs/build-support/kernel/make-initrd-ng/README.md)

The passing native quick result covers both smoke boots on the corrected fixture. The maintainer confirmed the required comprehensive acceptance run passed on x86_64-linux. Native Darwin and published-release baseline runs remain unverified here.
