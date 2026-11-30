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
summarize = runpy.run_path(os.environ.get("SUMMARY", Path(__file__).with_name("resource-summary.py")))["summarize"]


class EvidenceTest(unittest.TestCase):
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

    def test_pressure_requires_two_local_group_kills(self):
        guest = os.environ.get("ENCRYPTED_GUEST", Path(__file__).with_name("encrypted-guest.py"))
        report = runpy.run_path(guest)["pressure_result"]
        counters = "max {}\noom {}\noom_kill {}\noom_group_kill {}\n"
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()):
            folder = Path(tmp) / "fixture-pressure"
            folder.mkdir()
            (folder.parent / "fixture-root-open").write_text("8.35")
            (folder / "recovered").write_text("6.5 1 7000000")
            for n, at in ((1, 1), (2, 8)):
                attempt = folder / str(n)
                attempt.mkdir()
                for key, value in dict(start=f"{at} /sys/fs/cgroup/test/fixture-pressure.service 33554432 0 1",
                                       termination=f"{at + 0.1} killed KILL", peak="33554432", result="oom-kill",
                                       before=counters.format(2, 2, 2, 2), after=counters.format(4, 3, 4, 3),
                                       events=counters.format(6, 5, 6, 5)).items():
                    (attempt / key).write_text(value)
            report(folder)
            (folder / "2/after").write_text(counters.format(4, 3, 4, 2))
            with self.assertRaisesRegex(AssertionError, "local oom_group_kill"):
                report(folder)


if __name__ == "__main__":
    unittest.main()
