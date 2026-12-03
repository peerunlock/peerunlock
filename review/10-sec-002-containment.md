# Milestone 4.2.3b — initrd resource containment and safe restart

**Stage B qualification is complete at `11c1627be55b206bbff86219431560ca8d02b61d`.** The maintainer qualified the approved 64 MiB initrd service ceiling and abnormal-failure restart policy with the authoritative root `nix flake check -L` and four production-network lab boots. [Stage B qualification results](#stage-b-qualification-results)

**SEC-002 (Medium) is mitigated for experimental v0.1.0.** On 2026-12-01 the maintainer explicitly accepted the residual risk that an adversary able to reach the endpoint can repeatedly deny remote unlocking. This clears the SEC-002 release block. The underlying Iroh address-map defect remains tracked, and the maintainer anticipates a patch before release.

## Reviewed baseline

Stage B started on `main` at the accepted Stage A revision `d41c421b19ad11e7a0fbe672dd5477de4d62324c`, tracking `origin/main`. The initial working tree had no tracked edits and one untracked file, `peerunlock-stage-a.tar.gz`. The maintainer reports that root `nix flake check`, two independent automated measurements and four manual measurement boots succeeded at that baseline. The measurements below are the maintainer's. The maintainer retains the original automated archive.

The root lock pins Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2`. SHA-256 is `51471f831314b505d1b7d170cd50af18c5af1d6965989b4f9ed97dbb8b29da59` for Cargo.lock and `0d321ae8472fb90f7515dd30798cdad8ba3af5a49407bf33216504cd3f8fafee` for flake.lock. The Rust workspace, locks, Iroh 1.5.0, 32 application workers, DNS and HTTPS/Pkarr discovery, public relays, NAT traversal and direct-address operation carry forward from Stage A. [Historical security findings](07-security-review.md) · [Transport investigation](09-sec-002-003-transport.md) · [Identity provisioning qualification](08-sec-001-provisioning.md)

## Reference environment and collection

| Item | Reference build or source | Required live evidence |
| --- | --- | --- |
| Guest | Installed EFI guest, 2,048 MiB RAM, two vCPUs, 8 GiB disposable virtio disk. Installer uses 4,096 MiB and two vCPUs, client uses 768 MiB. | Kernel release, CPU count, MemTotal, MemAvailable and swap history in each boot. This is one reference profile. |
| Software | Nixpkgs `78cc855faf4382e44b781c23bf9f456b924ef0e2`, systemd 262.2, upstream tag commit `63511d7283d7d0e2a2fc28075481afaf1a7be8f5`. The historical locked guest reported NixOS `27.05pre-git (Axolotl)`. | Actual kernel, NixOS, stage-1 manager and EFI loader versions, boot ID, PeerUnlock revision and immutable source, Cargo.lock digest and exact Nixpkgs input. The production-network versions are recorded below. |
| Storage | Separate LUKS2 `cryptroot` (ext4, including the store) and `cryptswap`. Argon2id format requests 32,768 KiB and a 200 ms calibration time. Root has `tries=3` and discard. Both use `x-initrd.attach,password-cache=yes`. Swap attach follows root. | Record **both calibrated keyslots'** type, memory in KiB, time cost and lanes, real cryptsetup cgroup peaks and simultaneous headroom. Check both dm UUIDs and slaves, mount device, positive active swap and multi-user boot. |
| Network and service | Isolated VLAN, two enrolled clients, pinned installed server, direct bind `0.0.0.0:4477`. Production executable, real configured backend and append-provisioned synthetic identity. The measurement generation uses the exported service as configured. | Record control group, unit fragment and drop-ins, dependencies, timeouts, memory/task/FD policy, invocation and ancestor controls. Compare the separate unrestricted and enforced-relay lab profiles. |

The stock unit uses `Type=exec`, a 30 s start and job timeout, a 4 s stop timeout, `UMask=0077`, `LimitCORE=0` and `NoNewPrivileges=yes`. The daemon allows 32 workers and a one-second shutdown grace. The unit is wanted by `initrd.target`, requires the raw source device and, for this fixture, the separate secrets-copy unit. It follows networkd and configured resolved. Both switch-root and shutdown targets conflict with it and order after it. Cryptsetup and the console agent can run independently. [Exported unit](../nix/modules/peerunlock.nix) · [Installed configuration](../nix/tests/encrypted-system.nix) · [Historical installed boots](05-encrypted-boot.md)

The following Bash commands reproduce Stage A collection from the accepted revision on a native Linux KVM builder. Each invocation boots a fresh installation with independent KDF calibration and prints its private evidence directory. The caller needs KVM access and disk-backed scratch space for disks, closures and the offline installation. On the Stage B checkout the same driver measures the capped service. [Stage B gate and evidence retrieval](#validation-and-maintainer-handoff)

```sh
export TMPDIR="$(mktemp -d /var/tmp/pu-stage-a.XXXXXX)"
nix run .#qualify -- measure locked-unstable
nix run .#qualify -- measure locked-unstable
```

Each installation supplies two ordinary single-entry remote boots, a wrong entry followed by renewal and a fresh correct submission, a controlled post-retirement disconnect, two measured console boots with the daemon enabled, and a matched console boot on the same image with only the observer masked. The renewal runs an authenticated spare-client status query during the wrong-input interaction and records whether the unlock CLI is still running. The disconnect case also requires spare-client status while the first client awaits the stopped publisher. The two cases distinguish ordinary overlap from a deliberately extended observation. Both authorized identities, wrong pin, unauthorized access, held stale input, correct root/swap reuse and post-boot termination use the existing installed checks. [Driver](../nix/tests/encrypted-boot.py) · [PTY helper](../nix/tests/unlock-fixture.py)

### Reading the evidence

- Each measured scenario has `samples.tsv`, `units.jsonl` and `summary.json`. The masked control retains its unit events, actual device checks and timing. Also keep the client exit/diagnostic, renewal overlap record, builder provenance and command log. The summary includes per-unit sampled current median and maxima, largest observed kernel peak, process RSS in KiB, task/thread/FD counts, simultaneous rows at the three largest service/root/swap current readings and the lowest observed guest MemAvailable. Driver phase times have a bracketed stage-2 guest uptime reference. Guest uptime and manager monotonic timestamps provide the guest timeline. The alignment has transport and scheduling uncertainty.
- The observer is a sibling initrd service using the existing shell and tools. It starts before PeerUnlock's exec, sleeps 100 ms between passes and stops with the initrd. Each pass reads one guest memory snapshot and a sequence of service snapshots. Inspect the reported median and longest intervals. Per-cgroup `memory.peak` can include spikes between samples. A lifetime peak has no intrinsic event timestamp. Use same-pass `memory.current` for coincident pressure. RSS can share pages across processes. Kernel and socket/slab subcategories can overlap. Avoid summing RSS, category maxima, parent and child charges or independent lifetime peaks.
- The raw file records `memory.current`, `memory.peak`, selected `memory.stat` categories (anon, file, kernel, sock), both hierarchical and local memory events, and PID usage. Each observed daemon lifetime has its PID, cgroup inode, kernel path, systemd ControlGroup/InvocationID and ancestor chain through the root. Inspect controllers and subtree enablement on the **parents**, and high, max, swap and PID limits at each applicable level. The summary calculates the smallest applicable finite limit through the non-root hierarchy. A finite ancestor shares its allowance with siblings. The root lacks some leaf interfaces. `max`, an empty controller list, `NA` and numeric zero have different meanings. SwapTotal zero while awaiting root is independent of whether the kernel exports `memory.swap.max`.
- Timestamped rows are written in trusted per-boot `/run` before the cgroup disappears. The driver exports them after switch-root and before the next poweroff. A recreated cgroup starts a new peak counter. A reused cgroup can carry an earlier invocation's peak. Match PID, invocation and cgroup inode before assigning a peak to a restart. PID 1's available per-invocation resource and job fields supplement the samples. Small consumers can have no retained manager resource message at normal log level. A short generation, its last allocations, or a fast KDF may be missed. Inspect `evidence_gaps`, the last samples and the journal for each service. Mark missing observations pending. A missing memory controller, disabled ancestor or absent applicable limit prevents qualifying constrained operation on that kernel/initrd. If zero service swap is part of the guarantee, its live control is required too. Limit support to verified configurations or establish another qualified boundary.
- The observer accounts for its shell, helpers and charged output pages in its own unit. Use its peak, TSV size, sampling interval, and simultaneous guest MemAvailable. Compare timing and available manager peaks on the measured console boots with the masked control from the same installation. Cryptsetup peaks include the rest of its service, including the existing fixture hooks. Use the prompt baseline and actual KDF interval to interpret them. The observer consumes CPU and RAM and successive reads are not atomic. The 6,000-sample cap bounds output on a lab left waiting. The release reserve must cover measurement uncertainty. The collector reads counters, selected unit properties and process/FD **counts**. It captures no network frames, password messages, private identity data, process memory or environment. [Observer](../nix/tests/resource-observer.sh) · [Summary and selected journal fields](../nix/tests/resource-summary.py)

## Stage A measurement record

### Isolated direct-address installations

The maintainer independently installed guests A and B on the KVM qualification host. Each had 2,048 MiB configured RAM, two vCPUs, installed EFI systemd-boot and separate encrypted root and swap. The shipping daemon had no service-specific hard memory budget or automatic restart. Both installations used direct addressing and 32 MiB Argon2id with two lanes. The calibrated time costs across the installations were 19 and 20.

| Scenario | Run A service cgroup peak, MiB | Run B service cgroup peak, MiB |
| --- | ---: | ---: |
| Clean remote unlock | 4.23 | 4.33 |
| Repeated remote unlock | 4.02 | 4.15 |
| Wrong passphrase and renewal | 4.22 | 4.39 |
| Interrupted observation | 5.08 | 5.27 |
| Local console | 2.61 | 3.58 |
| Repeated local console | 3.83 | 3.58 |

Across the runs, the highest service peak was approximately 5.27 MiB, the highest process RSS 16.32 MiB, the maximum thread count 5 and maximum FD count 23. The lowest sampled guest MemAvailable was approximately 1,526 MiB. Root cryptsetup peaked at approximately 34.68 MiB, swap cryptsetup at 34.80 MiB and the observer at 2.48 MiB. The median sampling interval was approximately 120 ms.

All seven boots per installation succeeded, including the observer-disabled control. Both interrupted clients returned exit 5 and their guests subsequently completed encrypted boot. Remote submissions and console recovery produced the expected retirement-history sizes. The first invocation took approximately 450 s and the second 218.60 s end to end. The difference is consistent with build reuse. The workflow timings do not isolate compilation or attribute the difference to particular phases.

### Installed production-network guests

The maintainer independently installed an unrestricted and an enforced relay-only guest on the same KVM qualification host. Both used 4 GiB configured RAM, two vCPUs, Linux 6.18.65, systemd 262.2, unified cgroup v2, installed encrypted root and swap, the corrected SEC-001 identity appender, production Iroh discovery and public relays. The measurement-enabled lab ran the shipping daemon. The memory and PID controllers were available and enabled along the applicable hierarchy. Neither service had a finite service-specific memory or swap ceiling. Systemd's effective physical-memory maximum described the guest's environment.

| Measurement | Unrestricted remote | Relay remote | Relay after link interruption | Unrestricted console |
| --- | ---: | ---: | ---: | ---: |
| Service cgroup peak, bytes | 6,561,792 | 5,791,744 | 6,635,520 | 6,971,392 |
| Service cgroup peak, MiB | 6.26 | 5.52 | 6.33 | 6.65 |
| Median service charge, MiB | 6.00 | 5.52 | 5.36 | 6.29 |
| Maximum RSS, KiB | 18,932 | 18,292 | 19,016 | 19,224 |
| Maximum threads | 5 | 4 | 5 | 5 |
| Maximum FDs | 20 | 26 | 27 | 18 |
| Lowest MemAvailable, KiB | 2,589,412 | 2,583,212 | 2,592,576 | 2,587,376 |
| Samples | 167 | 185 | 608 | 63 |
| Retirement history, bytes | 64 | 64 | 64 | 8 |

All four summaries reported no evidence gaps. Each boot independently verified read-write root from `/dev/mapper/cryptroot`, approximately 1007 MiB of active encrypted device-mapper swap, active `multi-user.target` and no surviving daemon. The three remote boots each retired one request. The console boot retained only the eight-byte header. The interrupted boot establishes successful operation following the reported link interruption. The summary records the restricted guest's relay-filter dependency. Establishing the relay connection lifecycle or the path of a particular submission requires additional observation of that exchange.

Both guests used Argon2id **time cost 4, memory 1,048,576 KiB, two threads** on each volume. The LUKS2 digest has a separate iteration count.

| Guest | Root digest iterations | Swap digest iterations |
| --- | ---: | ---: |
| Unrestricted | 520126 | 523241 |
| Relay-only | 514007 | 524288 |

Each cryptsetup service peaked at approximately 1,028–1,029 MiB. Root and swap activation were sequential, so the two lifetime peaks describe different intervals. Lowest sampled MemAvailable was 2,583,212 KiB, approximately 2,523 MiB. This is substantial ordinary recovery headroom on the tested 4 GiB profile with realistic KDF settings. Stage A did not hold the proposed allowance resident during those KDFs.

## Approved budget and production policy

The highest ordinary Stage A service charge was 6,971,392 bytes (6.65 MiB). **67,108,864 bytes** provides about 9.6 times that peak and approximately 57.35 MiB of additional allowance. This allows for ordinary variability, temporary transport work, overlapping legitimate operations and future measured changes. Iroh supplies no maximum allocation bound from which to derive this value. The 64 MiB allowance is modest relative to the approximately 2,523 MiB available at the lowest sampled point on the 4 GiB profile.

The approval covers qualification of the two RAM/KDF combinations above. The 2 GiB measurements used inexpensive keyslots. Arbitrary KDF settings on a 2 GiB machine have no such evidence. The complete initrd, kernel, cryptsetup configuration, activation order, ancestor cgroups and other services determine the recovery reserve. There is no universal minimum RAM implied by these runs.

| Exported default | Effect |
| --- | --- |
| `MemoryAccounting=yes`, `MemoryMax=64M` | Charge the service to its cgroup. The kernel reclaims at the hard limit and may invoke a cgroup-local OOM. Transient overshoot is possible. |
| `MemorySwapMax=0`, `OOMPolicy=kill` | Zero service swap and kernel `memory.oom.group=1`. The scope is memory charged to this service. The client, kernel, password agent and cryptsetup can own other plaintext copies. |
| `Restart=on-abnormal`, `RestartSec=5s` | Systemd can recover from abnormal failures including fatal signals, timeouts and a service-local OOM. Ordinary nonzero application exit leaves the service failed closed. Explicit stop, switch-root and shutdown cancel recovery. |
| `StartLimitIntervalSec=60s`, `StartLimitBurst=3` | Initial start plus two rapid recoveries. A fourth start within this window is rejected. Slower failures can span windows. A rate-limited service can stay down until an explicit later start or a new boot. The failure and start-limit actions are both `none`. |

Each setting is a `lib.mkDefault` on the normal initrd systemd unit. The module check evaluates ordinary administrator assignments overriding all eight defaults. Startup-specific hard/swap limits are absent from the exported configuration. There is no new high watermark, task or FD limit, CPU quota, healthy restart timer or runtime-directory cleanup. An administrator override or different controller hierarchy changes the qualification basis. The service retains its raw-device, conditional provisioning, network and resolver dependencies, 30 s job/start timeouts, four-second stop timeout, one-second application grace and switch-root/shutdown ordering. [Exported policy](../nix/modules/peerunlock.nix) · [Module assertions](../nix/tests/initrd-module.nix) · [Pinned systemd cgroup application](https://github.com/systemd/systemd/blob/v262.2/src/core/cgroup.c) · [Kernel cgroup v2 interface](https://docs.kernel.org/admin-guide/cgroup-v2.html)

## Stage B qualification results

### Automated enforcement and local recovery

The maintainer ran `nix flake check -L` from the repository root. Both installed pressure fixtures reached the 67,108,864-byte ceiling in the real `peerunlock.service` cgroup. In each fixture one cgroup OOM killed three processes and systemd restarted the daemon once.

| Evidence | `encrypted-boot` (2 GiB, 32 MiB Argon2id) | `initrd-recovery-reserve` (4 GiB, 1 GiB Argon2id) |
| --- | ---: | ---: |
| Service cgroup kernel peak, bytes | 67,108,864 | 67,108,864 |
| Memory max events | 35 | 20 |
| OOM events | 1 | 1 |
| OOM-killed processes | 3 | 3 |
| OOM group-kill events | 1 | 1 |
| Service result | `oom-kill killed KILL` | `oom-kill killed KILL` |
| Root cryptsetup peak, bytes | 36,360,192 | 1,078,431,744 |
| Swap cryptsetup peak, bytes | 36,339,712 | 1,078,415,360 |

After enforcement, both guests recovered through the independent local console. About 56 MiB of synthetic shared memory stayed charged to the restarted daemon's cgroup and another 8 MiB to the control fixture through encrypted swap activation. The replacement daemon remained active with the same invocation throughout recovery. Both cgroups used zero swap, and the service recorded no further memory-limit or OOM events. Root and swap cryptsetup each reached the KDF memory requirement for its profile.

The gate also passed the regressions for abnormal restart, server identity and retirement-history continuity, stale request rejection, duplicate delivery prevention and interrupted client outcomes. It verified start-rate limiting, fail-closed startup on permanent identity or history errors, independent local recovery, explicit stop during restart backoff, and safe switch-root and shutdown. [Deterministic qualification coverage](#stage-b-qualification-coverage)

### Manual production-network boots

The maintainer installed two fresh measurement-enabled guests on the same KVM qualification host, one with unrestricted networking and one with enforced relay-only networking. Both booted through installed EFI systemd-boot with 4 GiB RAM, two vCPUs, Linux 6.18.65, systemd 262.2, unified cgroup v2 and separate encrypted root and swap. Both used the corrected SEC-001 identity provisioning, production Iroh discovery and relay infrastructure, and the exported Stage B service policy.

| Measurement | Unrestricted remote | Relay-only remote | Relay after link interruption | Unrestricted local console |
| --- | ---: | ---: | ---: | ---: |
| Final service cgroup peak, bytes | 6,258,688 | 5,726,208 | 6,950,912 | 6,533,120 |
| Final service cgroup peak, MiB | 5.97 | 5.46 | 6.63 | 6.23 |
| Median service charge, MiB | 5.71 | 5.25 | 6.23 | 5.97 |
| Maximum RSS, KiB | 18,560 | 17,968 | 19,208 | 18,756 |
| Maximum threads | 5 | 5 | 5 | 5 |
| Maximum FDs | 21 | 26 | 28 | 18 |
| Lowest MemAvailable, KiB | 2,583,064 | 2,591,124 | 2,583,004 | 2,511,412 |
| Samples | 140 | 114 | 375 | 59 |
| Retirement history, bytes | 64 | 64 | 64 | 8 |
| Resource-policy check exit | 0 | 0 | 0 | 0 |
| Client unlock exit | 0 | 0 | 0 | Not applicable |

On every boot, `lab-resource-summary --check-policy` returned 0 and verified effective `memory.max=67108864`, `memory.swap.max=0` and `memory.oom.group=1`. Systemd reported `MemoryAccounting=yes`, `OOMPolicy=kill`, `Restart=on-abnormal` and a five-second restart delay. The rate limit admits up to three starts within 60 seconds, counting the initial start. Both `FailureAction` and `StartLimitAction` were `none`.

Each boot recorded one service invocation, zero unexpected restarts and a final service result of `success exited 0`. All final local and hierarchical memory-limit, OOM, OOM-kill and OOM-group-kill counters were zero. Every summary reported zero evidence gaps and finished below the sample cap. The service-stop counters cover allocations through termination. On the ordinary relay-only boot the final peak of 5,726,208 bytes includes allocations after the last periodic sample.

The maintainer confirmed exit 0 for all three remote unlock invocations. The systemd backend's `ObservedUnlocked` result verifies that the target was open. Whether the submitted passphrase caused the unlock remains unknown. The console boot used no remote unlock invocation.

Post-boot checks independently verified read-write root from `/dev/mapper/cryptroot`, approximately 1007 MiB of active encrypted device-mapper swap, active `multi-user.target` and no surviving `peerunlockd` on all four boots. Each 64-byte remote history was consistent with an eight-byte header and one retired request. The console history held only the eight-byte header, consistent with zero retired remote requests.

The interrupted relay-only boot succeeded following the maintainer's reported controlled guest-link interruption. The resource summaries did not instrument the secret-bearing connection path or the relay reconnection lifecycle. The manual runs collected no new LUKS keyslot calibration measurements. The recorded lab keyslot values come from Stage A.

### Comparison with Stage A

| Scenario | Stage A peak, MiB | Stage B peak, MiB |
| --- | ---: | ---: |
| Unrestricted remote | 6.26 | 5.97 |
| Relay-only remote | 5.52 | 5.46 |
| Relay after interruption | 6.33 | 6.63 |
| Independent local console | 6.65 | 6.23 |

The highest ordinary Stage B peak, 6,950,912 bytes (6.63 MiB), used 10.36% of the ceiling and left 60,157,952 bytes (57.37 MiB) of headroom. The differences are consistent with ordinary run-to-run variability and give no indication of a meaningful resource regression. The 64 MiB ceiling provides substantial headroom for these measured configurations. An upper bound on ordinary transport allocations across other network conditions remains unknown.

The qualification establishes containment of service-charged memory and independent local recovery on the tested RAM and KDF profiles. Iroh's address maps can still grow until the service reaches its ceiling. An adversary able to reach the endpoint can repeatedly exhaust the allowance, interrupt authorized requests and deny remote unlocking. CPU, bandwidth, kernel and system-wide resource exhaustion remain separate risks. Recovery with other hardware or KDF settings and enforcement on a custom kernel or initrd without verified cgroup controller support remain unqualified. The client, kernel, password agent and cryptsetup can hold plaintext beyond the service boundary.

## Stage B qualification coverage

Stage A qualified the packaged queue reader, deterministic restart scenarios and a 32 MiB sibling allocator at the accepted baseline. Stage B removes the duplicate candidate policy and the sibling OOM test. Both installed generations now use the exported defaults. The root Linux gate includes two named checks. `encrypted-boot` adds one direct-address pressure boot on its existing 2 GiB installation. `initrd-recovery-reserve` uses the existing reserve derivation to install one 4 GiB guest with the realistic KDF and run only its pressure boot. All fault controls belong to disposable encrypted guests. The production binary and exported unit contain no allocator or interruption hook.

| Boundary | Required evidence on this revision |
| --- | --- |
| Effective policy while root is locked | Match manager MainPID and ControlGroup with the sampled daemon, cgroup inode and invocation. Walk the hierarchy through the root, checking parent controller availability/enablement and the smallest applicable hard/swap limit. Require leaf max 67,108,864, swap max 0 and OOM group 1. Require the initrd manager to be starting or initializing. Check memory accounting, startup properties, restart filter/delay, rate window/burst, inert failure actions, stop timeout, Before and Conflicts. Missing required interfaces fail qualification. |
| Ordinary use | Direct clean, repeat, renewal and lost-result boots record final per-invocation peak and local and hierarchical event counters before cgroup removal. Require a single successful service lifetime, peak below the ceiling and zero max/OOM/group-kill events. Review the numerical headroom. The manual production-network summaries run the same checks against locked-stage snapshots and final counters. |
| Enforcement on the real service | A fixed child of the pressure fixture joins the manager-reported live `peerunlock.service` leaf. Before allocating it requires the disposable initrd/virtio ports, pressure boot selector, fixture disk, tmpfs, expected manager MainPID/executable, matching kernel membership of daemon and child, exact kernel limits and guest/ancestor headroom. One 80 MiB `dd` read forces enforcement. Require local increments in `max`, `oom`, `oom_kill`, `oom_group_kill`, termination of allocator and daemon, systemd `oom-kill/killed/KILL`, a fresh PID after at least five seconds and exactly one admitted restart. Capture the kernel peak and manager states. |
| Local reserve after OOM | Reauthenticate the replacement daemon using the existing pin, verify the same header-only history inode and keep the real console available. Hold **56 MiB** of tmpfs pages charged inside the restarted daemon leaf. The control fixture holds the remaining **8 MiB**, leaving the daemon room to operate and keeping at least the full 64 MiB resident in the guest. Both groups have zero swap. Require their shmem/current charges and the same daemon invocation before console input and after both sequential KDFs. Compare local event counters across the held interval even if the cgroup was reused. The full-limit kill and the sustained recovery charge are distinct observations. |
| Correct local boot | One console entry, zero remote entries, header-only history, read-write root on the expected LUKS2 mapping, active encrypted swap on the other expected source, multi-user and no stage-2 daemon or listener. The 2 GiB pressure boot checks its 32 MiB keyslots. The 4 GiB boot requires 1,048,576 KiB, time 4 and two lanes for both keyslots. Each real cryptsetup service must also reach its profile's KDF charge, sampled from its kernel lifetime peak at attach completion. |
| After status and before submission | Hold a real CLI at the prompt, kill the daemon and authenticate the replacement with the same pin. Check the original history inode, authorize the spare client, reject the unlisted client and reject the old request ID. |
| After retirement and delivery | Freeze the verified cryptsetup publisher, observe its positive datagram queue and exactly one retirement, then kill the daemon before the result. Require CLI exit 5, rejection of the held duplicate, unchanged queue and 64-byte history on the same inode. Resume the publisher and verify actual boot. The client never automatically resubmits. Existing Rust tests cover incomplete frames, interrupted append, complete retirement followed by failed revalidation, reopening the history and checking the receiver for a second datagram. |
| No submission, rate limiting and persistent failures | Rapid signal deaths produce the initial start and two recoveries, then `start-limit-hit`. The console opens both volumes. Invalid and absent identity and corrupt history each require one ordinary exit 1, no scheduled restart and a console-only boot. The corrupt-history boot verifies that the partial record retains its original bytes and inode. A complete retirement preceding interrupted delivery remains spent across restart. |
| Stop boundaries | The regression cancels a pending restart explicitly and stays locked beyond its deadline. It observes console withdrawal during backoff, arms a fresh pending restart at the stock switch-root isolate boundary, and separately powers off a locked guest during backoff. Retain manager jobs and the host's start traces through the stop or guest exit. Switched boots require no subsequent daemon start, process or listening endpoint in stage 2. |

The stop recorder is confined to qualification images and captures final leaf counters, kernel peak and manager result in per-invocation files under `/run`. The console and cryptsetup never depend on the success of a pressure measurement. The stable retirement file `/run/peerunlockd.attempt` stays outside service-managed directories and contains no passphrase. After a lost result, check the target locally before considering a fresh interaction. [Installed driver](../nix/tests/restart-boot.py) · [Fault controls](../nix/tests/restart-fixture.sh) · [Device and pressure verification](../nix/tests/encrypted-guest.py) · [Retirement tests](../crates/daemon/src/systemd/tests.rs) · [Backend contract](../docs/SYSTEMD.md)

## Upstream and SEC-003

Stage A read-only tracking on 2026-11-30 found Iroh issue #4293 open. PR #4723 was open and unmerged at head `386279230cb1b1c49558117bb72de475226ad74a`, base `6509803a5349c46f08bfa94d182cb06e1c39a2a3`. This is a newer head than review 09 inspected. Issue #4545 and PR #4546 were open. Its head `14be2aa55c036ce9cd25a2d33a73188cfad794c4` exposes pending connection limits, a separate concern. The locked Iroh source remains `ea3bbb6ab41fa23816d7f9e3220ab77d444435b2`. Continue tracking the address-map proposals and review both map lifetimes in the released implementation before a dependency update. Retain the production containment and abnormal-failure restart policy after an upstream correction. [Transport investigation](09-sec-002-003-transport.md) · [Iroh #4293](https://github.com/n0-computer/iroh/issues/4293) · [PR #4447](https://github.com/n0-computer/iroh/pull/4447) · [PR #4723](https://github.com/n0-computer/iroh/pull/4723) · [Issue #4545](https://github.com/n0-computer/iroh/issues/4545) · [PR #4546](https://github.com/n0-computer/iroh/pull/4546)

**SEC-003 is a confirmed, non-blocking client availability risk accepted by the maintainer for experimental v0.1.0.** The HTTPS reader can buffer an oversized accepted response before signed-packet validation. An operator-triggered lookup and an accepted provider, its redirect destination, or a provider fault are material prerequisites. Ordinary publication of a valid signed record does not establish this capability. Practical client OOM remains unmeasured. Both DNS and HTTPS/Pkarr discovery remain enabled. Correction is deferred upstream. Reassess when Iroh, responder/redirect trust or lookup roles change, especially if the daemon starts outgoing address lookups. The client process allocates discovery responses outside the daemon's service cgroup. [SEC-003 investigation](09-sec-002-003-transport.md)

## Validation and maintainer handoff

The maintainer's final Stage A root gate passed at the accepted Stage A baseline. Earlier Stage A runs exposed a missing `unix_diag` and an unavailable queue-reader executable in the initrd. The accepted fixture supplies both, verifies netlink evidence and runs the reader in the unpacked image before generating the identity. Stage B retains those checks. [Queue-reader regression](../nix/tests/resource-evidence.py)

During Stage B implementation, local Linux validation passed for `cargo fmt --all -- --check`, `cargo build --locked --workspace`, `cargo test --locked --workspace` and `cargo clippy --locked --workspace --all-targets -- -D warnings`. `cargo audit` exited 0 at RustSec database `8cfccd2c20916f01964332b40623bc7cb8e1f211`, with no reported vulnerability and two informational warnings, unmaintained `chrono 0.4.45` (RUSTSEC-2026-0543) and yanked `sha2 0.11.2`.

The unprivileged qualifier, lab and provisioning suites passed. Resource-evidence regressions exercised counter resets/reuse, the manager/kernel policy check, rejection of a missing group kill and loss of the sustained reserve. The real `ss` fallback case needs the pinned binary supplied by the Linux gate and skipped here. Bash and Python syntax, structural checks of Nix delimiters/strings/interpolation, assembled installed-driver syntax for all three modes, and `git diff --check` passed. This jail lacks a Nix parser, ShellCheck and the pinned driver type checker. Nix evaluation/builds, VM boots, live cgroups, encrypted devices and public networking were outside local validation.

All 11 offline qualifier tests passed after consolidating the gate. They cover check listing, individual reserve builds and exact-revision logs with mocked Nix commands on both Linux architectures. The locked and published-stable full-run tests each expect one flake check. The Linux `qualify` check also compares the packaged list with the flake's actual native check names.

On 2026-11-30 the maintainer reported that root `nix flake check` passed after consolidation. The working-tree patch saved for that earlier report is relative to `d41c421b19ad11e7a0fbe672dd5477de4d62324c` and has SHA-256 `b771b0b254b7abda1988e179b3d6cf3b89327b372f0c999fddcbdf2eb62302b3`.

The maintainer's authoritative Stage B run at `11c1627be55b206bbff86219431560ca8d02b61d` passed with the following root command.

```sh
nix flake check -L
```

Use the output paths from the successful run or use `nix path-info` with the exact source snapshot that passed. Both installed test derivations include the flake source path, so later documentation edits can change the paths. Archive both output directories and the gate log with the source revision, local patch, lock digests and builder identity. Each output contains the pressure record, guest/KDF metadata and a `restart-pressure/` directory with the policy snapshot, restart states, manager unit events and attempted-start trace. The 2 GiB output also contains ordinary-stop counters, client results and the other restart scenarios.

```sh
system="$(uname -m)-linux"
out=$(nix path-info ".#checks.$system.encrypted-boot")
reserve_out=$(nix path-info ".#checks.$system.initrd-recovery-reserve")
for check_out in "$out" "$reserve_out"; do
  cat "$check_out/pressure.json" "$check_out/pressure-guest.txt"
  ls "$check_out/restart-pressure"
done
cat "$out"/*-stops.json "$out/restart-limit/states.txt" "$out/restart-switch/starts.trace" "$out/pending-poweroff.trace"
```

For diagnosis, `qualify check` builds one named check and `qualify log` retrieves its existing log at the recorded Nixpkgs revision. The full gate already covers both installed profiles. The examples use this checkout's locked revision.

```sh
nix run .#qualify -- check initrd-module locked-unstable
nix run .#qualify -- check encrypted-boot locked-unstable
nix run .#qualify -- check initrd-recovery-reserve locked-unstable
nix run .#qualify -- log encrypted-boot 78cc855faf4382e44b781c23bf9f456b924ef0e2
nix run .#qualify -- log initrd-recovery-reserve 78cc855faf4382e44b781c23bf9f456b924ef0e2
nix build --no-write-lock-file --no-link -L .#peerunlock .#peerunlockd
```

The manual lab procedure describes collection of the service-stop records, client exits and independent boot evidence. For a lab package build failure on x86_64 Linux, use `nix build --no-write-lock-file --no-link -L .#lab`. The optional `nix run .#qualify -- measure locked-unstable` collects new direct measurements when investigating variability. [Focused manual procedure](../docs/LAB.md#initrd-resource-measurements)
