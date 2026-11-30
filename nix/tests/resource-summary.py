"""Summarize synchronized fixture samples. Byte counts except explicit KiB fields."""
import json
from pathlib import Path
import statistics
import subprocess
import sys

GROUP = ("current", "peak", "anon", "file", "kernel", "sock", "tasks", "rss_kib", "threads", "fds")
GUEST = ("total_kib", "available_kib", "swap_total_kib", "swap_free_kib", "root_mapped", "swap_mapped")
PEER = "peerunlock.service"
ROOT = "systemd-cryptsetup@cryptroot.service"
SWAP = "systemd-cryptsetup@cryptswap.service"


def numbers(keys, fields):
    return {key: None if value == "NA" else int(value) for key, value in zip(keys, fields, strict=True)}


def summarize(raw, journal=""):
    samples, groups, peaks, metadata, generations = {}, {}, {}, {}, []
    truncated = False
    for line in raw.splitlines():
        fields = line.split("\t")
        kind, stamp = fields[:2]
        if kind == "meta":
            metadata[stamp] = fields[2]
        elif kind == "guest":
            samples[stamp] = {"guest": numbers(GUEST, fields[2:]), "groups": {}}
        elif kind == "group":
            name = fields[2]
            row = numbers(GROUP, fields[3:])
            samples[stamp]["groups"][name] = row
            groups.setdefault(name, []).append(row)
        elif kind == "daemon":
            generations.append(dict(at=stamp, path=fields[2], pid=int(fields[3]),
                                    inode=int(fields[4]) if fields[4] != "NA" else None,
                                    hierarchy={}, unit={}, events={}))
        elif kind == "limit":
            generations[-1]["hierarchy"].setdefault(fields[2], {})[fields[3]] = fields[4]
        elif kind == "unit":
            key, value = fields[2].split("=", 1)
            generations[-1]["unit"][key] = value
        elif (kind == "events" and generations and fields[3] not in ("", "NA")
              and fields[4] == str(generations[-1]["pid"])):
            generations[-1]["events"][fields[2]] = dict(
                (k, int(v)) for k, v in (entry.split() for entry in fields[3].split(",")))
        elif kind == "end":
            truncated = True
    if not samples:
        raise ValueError("no complete initrd samples")
    for name, rows in groups.items():
        peak = {}
        for key in GROUP:
            values = [r[key] for r in rows if r[key] is not None]
            peak[key] = max(values, default=None)
            if key == "current":
                peak["median_current"] = statistics.median(values) if values else None
        peaks[name] = peak

    # Capture all contemporaneous charges at the selected sample. A lifetime
    # peak of one unit can occur at a different time from another's.
    simultaneous = {}
    for name in (PEER, ROOT, SWAP):
        seen = [(s["groups"][name]["current"], t) for t, s in samples.items()
                if s["groups"].get(name, {}).get("current") is not None]
        if seen:
            _, stamp = max(seen, key=lambda pair: pair[0])
            simultaneous[name] = dict(at=stamp, **samples[stamp])
    available = [(s["guest"]["available_kib"], t) for t, s in samples.items()
                 if s["guest"]["available_kib"] is not None]
    if available:
        _, stamp = min(available)
        simultaneous["least_available"] = dict(at=stamp, **samples[stamp])
    final_peaks = [{"unit": r["UNIT"], "at_us": r["__MONOTONIC_TIMESTAMP"],
                    "invocation": r.get("INVOCATION_ID"), "bytes": int(r["MEMORY_PEAK"])}
                   for r in map(json.loads, journal.splitlines()) if "MEMORY_PEAK" in r]
    gaps = []
    if not generations or metadata.get("filesystem") != "cgroup2fs":
        gaps.append("daemon generation or unified cgroup mount unobserved")
    for g in generations:
        if not g["inode"] or not g["unit"].get("InvocationID"):
            gaps.append("service cgroup inode or invocation ID unavailable")
        if g["path"] != g["unit"].get("ControlGroup"):
            gaps.append("manager/kernel daemon path mismatch or missing")
        complete = "/" in g["hierarchy"]
        if not complete:
            gaps.append("ancestor snapshot ended before the cgroup root")
        for path, limits in g["hierarchy"].items():
            if path != g["path"]:
                for controller in ("memory", "pids"):
                    if controller not in limits.get("cgroup.subtree_control", "").split():
                        gaps.append(f"{controller} controller enablement missing below {path}")
        leaf = g["hierarchy"].get(g["path"], {})
        # v2 omits leaf limit files at the true hierarchy root. Siblings
        # also consume a finite parent's allowance.
        applicable = [limits for path, limits in g["hierarchy"].items() if path != "/"]
        bounds = {}
        for key in ("memory.max", "memory.high", "memory.swap.max", "pids.max"):
            values = [limits.get(key, "NA") for limits in applicable]
            bounds[key] = (min((int(v) for v in values if v != "max"), default="max")
                           if complete and values and "NA" not in values else None)
        g["hierarchical_limits"] = bounds
        if leaf.get("memory.swap.max", "NA") == "NA":
            gaps.append("service swap control unavailable")
        for key in ("memory.current", "memory.peak", "memory.max", "memory.high", "pids.current", "pids.max"):
            if leaf.get(key, "NA") == "NA":
                gaps.append(f"service {key} unavailable")
        for key in ("memory.events", "memory.events.local"):
            if key not in g["events"]:
                gaps.append(f"service {key} unavailable")
    for name in (PEER, ROOT, SWAP, "fixture-resources.service"):
        for key in ("peak", "current"):
            if peaks.get(name, {}).get(key) is None:
                gaps.append(f"missing live memory.{key} for {name}")
    for key in ("anon", "file", "kernel", "tasks", "rss_kib", "threads", "fds"):
        if peaks.get(PEER, {}).get(key) is None:
            gaps.append(f"service {key} unobserved")
    if not available or truncated:
        gaps.append("guest availability missing or sampling window exhausted")
    times = list(map(float, samples))
    intervals = [right - left for left, right in zip(times, times[1:])]
    return dict(metadata=metadata, samples=len(samples), tsv_bytes=len(raw.encode()),
                median_sample_s=statistics.median(intervals) if intervals else None,
                longest_sample_s=max(intervals, default=None), sample_cap_reached=truncated,
                generations=generations, sampled_maxima=peaks, simultaneous=simultaneous,
                manager_peaks=final_peaks, evidence_gaps=gaps)


def unit_events():
    # Manager job/exit/resource fields only. No journal messages or command lines.
    fields = "UNIT,MESSAGE_ID,INVOCATION_ID,N_RESTARTS,UNIT_RESULT,JOB_RESULT,EXIT_CODE,EXIT_STATUS,MEMORY_PEAK,CPU_USAGE_NSEC"
    units = ["peerunlock.service", "initrd-switch-root.target", "initrd-switch-root.service", "shutdown.target",
             "systemd-cryptsetup@cryptroot.service", "systemd-cryptsetup@cryptswap.service",
             "systemd-ask-password-console.service", "fixture-pressure.service", "fixture-resources.service"]
    data = subprocess.check_output(["journalctl", "-b", "-o", "json", "--output-fields=" + fields,
                                    *["UNIT=" + u for u in units]])
    for line in data.splitlines():
        row = json.loads(line)
        if "MESSAGE_ID" in row:
            yield {k: row[k] for k in [*fields.split(","), "__MONOTONIC_TIMESTAMP"] if k in row}


if __name__ == "__main__":
    if sys.argv[1:] == ["--unit-events"]:
        for event in unit_events():
            print(json.dumps(event))
    else:
        raw = Path(sys.argv[1]).read_text()
        journal = ""
        if sys.argv[2:] == ["--live"]:
            journal = "\n".join(map(json.dumps, unit_events()))
        elif len(sys.argv) == 3:
            journal = Path(sys.argv[2]).read_text()
        print(json.dumps(summarize(raw, journal), indent=2))
