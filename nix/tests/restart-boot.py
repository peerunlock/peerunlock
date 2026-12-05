# Continues the encrypted-boot driver on the same installed disk.
import socket

trace = server.state_dir / "fixture-starts"


def record_restart_evidence(scenario):
    out = server.out_dir / scenario
    out.mkdir()
    states = server.succeed("cat /run/fixture-restart-states", timeout=short)
    (out / "states.txt").write_text(states)
    (out / "starts.trace").write_bytes(trace.read_bytes())
    raw = server.succeed("cat /run/fixture-policy.tsv", timeout=short)
    reader = runpy.run_path(resource_summary)
    observed = reader["summarize"](raw)
    (out / "policy.tsv").write_text(raw)
    reader["check_policy"](observed)
    if scenario == "restart-pressure":
        pressure = json.loads((server.out_dir / "pressure.json").read_text())
        generation, = observed["generations"]
        assert pressure["victim"] == generation["unit"]["InvocationID"] and pressure["main_pid"] == generation["pid"]
        assert pressure["cgroup_inode"] == generation["inode"]
        assert pressure["allocator_membership"] == "0::" + generation["path"]
    journal = server.succeed("python3 /root/resource-summary.py --unit-events", timeout=short)
    (out / "units.jsonl").write_text(journal)
    rows = [json.loads(line) for line in journal.splitlines()]
    # The stage-2 verifier also checks the process and listener are gone.
    cutoff = [int(r["__MONOTONIC_TIMESTAMP"]) for r in rows
              if r["UNIT"] == "initrd-switch-root.service" and r["MESSAGE_ID"] == "7d4958e842da4a758f6c1cdc7b36dcc5"]
    assert cutoff, "missing switch-root start job in retained manager journal"
    starts = [int(r["__MONOTONIC_TIMESTAMP"]) for r in rows
              if r["UNIT"] == "peerunlock.service" and r["MESSAGE_ID"] == "39f53479d3a045ac8e11786248231fbf"]
    assert starts and max(starts) <= min(cutoff), "missing daemon start or start after switch-root cutoff"
    print(states)


for case in (("pressure",) if reserve else ("observe", "pressure", "limit", "stop", "switch", "shutdown")):
    scenario = "restart-" + case
    with subtest(f"Installed initrd recovery: {case}"):
        if not reserve:
            next_boot(scenario)
        trace.write_bytes(b"")
        start_locked(scenario)
        if case in ("pressure", "limit", "stop", "switch"):
            wait_status("awaiting unlock")
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as channel:
            channel.settimeout(100)
            channel.connect(str(server.state_dir / "fixture-gate"))
            stream = channel.makefile("rb")

            def expect(label):
                try:
                    reply = stream.readline(160)
                except TimeoutError as error:
                    raise AssertionError(f"{scenario} timed out waiting for {label}") from error
                assert reply == (label + "\n").encode(), f"{scenario} expected {label}, guest sent {reply!r}"

            def release():
                channel.sendall(b"x")

            release()
            expect("ready")
            if case == "observe":
                client.succeed("rm -f /run/{held-stale,held-no-pending,boot}-{continue,ready,result,verified}", timeout=short)
                job("before-abnormal", "held-stale")
                release()
                expect("reconnected")
                wait_status("awaiting unlock", "spare")
                assert "unauthorized" in client.fail(status("other"), timeout=short)
                client.succeed("touch /run/held-stale-continue", timeout=short)
                client.wait_for_file("/run/held-stale-verified", timeout=short)
                job("before-retirement", "held-no-pending", "spare")
                job("one-delivery", "boot")
                release()
                expect("frozen")
                release()
                client.succeed("touch /run/boot-continue", timeout=short)
                expect("delivered")
                assert client.succeed(status("spare"), timeout=short).split() == ["installed", "not", "awaiting", "unlock", "direct"]
                release()
                expect("retired")
                wait_status("not awaiting unlock")
                client.succeed("touch /run/held-no-pending-continue", timeout=short)
                client.wait_for_file("/run/held-no-pending-verified", timeout=short)
                client.wait_until_succeeds("test -s /run/boot-result", timeout=boot_limit)
                result = client.succeed("cat /run/boot-result", timeout=short)
                assert result.startswith("5 ") and result.rstrip("\n").endswith(
                    " No valid reply. Passphrase delivery and unlock are unconfirmed.")
                (server.out_dir / "restart-observe-client.txt").write_text(result)
                release()
                expect("duplicate-checked")
                milestone()
                verify(1, 3)
                assert trace.read_bytes() == b"SSS", "expected two admitted recoveries"
            elif case == "shutdown":
                release()
                expect("poweroff")
                poweroff_at = time.monotonic()
                server.wait_for_shutdown(timeout=boot_limit)
                assert server.process is not None and server.process.returncode == 0
                assert trace.read_bytes() == b"SP", "new attempted start during poweroff"
                (server.out_dir / "pending-poweroff.trace").write_bytes(trace.read_bytes())
                print(f"Pending restart at poweroff to guest exit {time.monotonic() - poweroff_at:.3f}s")
            else:
                release()
                if case == "pressure":
                    expect("reconnected")
                    wait_status("awaiting unlock", "spare")
                    release()
                    expect("charged")
                elif case == "limit":
                    expect("limited")
                    release()
                else:
                    expect("console")
                secret = hashlib.sha256(b"peerunlock-vm-only/vault" + sid.encode()).hexdigest()
                server.send_console(secret + "\n")
                del secret
                milestone(b"LCUB")
                verify(0, 0, scenario if case == "pressure" else "none")
                if case == "pressure":
                    evidence = server.succeed(f"python3 /root/qualification.py pressure-result {profile}", timeout=short)
                    print(evidence)
                    (server.out_dir / "pressure.json").write_text(evidence)
                    assert trace.read_bytes() == b"SS", "expected exactly one OOM recovery"
                elif case == "limit":
                    assert trace.read_bytes() == b"SSS", "unexpected number of successful start admissions"
                else:
                    expected = b"SPT" if case == "stop" else b"SPCSK"
                    assert trace.read_bytes() == expected, "new attempted start after pending restart cutoff"
            stream.close()
        if case != "shutdown":
            record_restart_evidence(scenario)
