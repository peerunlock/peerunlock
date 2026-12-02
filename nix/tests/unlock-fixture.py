"""Helpers executed only inside the disposable client and server machine-test guests."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import time

import pexpect


def run(*args, data=None):
    return subprocess.run(args, input=data, check=True, stdout=subprocess.PIPE).stdout


def password(label):
    # Public fixture seed exchanged by the harness. Derive disposable bytes in
    # guest memory so neither the Nix store nor a logged command contains them.
    seed = Path("/run/test-server-id").read_bytes().strip()
    return hashlib.sha256(b"peerunlock-vm-only/" + label.encode() + seed).hexdigest().encode()


def marker(name):
    return ("peerunlock secondary disk fixture " + name).encode()


def prepare(device, name, uuid, label):
    expected = {"vault": ("/dev/disk/by-id/virtio-peerunlock-vault", 256), "aux": ("/dev/disk/by-id/virtio-peerunlock-aux", 192)}
    path, mib = expected[name]
    assert device == path
    assert run("blockdev", "--getsize64", device).strip() == str(mib << 20).encode()
    assert run("lsblk", "-nr", "-o", "TYPE", device).split() == [b"disk"]
    assert not run("lsblk", "-nr", "-o", "MOUNTPOINTS", device).strip()
    assert not list(Path("/sys/class/block", Path(device).resolve(strict=True).name, "holders").iterdir())
    assert subprocess.run(["blkid", "-p", device], stdout=subprocess.DEVNULL).returncode == 2
    secret = password(label)
    run("cryptsetup", "luksFormat", "--batch-mode", "--type", "luks2",
        "--pbkdf", "argon2id", "--pbkdf-memory", "32768", "--iter-time", "200",
        "--uuid", uuid, "--key-file", "-", device, data=secret)
    run("cryptsetup", "open", "--key-file", "-", device, "fixture", data=secret)
    with open("/dev/mapper/fixture", "wb", buffering=0) as disk:
        disk.write(marker(name))
        os.fsync(disk.fileno())
    run("cryptsetup", "close", "fixture")


def verify(name, device):
    assert Path("/dev/mapper", name).is_block_device()
    st = Path("/dev/mapper", name).stat().st_rdev
    sysdev = Path(f"/sys/dev/block/{os.major(st)}:{os.minor(st)}")
    assert (sysdev / "dm/name").read_text().strip() == name
    uuid = run("cryptsetup", "luksUUID", device).decode().strip().replace("-", "")
    assert (sysdev / "dm/uuid").read_text().strip() == f"CRYPT-LUKS2-{uuid}-{name}"
    assert [p.name for p in (sysdev / "slaves").iterdir()] == [Path(device).resolve(strict=True).name]
    with open("/dev/mapper/" + name, "rb", buffering=0) as disk:
        assert disk.read(len(marker(name))) == marker(name)


def count_event(filename):
    counter = Path(filename)
    if counter.exists():
        with counter.open("ab") as f:
            f.write(b"\n")


def prompt(target=None, identity="client"):
    peer = Path("/run/test-server-id").read_text().strip()
    address = Path("/run/test-address").read_text().strip()
    child = pexpect.spawn("peerunlock", ["--identity-file", f"/run/{identity}.key",
                          "--enrollment-dir", "/run/test-pins", "unlock",
                          target or peer, "--direct-addr", address], timeout=85)
    child.expect_exact(b"Passphrase: ")
    count_event("/run/test-remote-prompts")
    return child


def enter(child, label):
    child.sendline(password(label))
    count_event("/run/test-remote-entries")


def answer(child, label, message, code):
    start = time.monotonic()
    enter(child, label)
    # Avoid printing pexpect's buffer on failure (it could contain echoed input).
    finish(child, message, code)
    print(f"Unlock exit {code} after {time.monotonic() - start:.3f}s", flush=True)


def finish(child, message, code):
    if child.expect_exact([message, pexpect.EOF, pexpect.TIMEOUT]) != 0:
        raise RuntimeError("expected unlock diagnostic missing")
    child.expect(pexpect.EOF)
    child.close()
    assert child.exitstatus == code


def gate(action, seconds=180):
    Path(f"/run/{action}-ready").touch()
    deadline = time.monotonic() + seconds
    while not Path(f"/run/{action}-continue").exists():
        if time.monotonic() >= deadline:
            raise RuntimeError("held interaction timed out")
        time.sleep(0.1)


def interact(action, identity="client"):
    child = prompt("installed" if action in ("boot", "held-stale") else None, identity)
    if action in ("renew", "measure-renew"):
        attempt = prompt()
        if action == "measure-renew":
            enter(attempt, "incorrect")
            address = Path("/run/test-address").read_text().strip()
            overlap = run("peerunlock", "--identity-file", "/run/spare.key", "--enrollment-dir", "/run/test-pins",
                          "status", "installed", "--direct-addr", address)
            print(f"Concurrent status: {overlap.decode().strip()}, unlock CLI still running: {attempt.isalive()}")
            finish(attempt, b"A new password request is pending.", 7)
        else:
            answer(attempt, "incorrect", b"A new password request is pending.", 7)
        answer(child, "vault", b"Stale unlock request.", 4)
    elif action == "cancel":
        child.sendcontrol("c")
        finish(child, b"passphrase not submitted: passphrase entry cancelled", 1)
    elif action in ("revoked", "console-won"):
        gate(action)
        if action == "revoked":
            answer(child, "vault", b"passphrase not submitted: unauthorized", 1)
        else:
            answer(child, "vault", b"No eligible remote unlock request.", 4)
        Path(f"/run/{action}-verified").touch()
    elif action in ("held-stale", "held-no-pending"):
        gate(action)
        message = b"Stale unlock request." if action == "held-stale" else b"No eligible remote unlock request."
        answer(child, "vault", message, 4)
        Path(f"/run/{action}-verified").touch()
    elif action == "boot":
        gate(action)
        start = time.monotonic()
        enter(child, "vault")
        messages = [b"Target observed unlocked. Which attempt unlocked it is unknown.",
                    b"Unlock outcome unknown. Submission was interrupted before a valid result.",
                    b"Unlock outcome unknown. The server could not verify the attempt."]
        index = child.expect_exact([*messages, pexpect.EOF, pexpect.TIMEOUT])
        assert index < len(messages)
        child.expect(pexpect.EOF)
        child.close()
        assert child.exitstatus == (0 if index == 0 else 5)
        Path("/run/boot-result").write_text(
            f"{child.exitstatus} {time.monotonic() - start:.3f} {messages[index].decode()}\n")
    elif action in ("timeout", "service-failed", "lost-result"):
        message = (b"Submission was interrupted before a valid result." if action == "lost-result"
                   else b"The server could not verify the attempt.")
        answer(child, "incorrect" if action == "service-failed" else "vault", message, 5)
        Path(f"/run/{action}-verified").touch()
    elif action == "observe-console":
        answer(child, "incorrect", b"Target observed unlocked. Which attempt unlocked it is unknown.", 0)
        Path("/run/observe-console-verified").touch()
    elif action == "correct":
        answer(child, "vault", b"Target observed unlocked.", 0)
    else:
        raise ValueError("unknown fixture action")


def local_unlock(label):
    child = pexpect.spawn("systemd-tty-ask-password-agent", ["--query"], timeout=30)
    child.expect(b"Please enter")
    child.sendline(password(label))
    child.expect(pexpect.EOF)
    child.close()
    assert child.exitstatus == 0


if __name__ == "__main__":
    # A pexpect exception can include its last read buffer. Give the outer
    # harness a public phase identifier and suppress potentially sensitive output.
    try:
        {"prepare": prepare, "verify": verify, "interact": interact,
         "local": local_unlock}[sys.argv[1]](*sys.argv[2:])
    except Exception as error:
        sys.exit(f"guest fixture failed in {sys.argv[1]} ({type(error).__name__})")
