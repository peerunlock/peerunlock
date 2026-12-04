"""Inspect the thin release CLI using defined symbols and final LLVM load commands."""

import json
from pathlib import Path
import re
import struct
import subprocess
import sys


# libSystem, libc's iconv, and the Objective-C / system framework crates in Cargo.lock.
LIBRARIES = {
    "/usr/lib/libSystem.B.dylib",
    "/usr/lib/libiconv.2.dylib",
    "/usr/lib/libobjc.A.dylib",
    "/System/Library/Frameworks/CoreFoundation.framework/Versions/A/CoreFoundation",
    "/System/Library/Frameworks/Foundation.framework/Versions/C/Foundation",
    "/System/Library/Frameworks/Security.framework/Versions/A/Security",
    "/System/Library/Frameworks/SystemConfiguration.framework/Versions/A/SystemConfiguration",
}
DYLIB_COMMANDS = {
    "LC_LOAD_DYLIB", "LC_LOAD_WEAK_DYLIB", "LC_REEXPORT_DYLIB",
    "LC_LAZY_LOAD_DYLIB", "LC_LOAD_UPWARD_DYLIB",
}
METADATA_COMMANDS = {
    "LC_SEGMENT_64", "LC_SYMTAB", "LC_DYSYMTAB", "LC_DYLD_INFO_ONLY",
    "LC_DYLD_CHAINED_FIXUPS", "LC_DYLD_EXPORTS_TRIE", "LC_UUID", "LC_MAIN",
    "LC_FUNCTION_STARTS", "LC_DATA_IN_CODE", "LC_SOURCE_VERSION",
}


def inspect_symbols(symbols):
    if not re.search(r"^_aws_lc_[0-9]", symbols, re.MULTILINE):
        raise ValueError("missing defined AWS-LC symbols")
    if re.search(r"^_ring_core_", symbols, re.MULTILINE):
        raise ValueError("found defined Ring symbols")


def inspect_header(header):
    # mach_header_64 in little-endian order. A universal binary has a different magic.
    magic, cpu, subtype, filetype, ncmds = struct.unpack("<5I", header)
    if (magic, cpu, subtype, filetype) != (0xFEEDFACF, 0x0100000C, 0, 2):
        raise ValueError("expected thin ARM64 (all) MH_EXECUTE")
    return ncmds


def field(block, name, pattern):
    matches = re.findall(rf"^[ \t]*{name}[ \t]+({pattern})[ \t]*$", block, re.MULTILINE)
    if len(matches) != 1:
        raise ValueError(f"missing or invalid {name} in {block}")
    return matches[0]


def inspect_commands(output, ncmds):
    blocks = re.split(r"^Load command [0-9]+\n", output, flags=re.MULTILINE)[1:]
    if len(blocks) != ncmds:
        raise ValueError("incomplete Mach-O load command listing")
    libraries = []
    versions = []
    loaders = []
    signatures = 0
    for block in blocks:
        cmd = field(block, "cmd", r"\S+")
        if cmd in DYLIB_COMMANDS or cmd == "LC_LOAD_DYLINKER":
            name = field(block, "name", r"[^\n]+ \(offset [0-9]+\)").rsplit(" (offset ", 1)[0]
            if cmd == "LC_LOAD_DYLINKER":
                loaders.append(name)
            elif name in LIBRARIES:
                libraries.append(name)
            else:
                raise ValueError(f"unexpected {cmd} dependency {name}")
        elif cmd in {"LC_BUILD_VERSION", "LC_VERSION_MIN_MACOSX"}:
            if cmd == "LC_BUILD_VERSION" and field(block, "platform", r"\S+").lower() not in {"1", "macos"}:
                raise ValueError("unexpected build platform")
            version = r"[1-9][0-9]*(?:\.[0-9]+){0,2}"
            minimum = field(block, "minos" if cmd == "LC_BUILD_VERSION" else "version", version)
            versions.append((minimum, field(block, "sdk", version)))
        elif cmd == "LC_CODE_SIGNATURE":
            signatures += 1
        elif cmd not in METADATA_COMMANDS:
            # Includes LC_RPATH and LC_DYLD_ENVIRONMENT, even with a system path.
            raise ValueError(f"unexpected Mach-O load command {cmd}")
    if loaders != ["/usr/lib/dyld"] or "/usr/lib/libSystem.B.dylib" not in libraries:
        raise ValueError("expected system dyld and libSystem")
    if len(versions) != 1 or signatures != 1:
        raise ValueError("expected one macOS deployment target, SDK and code signature")
    minimum, sdk = versions[0]
    return {"deployment_target": minimum, "sdk": sdk, "libraries": libraries}


def inspect_inventory(data):
    packages = json.loads(data)["packages"]
    runtime = set()
    for package in packages:
        if not all(isinstance(package.get(key), str) and package[key] for key in ("name", "version", "source")):
            raise ValueError("incomplete Cargo package record")
        kind = package.get("kind", "runtime")
        if kind == "runtime":
            runtime.add(package["name"])
        elif kind != "build":
            raise ValueError("invalid Cargo dependency kind")
    if [p["name"] for p in packages if p.get("root")] != ["peerunlock"]:
        raise ValueError("expected a peerunlock Cargo inventory")
    if not {"aws-lc-rs", "aws-lc-sys"} <= runtime or "aws-lc-fips-sys" in runtime:
        raise ValueError("unexpected runtime providers in Cargo inventory")


if __name__ == "__main__":
    mode, filename = sys.argv[1:]
    if mode == "symbols":
        inspect_symbols(Path(filename).read_text())
    elif mode == "final":
        with open(filename, "rb") as exe:
            count = inspect_header(exe.read(20))
        commands = subprocess.check_output(["llvm-otool", "-l", filename], text=True)
        print(json.dumps(inspect_commands(commands, count), indent=2))
        inspect_inventory(subprocess.check_output(["rust-audit-info", filename]))
    else:
        sys.exit("expected symbols or final")
