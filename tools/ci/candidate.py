"""Verify the native handoff and collect the three verified checksum receipts."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile


SYSTEMS = ("x86_64-linux", "aarch64-linux", "aarch64-darwin")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def filenames(system, identifier):
    if system == "aarch64-darwin":
        return {"peerunlock": f"peerunlock-{identifier}-{system}.zip"}
    require(system in SYSTEMS, f"unexpected system {system}")
    return {name: f"{name}-{identifier}-{system}-musl.tar.gz"
            for name in ("peerunlock", "peerunlockd")}


def handoff():
    env = os.environ
    require(env["BUILD_ATTEMPT"] == env["GITHUB_RUN_ATTEMPT"],
            "producer belongs to another attempt; re-run all jobs")
    ids = [env["CLI_ID"]]
    if env["SYSTEM"] != "aarch64-darwin":
        ids.append(env["DAEMON_ID"])
    else:
        require(not env["DAEMON_ID"], "unexpected Darwin daemon artifact")
    all_ids = ids + [env["EVIDENCE_ID"]]
    require(all(re.fullmatch(r"[1-9][0-9]*", i) for i in all_ids)
            and len(set(all_ids)) == len(all_ids), "missing or duplicate producer artifact ID")
    return ",".join(ids)


def unpack(archive, dest, name, license_digest):
    # Check all members before allowing the native unpacker to create files.
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as source:
            entries = [(i.filename, i.external_attr >> 16) for i in source.infolist()]
        command = ["unzip", "-q", str(archive)]
    else:
        with tarfile.open(archive, "r:gz") as source:
            entries = [(i.name, stat.S_IFREG | i.mode if i.isfile() else 0) for i in source]
        command = ["tar", "-xzf", str(archive)]
    expected = [(name, stat.S_IFREG | 0o755), ("LICENSES.txt", stat.S_IFREG | 0o644)]
    require(sorted(entries) == sorted(expected), f"unexpected members or modes in {archive.name}")
    subprocess.run(command, cwd=dest, check=True, umask=0o022)
    require(sha256(dest / "LICENSES.txt") == license_digest, f"incorrect LICENSES.txt in {archive.name}")
    require((dest / name).stat().st_mode == stat.S_IFREG | 0o755, f"lost executable mode on {name}")


def context(system):
    env = os.environ
    return dict(system=system, revision=env["GITHUB_SHA"], identifier=env["IDENTIFIER"],
                run=env["GITHUB_RUN_ID"], attempt=env["GITHUB_RUN_ATTEMPT"])


def verify():
    env = os.environ
    system = env["SYSTEM"]
    require(shutil.which("nix") is None, "expected a fresh host without Nix")
    temp = Path(env["RUNNER_TEMP"])
    evidence = temp / "evidence"
    dist = temp / "dist"
    checkout = Path.cwd()
    license_digest = json.loads((checkout / "nix/licenses/reviewed.json").read_text())["licenses"][system]
    remaining = (evidence / "hashes").read_text().splitlines()

    def verified_hash(path, label):
        digest = sha256(path)
        line = f"{digest}  {label}"
        require(line in remaining, f"producer checksum mismatch for {label}")
        remaining.remove(line)
        return digest

    verified_hash(evidence / "build.json", "build.json")
    build = json.loads((evidence / "build.json").read_text())
    names = filenames(system, env["IDENTIFIER"])
    require(build["system"] == system and build["revision"] == env["GITHUB_SHA"],
            "Nix archive source or system mismatch")
    package_version = tomllib.loads((checkout / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    require(build["version"] == package_version, "archive differs from workspace package version")
    if env["GITHUB_REF_TYPE"] == "tag":
        require(env["IDENTIFIER"] == "v" + build["version"], "archive package version differs from tag")
    display = package_version if env["OFFICIAL_RELEASE"] == "true" else f'{package_version}-dev+g{build["revision"][:12]}'
    require(build["locks"] == {p: sha256(checkout / p) for p in ("Cargo.lock", "flake.lock")},
            "Nix archive lockfile mismatch")
    require(set(build["outputs"]) == set(names), "incorrect package output set")
    require(set(p.name for p in dist.iterdir()) == set(names.values()), "incorrect download set")
    run = f'{env["GITHUB_SERVER_URL"]}/{env["GITHUB_REPOSITORY"]}/actions/runs/{env["GITHUB_RUN_ID"]}'
    provenance = (evidence / "provenance.txt").read_text().splitlines()
    for line in (f'source={env["GITHUB_SHA"]}', f'ref={env["GITHUB_REF"]}', f'system={system}',
                 f'identifier={env["IDENTIFIER"]}', f'cli-artifact={env["CLI_ID"]}', f'daemon-artifact={env["DAEMON_ID"]}',
                 f'version={build["version"]}', f'run={run} attempt={env["GITHUB_RUN_ATTEMPT"]}'):
        prefix = line.split("=", 1)[0] + "="
        require([p for p in provenance if p.startswith(prefix)] == [line],
                f"missing or conflicting producer provenance: {line}")
    checks = json.loads((evidence / "check-outputs.json").read_text())
    qualified = {out for check in checks for out in check["outputs"].values()}
    sums = {}
    with tempfile.TemporaryDirectory(dir=temp) as tmp:
        home = Path(tmp) / "empty-home"
        home.mkdir()
        clean_env = {"HOME": str(home), "PATH": "/usr/bin:/bin"}
        for name, filename in names.items():
            out = build["outputs"][name]
            require(out in qualified and out.startswith("/nix/store/") and not os.path.lexists(out),
                    f"expected absent, qualified store output for {name}")
            audit = f"audit/{name}.json"
            require((evidence / audit).stat().st_size > 0, f"empty inventory for {name}")
            verified_hash(evidence / audit, audit)
            archive = dist / filename
            extension = ".zip" if system == "aarch64-darwin" else ".tar.gz"
            sums[filename] = verified_hash(archive, name + extension)
            dest = Path(tmp) / name
            dest.mkdir()
            unpack(archive, dest, name, license_digest)
            verified_hash(dest / name, name)
        require(not remaining, "unexpected entries in producer checksums")
        for name in names:
            exe = Path(tmp) / name / name
            if system == "aarch64-darwin":
                subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--verbose=2", exe], check=True)
            version = subprocess.check_output([exe, "--version"], env=clean_env, text=True).rstrip("\n")
            require(version == f"{name} {display}", f"unexpected {name} version: {version!r}")
            print(f"{names[name]} reports {version}")
        subprocess.run([Path(tmp) / "peerunlock/peerunlock", "list"], env=clean_env, check=True)
    ids = dict(zip(names.values(), handoff().split(",")))
    return dict(**context(system), archives=sums, ids=ids)


def checksums(receipts):
    manifest = {}
    ids = []
    require(len(receipts) == len(SYSTEMS), "incomplete verification receipts")
    for system, receipt in zip(SYSTEMS, receipts):
        expected = context(system)
        sums = receipt["archives"]
        artifacts = receipt["ids"]
        require(receipt == dict(**expected, archives=sums, ids=artifacts), f"verification provenance mismatch for {system}")
        require(set(sums) == set(filenames(system, expected["identifier"]).values()),
                f"wrong verified archive set for {system}")
        require(artifacts.keys() == sums.keys(), f"missing verified artifact ID for {system}")
        ids.extend(artifacts.values())
        for name, digest in sums.items():
            require(re.fullmatch(r"[0-9a-f]{64}", digest), f"invalid digest for {name}")
            manifest[name] = digest
    require(all(re.fullmatch(r"[1-9][0-9]*", i) for i in ids) and len(set(ids)) == 5,
            "duplicate or invalid verified artifact IDs")
    return manifest_text(manifest), ids


def manifest_text(hashes):
    return "".join(f"{hashes[name]}  {name}\n" for name in sorted(hashes))


if __name__ == "__main__":
    command, = sys.argv[1:]
    if command == "handoff":
        print("ids=" + handoff())
    elif command == "verify":
        receipt = verify()
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            print("receipt=" + json.dumps(receipt), file=output)
    elif command == "checksums":
        receipts = [json.loads(os.environ[key]) for key in ("X64", "ARM", "MAC")]
        manifest, ids = checksums(receipts)
        path = Path(os.environ["RUNNER_TEMP"]) / "SHA256SUMS"
        path.write_bytes(manifest.encode())
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            print("ids=" + ",".join(ids), file=output)
            print("digest=" + sha256(path), file=output)
            print("attempt=" + os.environ["GITHUB_RUN_ATTEMPT"], file=output)
    else:
        sys.exit("expected handoff, verify or checksums")
