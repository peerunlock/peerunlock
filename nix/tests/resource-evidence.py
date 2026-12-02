"""Check initrd evidence readers with disposable sockets and cgroup/proc snapshots."""
import array
import fcntl
import io
import json
import os
from contextlib import redirect_stdout
from pathlib import Path
import runpy
import shutil
import socket
import subprocess
import tempfile
import termios
import unittest


observer = Path(os.environ.get("OBSERVER", Path(__file__).with_name("resource-observer.sh")))
queue_reader = Path(os.environ.get("PUBLISHER_QUEUE", Path(__file__).with_name("publisher-queue.sh")))
reader = runpy.run_path(os.environ.get("SUMMARY", Path(__file__).with_name("resource-summary.py")))
summarize = reader["summarize"]


class EvidenceTest(unittest.TestCase):
    def test_locked_console_failure(self):
        probe = os.environ.get("CONSOLE_FAILURE", Path(__file__).with_name("console-failure.sh"))
        invocation = "a" * 32
        state = ("ActiveState=failed\nSubState=failed\nResult=exit-code\nExecMainCode=1\n"
                 f"ExecMainStatus=1\nMainPID=0\nNRestarts=0\nJob=\nInvocationID={invocation}")
        diagnosis = "cannot lock or validate the per-boot attempt record"
        # A single synthetic journal entry. An omitted filter would admit a
        # matching message from the wrong boot, invocation or unit.
        mocks = '''
            systemctl() { [[ $1 == show && ${!#} == peerunlock.service ]] && echo "$state"; }
            journalctl() {
                local arg
                for arg in "$@"; do
                    case $arg in
                        -b) [[ $boot == current ]] || return 1 ;;
                        _SYSTEMD_UNIT=*) [[ $arg == "_SYSTEMD_UNIT=$log_unit" ]] || return 1 ;;
                        _SYSTEMD_INVOCATION_ID=*) [[ $arg == "_SYSTEMD_INVOCATION_ID=$log_id" ]] || return 1 ;;
                        --grep=*) [[ $message =~ ${arg#--grep=} ]] || return 1 ;;
                    esac
                done
                return 0
            }
            ss() { [[ "$*" == "-Huan sport = :4477" ]] && echo "$listeners" && return "$ss_status"; }
            source "$0"
        '''
        good = dict(state=state, boot="current", log_unit="peerunlock.service", log_id=invocation,
                    message="peerunlockd: " + diagnosis, listeners="", ss_status="0")
        cases = [
            {}, dict(boot="previous"), dict(log_id="b" * 32), dict(log_unit="other.service"),
            dict(message="peerunlockd: invalid identity format"), dict(listeners="0.0.0.0:4477"),
            dict(ss_status="1"), dict(mapping="cryptroot"), dict(mapping="cryptswap"),
        ]
        for old, new in [("ActiveState=failed", "ActiveState=active"), ("MainPID=0", "MainPID=12"),
                         ("Result=exit-code", "Result=signal"), ("ExecMainStatus=1", "ExecMainStatus=11"),
                         ("SubState=failed", "SubState=auto-restart"), ("Job=", "Job=27"),
                         ("NRestarts=0", "NRestarts=1")]:
            cases.append(dict(state=state.replace(old, new)))
        for case in cases:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as mapper:
                if "mapping" in case:
                    Path(mapper, case["mapping"]).touch()
                result = subprocess.run(["bash", "-c", mocks, probe, diagnosis, mapper],
                                        env={**os.environ, **good, **case}, capture_output=True)
                self.assertEqual(result.returncode == 0, not case, result.stderr)

    def test_publisher_queue_requires_netlink_for_the_stopped_pid(self):
        row = 'u_dgr ESTAB 0 0 /run/systemd/ask-password//sck.abc 2901 * 0 users:(("cryptsetup",pid=42,fd=6))'
        diag = " <-> ino:608 dev:0/22"
        other = (row + diag).replace("pid=42,", "pid=420,")
        for lines, expected, status in [
            ([other, row + diag], "0", 0),
            ([row.replace("ESTAB 0", "ESTAB 17") + diag], "17", 0),
            ([row.replace("ESTAB", "UNCONN")], "missing-unix-diag", 1),
            ([row.replace("ESTAB 0", "ESTAB ?") + diag], "invalid-queue", 1),
            ([row + diag, row + diag], "ambiguous-socket", 1),
            ([other], "missing-socket", 1),
        ]:
            with self.subTest(result=expected):
                result = subprocess.run(["bash", queue_reader, "42"], input="\n".join(lines) + "\n",
                                        text=True, capture_output=True)
                self.assertEqual((result.returncode, result.stdout.strip()), (status, expected))

    def test_ss_proc_fallback_hides_a_queued_datagram(self):
        ss = os.environ.get("FIXTURE_SS") or shutil.which("ss")
        if not ss:
            self.skipTest("requires ss (supplied by the Linux flake check)")
        with (
            tempfile.TemporaryDirectory() as tmp,
            socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as rx,
            socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as tx,
        ):
            path = str(Path(tmp) / "sck.abc")
            rx.bind(path)
            tx.sendto(b"probe", path)
            queued = array.array("i", [0])
            fcntl.ioctl(rx, termios.FIONREAD, queued)
            self.assertEqual(queued[0], 5)

            # Force the real ss fallback with only this process and its socket
            # in view. Keep the kernel's literal row, including its socket inode.
            proc = Path(tmp) / "proc"
            (proc / "net").mkdir(parents=True)
            pid = str(os.getpid())
            (proc / pid).symlink_to("/proc/" + pid)
            with open("/proc/self/net/unix") as table:
                header = next(table)
                row, = (line for line in table if line.rstrip().endswith(" " + path))
            (proc / "net/unix").write_text(header + row)
            snapshot = subprocess.check_output([ss, "-xanHpeO"], env={**os.environ, "PROC_ROOT": str(proc)}, text=True)
            self.assertEqual(snapshot.split()[2], "0")
            result = subprocess.run(["bash", queue_reader, pid], text=True, capture_output=True,
                                    input=snapshot.replace(path, "/run/systemd/ask-password//sck.abc"))
            self.assertEqual((result.returncode, result.stdout.strip()), (1, "missing-unix-diag"))

    def test_missing_files_and_cgroup_recreation(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            cg = base / "cg"
            peer = cg / "system.slice/peerunlock.service"
            root = cg / "system.slice/cryptsetup.slice/systemd-cryptsetup@cryptroot.service"
            proc = base / "proc"
            for directory in (peer, root, proc):
                directory.mkdir(parents=True)
            for directory in (cg, peer.parent):
                (directory / "cgroup.subtree_control").write_text("memory pids\n")
            (peer.parent / "memory.max").write_text("2048\n")
            (peer / "memory.max").write_text("max\n")
            for pid in ("20", "30"):
                task = proc / pid
                (task / "fd").mkdir(parents=True)
                (task / "fd/5").touch()
                (task / "comm").write_text("peerunlockd\n")
                (task / "status").write_text("VmRSS: 6 kB\nThreads: 3\n")
            (proc / "meminfo").write_text("MemTotal: 200 kB\nMemAvailable: 90 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n")
            (root / "cgroup.procs").touch()
            (root / "memory.current").write_text("40\n")
            (peer / "memory.stat").write_text("anon 48\nfile 12\nkernel 4\nsock 0\n")
            (peer / "memory.peak").write_text("80\n")
            (peer / "memory.current").write_text("64\n")
            (peer / "memory.events.local").write_text("max 0\noom 0\n")
            (peer / "cgroup.procs").write_text("20\n")
            result = subprocess.run(["bash", "-eu", "-c", '''
                source "$1"
                shopt -s globstar nullglob
                cg=$2/cg proc=$2/proc mapper=$2/mapper seen_pid= now=
                systemctl() { echo ControlGroup=/system.slice/peerunlock.service; }
                printf 'meta\tfilesystem\tcgroup2fs\n'
                echo '1.0 0' > "$proc/uptime"
                sample
                mv "$3" "$2/removed"
                mkdir "$3"
                echo 30 > "$3/cgroup.procs"
                echo 21 > "$3/memory.current"
                echo 2 > "$3/pids.current"
                echo '2.0 0' > "$proc/uptime"
                echo 500 > "$4/memory.current"
                sample
            ''', "fixture", str(observer), tmp, str(peer), str(root)], check=True, text=True, capture_output=True)
        log = result.stdout
        self.assertIn("memory.events.local\tmax 0,oom 0", log)
        self.assertIn("memory.events\tNA", log)
        summary = summarize(log, json.dumps({"UNIT": "peerunlock.service", "MEMORY_PEAK": "81",
                                             "__MONOTONIC_TIMESTAMP": "1600000", "INVOCATION_ID": "first"}))
        first, second = summary["generations"]
        self.assertEqual([first["pid"], second["pid"]], [20, 30])
        self.assertNotEqual(first["inode"], second["inode"])
        self.assertEqual(first["hierarchy"]["/"]["memory.max"], "NA")
        self.assertEqual(first["hierarchical_limits"]["memory.max"], 2048)
        self.assertIsNone(second["hierarchical_limits"]["memory.max"])
        self.assertIn("service swap control unavailable", summary["evidence_gaps"])
        self.assertEqual(summary["manager_peaks"][0]["bytes"], 81)
        peaks = summary["sampled_maxima"]["peerunlock.service"]
        self.assertEqual((peaks["peak"], peaks["current"], peaks["fds"], peaks["threads"]), (80, 64, 1, 3))
        self.assertEqual(peaks["sock"], 0)
        root_peak = summary["simultaneous"]["systemd-cryptsetup@cryptroot.service"]["groups"]
        self.assertEqual(root_peak["peerunlock.service"]["current"], 21)
        self.assertIsNone(root_peak["peerunlock.service"]["sock"])
        interrupted = summarize(log.split("limit\t1.0\t/\t", 1)[0])
        self.assertIsNone(interrupted["generations"][0]["hierarchical_limits"]["memory.max"])
        self.assertIn("ancestor snapshot ended before the cgroup root", interrupted["evidence_gaps"])

    def test_no_samples(self):
        with self.assertRaisesRegex(ValueError, "no complete"):
            summarize("meta\tfilesystem\tcgroup2fs\n")

    def test_policy_requires_manager_and_effective_kernel_controls(self):
        check = reader["check_policy"]
        path = "/system.slice/peerunlock.service"
        unit = dict(ControlGroup=path, MainPID="42", InvocationID="first", SystemState="starting", MemoryAccounting="yes",
                    MemoryMax="67108864", EffectiveMemoryMax="67108864", MemorySwapMax="0", OOMPolicy="kill",
                    StartupMemoryMax="infinity", StartupMemorySwapMax="infinity", Restart="on-abnormal",
                    RestartUSec="5s", StartLimitBurst="3", StartLimitIntervalUSec="1min", StartLimitAction="none",
                    FailureAction="none", TimeoutStopUSec="4s", Before="shutdown.target initrd-switch-root.target",
                    Conflicts="initrd-switch-root.target shutdown.target")
        parent = {"cgroup.controllers": "memory pids", "cgroup.subtree_control": "memory pids"}
        leaf = {"memory.max": "67108864", "memory.swap.max": "0", "memory.oom.group": "1"}
        effective = {"memory.max": 67108864, "memory.swap.max": 0}
        g = dict(pid=42, inode=12, root_mapped=0, path=path, unit=unit, hierarchical_limits=effective,
                 hierarchy={"/": parent, "/system.slice": parent, path: leaf})
        summary = dict(metadata={"filesystem": "cgroup2fs"}, generations=[g])
        check(summary)
        for data, key, bad in [(unit, "Restart", "always"), (unit, "FailureAction", "reboot"),
                               (unit, "MainPID", "43"), (leaf, "memory.oom.group", "0"),
                               (leaf, "memory.swap.max", "NA"), (leaf, "memory.max", "max"),
                               (parent, "cgroup.subtree_control", "pids"), (effective, "memory.max", 32768)]:
            with self.subTest(key=key):
                saved = data[key]
                data[key] = bad
                with self.assertRaises(AssertionError):
                    check(summary)
                data[key] = saved

    def test_ordinary_boot_checks_final_limit_events(self):
        with tempfile.TemporaryDirectory() as tmp:
            invocation = Path(tmp) / "first"
            invocation.mkdir()
            for name in ("events", "tree-events"):
                (invocation / name).write_text("max 0\noom 0\noom_kill 0\noom_group_kill 0\n")
            (invocation / "peak").write_text("7000000")
            (invocation / "result").write_text("success exited 0")
            stops = reader["service_stops"](Path(tmp))
        reader["check_ordinary"](stops)
        stops["first"]["tree-events"]["max"] = 1
        with self.assertRaises(AssertionError):
            reader["check_ordinary"](stops)

    def test_service_oom_and_resident_recovery_reserve(self):
        guest = os.environ.get("ENCRYPTED_GUEST", Path(__file__).with_name("encrypted-guest.py"))
        report = runpy.run_path(guest)["pressure_result"]
        zero = "max 0\noom 0\noom_kill 0\noom_group_kill 0\n"
        kill = "max 8\noom 2\noom_kill 2\noom_group_kill 1\n"
        rows = "peerunlock.service 58720256 62000000 0\nfixture-restart@pressure.service 8388608 9000000 0"
        status = ("InvocationID=one\nExecMainPID=42\nSubState=auto-restart\n"
                  "Result=oom-kill\nExecMainCode=2\nExecMainStatus=9\n")
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()) as output:
            folder = Path(tmp) / "fixture-pressure"
            folder.mkdir()
            (folder.parent / "fixture-root-open").write_text("8.35")
            (folder / "victim").write_text("one 42 /sys/fs/cgroup/system.slice/peerunlock.service 12")
            (folder / "allocator").write_text("43 0::/system.slice/peerunlock.service")
            (folder / "before").write_text(zero)
            (folder / "victim-status").write_text(status)
            (folder / "victim-events").write_text(kill)
            (folder / "victim-peak").write_text("67108864")
            (folder / "restart-inode").write_text("13")
            (folder / "restart-before").write_text(zero)
            stops = folder.parent / "fixture-peer-stops"
            replacement = stops / "two"
            replacement.mkdir(parents=True)
            (replacement / "result").write_text("success exited 0")
            (replacement / "events").write_text(zero)
            (folder / "charged").write_text("8 two\n" + rows)
            (folder / "swap-open").write_text("9 two\n" + rows)
            for volume in ("cryptroot", "cryptswap"):
                (folder / f"{volume}-peak").write_text(str(35 << 20))
            # The OOM killed the victim hook before it wrote anything.
            report("direct", folder)
            self.assertEqual(json.loads(output.getvalue())["result"], "oom-kill killed KILL")
            (folder / "restart-inode").write_text("12")
            with self.assertRaisesRegex(AssertionError, "reused the OOM victim's cgroup"):
                report("direct", folder)
            (folder / "restart-inode").write_text("13")
            (replacement / "events").write_text(kill)
            with self.assertRaisesRegex(AssertionError, "max"):
                report("direct", folder)
            (replacement / "events").write_text(zero)
            # A partial record from that hook is also possible.
            (stops / "one").mkdir()
            (stops / "one/events").touch()
            report("direct", folder)
            for good, bad in [("InvocationID=one", "InvocationID=two"), ("ExecMainPID=42", "ExecMainPID=43"),
                              ("auto-restart", "running"), ("oom-kill", "signal"),
                              ("ExecMainCode=2", "ExecMainCode=1"), ("ExecMainStatus=9", "ExecMainStatus=15")]:
                with self.subTest(invalid=bad), self.assertRaises(AssertionError):
                    (folder / "victim-status").write_text(status.replace(good, bad))
                    report("direct", folder)
            (folder / "victim-status").write_text(status)
            (stops / "third").mkdir()
            with self.assertRaises(AssertionError):
                report("direct", folder)
            (stops / "third").rmdir()
            with self.assertRaises(AssertionError):
                report("reserve", folder)
            (folder / "swap-open").write_text("9 two\n" + rows.replace("58720256", "3000"))
            with self.assertRaises(AssertionError):
                report("direct", folder)
            (folder / "swap-open").write_text("9 two\n" + rows)
            (folder / "victim-events").write_text(kill.replace("oom_group_kill 1", "oom_group_kill 0"))
            with self.assertRaisesRegex(AssertionError, "local oom_group_kill"):
                report("direct", folder)
            (folder / "victim-events").unlink()
            with self.assertRaises(FileNotFoundError):
                report("direct", folder)
            (folder / "victim-events").write_text(kill)
            (replacement / "result").unlink()
            with self.assertRaises(FileNotFoundError):
                report("direct", folder)


if __name__ == "__main__":
    unittest.main()
