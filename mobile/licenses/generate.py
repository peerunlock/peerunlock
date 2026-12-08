"""Collect notices for the union of both Android target graphs."""
import argparse
import json
import sys
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
for name in ("catalog", "project", "tree", "target-tree", "vendor", "std", "extra", "output"):
    parser.add_argument("--" + name, type=Path, required=True)
args = parser.parse_args()
sys.path.insert(0, str(args.catalog))
from generate import external_packages, render, scoped_records

args.system = "Android arm64-v8a and x86_64"
args.musl = None
mobile = Path(__file__).resolve().parent
components = dict((name, sources) for _, name, sources in scoped_records(args.catalog / "crates.txt"))
components.update((name, sources) for _, name, sources in scoped_records(mobile / "crates.txt"))
resolved = external_packages(args.tree)
target = external_packages(args.target_tree)
crates = {name: components[name] for name in sorted(resolved)}
runtime = [(name, sources) for scope, name, sources in scoped_records(args.catalog / "runtime.txt")
           if scope == "all" or (scope in ("arm64", "x86_64-linux") and name.startswith("AWS-LC "))]
runtime.append(("UniFFI generated Kotlin (source https://github.com/mozilla/uniffi-rs/tree/v0.33.0)",
                ["project:@uniffi-license"]))
supplemental = json.loads((args.catalog / "sources.json").read_text())
supplemental.update(json.loads((mobile / "sources.json").read_text()))
args.output.write_bytes(render(args, crates, target, runtime, supplemental))
