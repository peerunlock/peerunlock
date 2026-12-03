"""Driver for direct kernel/initrd boots of the same disposable LUKS images."""
import hashlib
import os
from pathlib import Path
import re
import runpy
import subprocess
import tempfile
import time
from datetime import timedelta

enroll = runpy.run_path(fixture_file)["enroll"]
limit = timedelta(minutes=2)


def elapsed(label, start):
    print(f"Smoke {label}: {time.monotonic() - start:.3f}s", flush=True)


def power_off(vm):
    vm.execute("systemctl --no-block poweroff", check_return=False, check_output=False, timeout=limit)
    vm.wait_for_shutdown(timeout=limit)
    assert vm.process is not None and vm.process.returncode == 0


with subtest("Start independent client"):
    start = time.monotonic()
    client.start()
    client.wait_for_unit("multi-user.target", timeout=limit)
    elapsed("client startup", start)
    cid = client.succeed("peerunlock --identity-file /run/client.key init 2>/dev/null").strip()
    assert re.fullmatch("[0-9a-f]{64}", cid)

with subtest("Enroll the public client ID and prepare the encrypted root and swap"):
    start = time.monotonic()
    # The module emits a literal allowlist. Enroll only that public argument in
    # an initrd-local copy of its generated unit. The kernel unpacks ordinary
    # concatenated newc archives; PID 1 finds system.control before system.
    with tempfile.TemporaryDirectory(dir=server.state_dir) as staging_dir:
        staging = Path(staging_dir)
        key = staging / "smoke/identity"
        sid = subprocess.check_output([daemon, "--identity-file", key, "init"], text=True).strip()
        assert re.fullmatch("[0-9a-f]{64}", sid) and sid != cid
        enroll(staging, server.state_dir / "enrolled-initrd", base_image, unit_file, placeholder, cid, cpio)
    client.succeed(f"peerunlock --enrollment-dir /run/test-pins pair smoke {sid}",
                   f"echo {sid} > /run/test-server-id", f"echo {address} > /run/test-address",
                   f"{guest} prepare {sid} {volumes}", timeout=limit)
    for name in ("cryptroot.raw", "cryptswap.raw"):
        (client.shared_dir / name).rename(server.state_dir / name)
    elapsed("image and disk preparation", start)

with subtest("Public-discovery server on an isolated LAN: direct encrypted-root unlock"):
    start = time.monotonic()
    server.start()
    status = (f"peerunlock --identity-file /run/client.key --enrollment-dir /run/test-pins "
              f"status smoke --direct-addr {address}")
    client.wait_until_succeeds(status + " | grep -Fx $'smoke\\tawaiting unlock\\tdirect'", timeout=limit)
    elapsed("server startup to authenticated pending", start)
    start = time.monotonic()
    print(client.succeed(interact, timeout=limit))
    server.wait_for_unit("multi-user.target", timeout=limit)
    first, extent = server.succeed(f"{guest} remote {sid} {volumes}", timeout=limit).split()
    print("Verified remote boot: observed unlocked, CLI exit 0, rw encrypted root, active encrypted swap, "
          f"multi-user.target, daemon and listener gone, one retirement (history bytes {extent})")
    elapsed("remote unlock and boot", start)
    power_off(server)
    power_off(client)

with subtest("Cold offline boot with one stock console answer"):
    start = time.monotonic()
    os.environ["QEMU_KERNEL_PARAMS"] = "rd.systemd.wants=smoke-console.service"
    server.start()
    server.block()
    server.send_monitor_command("set_link user.0 off")
    server.wait_for_console_text("smoke offline console ready", timeout=limit)
    elapsed("offline startup to stock console", start)
    start = time.monotonic()
    server.send_console(hashlib.sha256(b"peerunlock-vm-only/vault" + sid.encode()).hexdigest() + "\n")
    server.wait_for_unit("multi-user.target", timeout=limit)
    second, extent = server.succeed(f"{guest} manual {sid} {volumes}", timeout=limit).split()
    assert second != first, "expected a new kernel boot ID"
    print("Verified manual boot: disconnected NIC, client powered off, rw encrypted root, active encrypted swap, "
          f"multi-user.target, daemon and listener gone, zero retirements (history {extent})")
    elapsed("manual unlock and boot", start)
    power_off(server)
