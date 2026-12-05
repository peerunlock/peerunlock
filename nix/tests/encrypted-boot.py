# Included by encrypted-boot.nix in the NixOS test driver.
import hashlib
import json
import re
import runpy
import shlex
import time
from datetime import timedelta

short = timedelta(seconds=35)
boot_limit = timedelta(minutes=3)
install_limit = timedelta(minutes=20)
started = time.monotonic()
profile = "reserve" if reserve else "direct"
two_generations = not (measure or reserve)
client.start()
installer.start()
installer.wait_for_unit("multi-user.target", timeout=boot_limit)
client.wait_for_unit("multi-user.target", timeout=boot_limit)


def public(vm, command):
    value = vm.succeed(command, timeout=short).strip()
    assert re.fullmatch("[0-9a-f]{64}", value)
    return value


def power_off(vm):
    # The guest may close its shell as soon as PID 1 queues poweroff.
    vm.execute("systemctl --no-block poweroff", check_return=False, check_output=False, timeout=short)
    vm.wait_for_shutdown(timeout=boot_limit)
    assert vm.process is not None and vm.process.returncode == 0, f"{vm.name} exited abnormally during poweroff"


with subtest("Offline enrollment and build before server key generation"):
    ids = [public(client, f"peerunlock --identity-file /run/{key}.key init")
           for key in ("client", "spare", "other")]
    assert len(set(ids)) == 3
    peers = shlex.quote(json.dumps({"laptop": ids[0], "spare": ids[1]}))
    installer.succeed("install -d -m 0700 /tmp/enrollment",
                      f"cp {enrollment_flake} /tmp/enrollment/flake.nix",
                      f"echo {peers} > /tmp/enrollment/peers.json",
                      "nix --extra-experimental-features 'nix-command flakes' build --offline "
                      "--out-link /run/installed-system path:/tmp/enrollment",
                      timeout=install_limit)
    if two_generations:
        # Use only the pristine candidate image, before creating the server
        # identity. The chroot cannot resolve missing tools from the installer.
        with subtest("Execute the queue tools from the built regression initrd"):
            installer.succeed("""
                probe_root=$(mktemp -d /var/lib/peerunlock-initrd.XXXXXXXX)
                trap 'rm -rf -- "$probe_root"' EXIT
                (cd "$probe_root" && gzip -dc /run/installed-system/initrd | cpio --quiet -id)
                chroot "$probe_root" /bin/ss -V
                row='u_dgr ESTAB 5 0 /run/systemd/ask-password//sck.abc 7 * 0 users:(("fixture",pid=42,fd=3)) <-> ino:7 dev:0/1'
                queued=$(chroot "$probe_root" /bin/fixture-publisher-queue 42 <<< "$row")
                test "$queued" = 5
            """, timeout=boot_limit)
        installer.succeed("nix --extra-experimental-features 'nix-command flakes' build --offline "
                          "--out-link /run/prior-system path:/tmp/enrollment#prior",
                          f"test /run/prior-system/sw/bin/peerunlockd -ef {daemon_package}/bin/peerunlockd",
                          timeout=install_limit)
    installer.succeed(f"test /run/installed-system/sw/bin/peerunlockd -ef {daemon_package}/bin/peerunlockd",
                      "test -s /run/installed-system/initrd && test ! -e /run/fixture-key",
                      "install -d -m 0700 /run/fixture-key", timeout=short)
    sid = public(installer, "peerunlockd --identity-file /run/fixture-key/identity init")
    assert sid not in ids
    client.succeed(f"peerunlock --enrollment-dir /run/test-pins pair installed {sid}", timeout=short)
    for machine in (client, installer):
        machine.succeed(f"echo {sid} > /run/test-server-id", timeout=short)
    addr = "192.168.1.3:4477"
    client.succeed(f"echo {addr} >/run/test-address", timeout=short)

with subtest("Install onto the disposable encrypted disk with stock systemd-boot"):
    if two_generations:
        installer.succeed(f"{provision_test} sources /run/installed-system", timeout=boot_limit)
    keyname = "previous" if two_generations else "identity"
    first_system = "/run/prior-system" if two_generations else "/run/installed-system"
    installer.succeed(f"{install_helper} prepare {profile}", timeout=boot_limit)
    installer.succeed("install -d -m 0700 /mnt/etc/peerunlock",
                      f"mv /run/fixture-key/identity /mnt/etc/peerunlock/{keyname}",
                      f"{provision_test} setup",
                      timeout=short)
    assert public(installer, f"peerunlockd --identity-file /mnt/etc/peerunlock/{keyname} id") == sid
    installer.succeed(f"nixos-install --root /mnt --system $(readlink -f {first_system}) "
                      "--no-channel-copy --no-root-passwd </dev/null", timeout=install_limit)
    installer.succeed(f"{install_helper} inspect /mnt {first_system} {keyname} {archive_reader}", timeout=boot_limit)

    if reserve:
        installer.succeed(f"{install_helper} select-fault restart-pressure /mnt/boot", timeout=short)
    if two_generations:
        with subtest("Reject a new generation before exposure and retain the bootable prior generation"):
            installer.succeed(f"{provision_test} reject $(readlink -f /run/installed-system) {boot_installer}",
                              timeout=install_limit)
    installer.succeed("install -d -m 0700 /mnt/root",
                      f"install -m 0644 {verifier_source} /mnt/root/qualification.py",
                      f"install -m 0644 {resource_summary} /mnt/root/resource-summary.py",
                      f"install -m 0644 {archive_reader} /mnt/root/newc.py",
                      "umount -R /mnt", "cryptsetup close cryptswap", "cryptsetup close cryptroot",
                      "udevadm settle && test ! -e /dev/mapper/cryptroot && test ! -e /dev/mapper/cryptswap",
                      timeout=boot_limit)
    power_off(installer)
    server.state_dir = installer.state_dir


event_log = server.state_dir / "peerunlock-events"
marks = {}


def wait_events(expected, limit):
    # L = locked, C/A/H = console ready (ordinary/absent identity/invalid history),
    # P = publisher stopped, R = request retired,
    # U = root attach completed, B = installed stage-2 test service started.
    def matches(last):
        with event_log.open("rb") as stream:
            observed = stream.read(len(expected) + 1)
        if observed == expected:
            return True
        assert expected.startswith(observed), f"out-of-order boot events {observed!r}, expected {expected!r}"
        assert not last, f"timed out with boot events {observed!r}, expected {expected!r}"
        return False

    retry(matches, timeout=limit)


def status(key="client", peer="installed"):
    return f"peerunlock --enrollment-dir /run/test-pins --identity-file /run/{key}.key status {peer} --direct-addr {addr}"


def wait_status(state, key="client", timeout=short):
    expected = shlex.quote(f"installed[[:space:]]+{state}[[:space:]]+direct")
    client.wait_until_succeeds(status(key) + " | grep -Ex " + expected, timeout=timeout)


def start_locked(scenario, console_events=b"LC"):
    client.succeed("truncate -s 0 /run/test-remote-{entries,prompts}", timeout=short)
    event_log.write_bytes(b"")
    start = time.monotonic()
    marks.clear()
    marks["server_start"] = start
    server.start()
    if scenario == "offline":
        server.block()
    if scenario in ("clean", "repeat", "renew", "link-loss", "restart-observe", "restart-shutdown"):
        locked = b"LP" if scenario == "link-loss" else b"L"
        wait_events(locked, boot_limit)
        wait_status("awaiting unlock", timeout=boot_limit)
        marks["authenticated_pending"] = time.monotonic()
        print(f"{scenario}: startup to authenticated pending {time.monotonic() - start:.3f}s")
        wait_events(locked, short)
    else:
        wait_events(console_events, boot_limit)


def job(unit, action, identity="client"):
    client.succeed('systemd-run --setenv=PATH="$PATH" '
                   f"--unit={unit} {client_helper} interact {action} {identity}", timeout=short)
    client.wait_for_file(f"/run/{action}-ready", timeout=short)


def milestone(expected=b"LUB"):
    wait_events(expected, boot_limit)
    server.wait_for_unit("multi-user.target", timeout=boot_limit)
    return time.monotonic()


def verify(attempts, entries, fault="none", scenario=None):
    measured = int(client.succeed("wc -l < /run/test-remote-entries", timeout=short))
    assert measured == entries
    prompts = int(client.succeed("wc -l < /run/test-remote-prompts", timeout=short))
    print(f"remote CLI prompts opened {prompts}, PTY passphrase entries {measured}")
    devices = server.succeed(f"python3 /root/qualification.py verify {sid} {attempts} {fault} {profile}", timeout=short).strip()
    print(devices)
    nixos = server.succeed("nixos-version", timeout=short).strip()
    manager = server.succeed("systemctl show -P Version", timeout=short).strip()
    assert nixos and manager, "missing installed NixOS or systemd manager version"
    print(f"NixOS {nixos}, systemd {manager}")
    info = server.succeed("SYSTEMD_COLORS=0 bootctl --no-pager status", timeout=short)
    product = re.search(r"Current Boot Loader:\s+Product: (systemd-boot [^\n]+)", info)
    assert product, "bootctl did not identify systemd-boot as the current EFI loader"
    print(product[1])
    if fault == "restart-pressure":
        guest = server.succeed("uname -r && nproc && head -n 1 /proc/meminfo", timeout=short)
        (server.out_dir / "pressure-guest.txt").write_text(
            f"installed source {installed_source}\ndaemon {daemon_package}\n"
            f"nixpkgs {nixpkgs_revision}\nCargo.lock {cargo_lock_sha256}\n"
            f"{nixos}\n{manager}\n{product[1]}\nconfigured RAM {4096 if reserve else 2048} MiB\n{guest}\n{devices}\n")
    # Both timestamps are from this boot and the same guest monotonic clock.
    root_at = float(server.succeed("cat /run/fixture-root-open", timeout=short))
    normal_at = int(server.succeed("systemctl show -P ActiveEnterTimestampMonotonic multi-user.target",
                                   timeout=short)) / 1_000_000
    assert 0 < root_at <= normal_at
    print(f"root cryptsetup completion to multi-user.target {normal_at - root_at:.3f}s")
    if not measure and scenario in ("clean", "repeat", "renew", "link-loss"):
        stops = json.loads(server.succeed("python3 /root/resource-summary.py --service-stops", timeout=short))
        headroom = runpy.run_path(resource_summary)["check_ordinary"](stops)
        print(f"{scenario}: ordinary peak left {headroom} bytes below MemoryMax")
        (server.out_dir / f"{scenario}-stops.json").write_text(json.dumps(stops) + "\n")
    if measure:
        assert scenario
        out = server.out_dir / scenario
        out.mkdir()
        journal = server.succeed("python3 /root/resource-summary.py --unit-events", timeout=short)
        (out / "units.jsonl").write_text(journal)
        summary: dict = {}
        if scenario == "console-control":
            server.succeed("test ! -e /run/peerunlock-resources.tsv", timeout=short)
            summary["observer"] = "masked"
        else:
            raw = server.succeed("cat /run/peerunlock-resources.tsv", timeout=boot_limit)
            (out / "samples.tsv").write_text(raw)
            summary = runpy.run_path(resource_summary)["summarize"](raw, journal)
            summary["service_stops"] = json.loads(server.succeed("python3 /root/resource-summary.py --service-stops",
                                                                 timeout=short))
        before = time.monotonic()
        guest_uptime = float(server.succeed("cut -d' ' -f1 /proc/uptime", timeout=short))
        after = time.monotonic()
        summary.update(measurement_checkout, nixpkgs=nixpkgs_revision,
                       cargo_lock_sha256=cargo_lock_sha256,
                       nixos=nixos, systemd=manager, loader=product[1], devices=devices,
                       guest_mib=2048, vcpus=2, scenario=scenario, target_at=normal_at, root_at=root_at,
                       driver_monotonic=marks, clock_alignment=dict(before=before, guest=guest_uptime, after=after))
        (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    return normal_at - root_at


def next_boot(fault="none"):
    server.succeed(f"python3 /root/qualification.py select-fault {fault}", timeout=short)
    power_off(server)


baseline = []
results = []
for scenario in (() if reserve else ("clean", "repeat", "renew")):
    with subtest(f"Installed remote boot: {scenario}"):
        start_locked(scenario)
        if scenario == "clean":
            assert client.succeed(status("spare"), timeout=short).split() == ["installed", "awaiting", "unlock", "direct"]
            assert "unauthorized" in client.fail(status("other"), timeout=short)
            assert "server identity verification failed" in client.fail(status(peer=ids[2]), timeout=short)
        elif scenario == "repeat":
            # Leave a real CLI at its hidden prompt through the cold restart.
            job("across-boots", "held-stale")
        else:
            client.succeed("touch /run/held-stale-continue", timeout=short)
            client.wait_for_file("/run/held-stale-verified", timeout=short)
            action = "measure-renew" if measure else "renew"
            marks["wrong_and_renew_start"] = time.monotonic()
            renewal = client.succeed(f"{client_helper} interact {action}", timeout=boot_limit)
            print(renewal)
            if measure:
                (server.out_dir / "renewal.txt").write_text(renewal)
            marks["wrong_and_renew_complete"] = time.monotonic()
            assert client.succeed(status(), timeout=short).split() == ["installed", "awaiting", "unlock", "direct"]
            wait_events(b"L", short)
        client.succeed("rm -f /run/boot-{continue,ready,result}", timeout=short)
        job(f"unlock-{scenario}", "boot", "spare" if scenario == "repeat" else "client")
        start = time.monotonic()
        marks["release_remote_submission"] = start
        client.succeed("touch /run/boot-continue", timeout=short)
        reached = milestone()
        if scenario == "repeat":
            server.succeed("test /run/current-system -ef /nix/var/nix/profiles/system", timeout=short)
        client.wait_until_succeeds("test -s /run/boot-result", timeout=boot_limit)
        exit_code, seconds, message = client.succeed("cat /run/boot-result", timeout=short).strip().split(" ", 2)
        results.append(int(exit_code))
        if measure:
            (server.out_dir / f"{scenario}-client.txt").write_text(f"{exit_code} {seconds} {message}\n")
        print(f"{scenario}: PTY submission to exit {exit_code} in {seconds}s ({message}); "
              f"driver release to observed multi-user.target {reached - start:.3f}s")
        attempts = 2 if scenario == "renew" else 1
        baseline.append(verify(attempts, 4 if scenario == "renew" else 1, scenario=scenario))
        print(server.succeed("journalctl -b -o short-monotonic --no-pager -u peerunlock.service "
                             "-u initrd-switch-root.service", timeout=short))
        if scenario == "clean" and not measure:
            server.succeed("python3 /root/qualification.py recover /root/newc.py", timeout=boot_limit)
        next_boot("link-loss" if scenario == "renew" else "none")


def disconnected_boot():
    start_locked("link-loss")
    client.succeed("rm -f /run/boot-{continue,ready,result}", timeout=short)
    job("interrupted-boot", "boot")
    start = time.monotonic()
    marks["release_remote_submission"] = start
    client.succeed("touch /run/boot-continue", timeout=short)
    wait_events(b"LPR", short)
    marks["retirement_seen"] = time.monotonic()
    assert client.succeed(status("spare"), timeout=short).split() == ["installed", "not", "awaiting", "unlock", "direct"]
    server.block()
    reached = milestone(b"LPRUB")
    client.wait_until_succeeds("test -s /run/boot-result", timeout=boot_limit)
    result = client.succeed("cat /run/boot-result", timeout=short).strip()
    if measure:
        (server.out_dir / "link-loss-client.txt").write_text(result + "\n")
    assert result.startswith("5 ") and result.endswith(
        " No valid reply. Passphrase delivery and unlock are unconfirmed.")
    verify(1, 1, scenario="link-loss")
    server.succeed("test -f /run/fixture-link-loss-complete", "grep -x 0 /run/fixture-vlan-carrier", timeout=short)
    print(f"Disconnected boot: {result}; remote entries 1, retired requests 1, console entries 0; "
          f"driver release to observed multi-user.target {reached - start:.3f}s")


if not reserve:
    assert 0 in results[:2], "neither complete single-entry boot delivered a verified result"
    with subtest("Disconnect after request retirement, then switch root with the client awaiting its result"):
        disconnected_boot()

console_cases = ("console", "console-repeat", "console-control") if measure else (
    "invalid-identity", "absent-identity", "invalid-history", "offline")
for scenario in (() if reserve else console_cases):
    with subtest(f"Local console recovery: {scenario}"):
        case_start = time.monotonic()
        next_boot(scenario)
        ready = {"absent-identity": b"LA", "invalid-history": b"LH"}.get(scenario, b"LC")
        start_locked(scenario, ready)
        if scenario in ("invalid-identity", "offline"):
            rc, observation = client.execute(status(), timeout=short)
            assert rc == 1 and observation.strip() in {
                f"installed\t{reason}\t-" for reason in
                ("unreachable", "connection or request timed out", "authenticated connection failed")
            }, f"unexpected status during {scenario}: {rc} {observation!r}"
        wait_events(ready, short)
        # Raw serial input is unlogged by the pinned driver. The installed
        # systemd console agent has disabled echo while reading this answer.
        secret = hashlib.sha256(b"peerunlock-vm-only/vault" + sid.encode()).hexdigest()
        start = time.monotonic()
        marks["console_entry"] = start
        server.send_console(secret + "\n")
        del secret
        reached = milestone(ready + b"UB")
        delay = verify(0, 0, scenario, scenario=scenario)
        print(f"{scenario}: console entry to observed multi-user.target {reached - start:.3f}s; "
              "remote entries 0, retired requests 0, console entries 1")
        if scenario == "invalid-identity" and "invalid identity format" not in server.get_console_log():
            server.succeed("journalctl -b -u peerunlock.service --grep='invalid identity format' --quiet",
                           timeout=short)
        if scenario in ("invalid-identity", "absent-identity", "invalid-history"):
            server.succeed("python3 /root/qualification.py failed-start", timeout=short)
        if scenario == "offline":
            server.succeed("grep -x 0 /run/fixture-vlan-carrier", timeout=short)
        # Catch a stalled optional unit eating its 30s startup budget after
        # decryption. Compare like-for-like guest milestones on this builder.
        if not measure:
            assert delay < max(baseline) + 10, f"inspect {scenario} post-unlock boot ordering ({delay:.3f}s)"
            print(f"Installed recovery case {scenario}: {time.monotonic() - case_start:.3f}s")
if measure:
    next_boot()
