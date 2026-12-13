"""Build one archive's notices from a reviewed Cargo graph and immutable source trees."""
import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path


SYSTEMS = ("x86_64-linux", "aarch64-linux", "aarch64-darwin")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def scoped_records(path):
    for line in path.read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        scope, component, sources = line.split("|")
        if scope not in (*SYSTEMS, "all", "linux", "arm64"):
            raise ValueError(f"unknown platform scope {scope}")
        yield scope, component, sources.split()


def records(path, system):
    for scope, component, sources in scoped_records(path):
        if scope in ("all", system, system.split("-")[1]) or (scope == "arm64" and system.startswith("aarch64")):
            yield component, sources


def read_notice(path, span):
    text = path.read_text(encoding="utf-8")
    if span:
        start, end = map(int, span.split("-"))
        lines = text.splitlines()
        if not 1 <= start <= end <= len(lines):
            raise ValueError(f"invalid source range: {path}#{span}")
        text = "\n".join(lines[start - 1:end])
    if not text.strip():
        raise ValueError(f"empty notice: {path}")
    return text.rstrip("\n")


def external_packages(tree):
    workspace = {"peerunlock", "peerunlock-client", "peerunlock-core", "peerunlock-protocol", "peerunlockd", "peerunlock-mobile"}
    packages = set()
    for line in tree.read_text().splitlines():
        if line:
            name, version, *_ = line.split()
            if name not in workspace:
                packages.add(f"{name}-{version.removeprefix('v')}")
    return packages


def generate(args):
    catalog = args.catalog
    reviewed = json.loads((catalog / "reviewed.json").read_text())
    for path, expected in reviewed["inputs"].items():
        source = args.project / path
        actual = digest(source.read_bytes()) if source.is_file() else None
        if actual != expected:
            raise ValueError(f"licensing review required for changed {path}")

    crates = {}
    for crate, sources in records(catalog / "crates.txt", args.system):
        if crate in crates or not sources:
            raise ValueError(f"duplicate or empty license selection for {crate}")
        crates[crate] = sources
    resolved = external_packages(args.tree)
    if resolved != crates.keys():
        raise ValueError(f"unreviewed Cargo graph for {args.system}: {sorted(resolved ^ crates.keys())}")

    target = external_packages(args.target_tree)
    if not target <= resolved:
        raise ValueError("target tree disagrees with the full Cargo graph")
    data = render(args, crates, target, records(catalog / "runtime.txt", args.system),
                  json.loads((catalog / "sources.json").read_text()))
    if not args.review_output and digest(data) != reviewed["licenses"][args.system]:
        raise ValueError(f"unexpected LICENSES.txt for {args.system}; review the text before updating its digest")
    args.output.write_bytes(data)


def render(args, crates, target, runtime, supplemental):
    bodies = {}
    associations = defaultdict(set)
    files = {}
    for key, spec in supplemental.items():
        path = args.extra / spec.get("file", key)
        if digest(path.read_bytes()) != spec["sha256"]:
            raise ValueError(f"changed supplemental source: {key}")
        files[key] = path

    def collect(component, root, selector):
        name, _, span = selector.partition("#")
        if name.startswith("@"):
            path = files[name[1:]]
        elif name.startswith("$"):
            path = args.project / name[1:]
        else:
            path = root / name
        body = read_notice(path, span)
        if span:
            component += " (" + name.lstrip("@$") + ")"
        # Keep each MIT holder alongside its component when several packages
        # use the same permission and warranty text with different headings.
        prefix, permission, terms = body.partition("Permission is hereby granted, free of charge")
        if permission and len(prefix.splitlines()) <= 5:
            if prefix.strip():
                component += "\n    " + "\n    ".join(prefix.strip().splitlines())
            body = permission + terms
        # Plain license texts can differ solely in wrapping. Preserve a complete
        # original rendering. Keep composite files, tables and notices verbatim.
        plain = (body.startswith("Permission is hereby granted, free of charge")
                 or body.lstrip().startswith("Apache License\n"))
        key = " ".join(body.split()) if plain else body
        bodies[key] = min(body, bodies.get(key, body))
        associations[key].add(component)

    for crate, sources in crates.items():
        if sources == ["host-only"]:
            if crate in target:
                raise ValueError(f"host-only classification invalid for target package {crate}")
            continue
        for source in sources:
            collect(crate, args.vendor / crate, source)
    roots = {"project": args.project, "std": args.std, "musl": args.musl, "vendor": args.vendor}
    for component, sources in runtime:
        for source in sources:
            kind, path = source.split(":", 1)
            collect(component, roots[kind], path)

    sections = [f"PeerUnlock distribution licenses and notices ({args.system})",
                "PeerUnlock is available under MIT or Apache-2.0, at your option.\n"
                "Each section lists the components to which its text applies."]
    for key, components in sorted(associations.items(), key=lambda item: (sorted(item[1]), item[0])):
        sections.append("\n".join(sorted(components)) + "\n" + "-" * 72 + "\n" + bodies[key])
    return ("\n\n".join(sections) + "\n").encode("utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--system", choices=SYSTEMS, required=True)
    parser.add_argument("--catalog", type=Path, default=Path(__file__).resolve().parent)
    for name in ("project", "tree", "target-tree", "vendor", "std", "extra", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--musl", type=Path)
    parser.add_argument("--review-output", action="store_true",
                        help="write proposed text for review without comparing the final digest")
    generate(parser.parse_args())
