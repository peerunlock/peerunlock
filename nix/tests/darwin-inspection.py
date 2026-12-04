"""Offline rejection fixtures for the installed Darwin CLI inspector."""

from pathlib import Path
import json
import runpy
import struct
import sys
import unittest


script = sys.argv.pop() if len(sys.argv) == 2 else Path(__file__).resolve().parents[2] / "tools/inspect-darwin.py"
inspect = runpy.run_path(str(script))
commands = """Load command 0
          cmd LC_LOAD_DYLIB
         name /usr/lib/libSystem.B.dylib (offset 24)
Load command 1
          cmd LC_LOAD_DYLINKER
         name /usr/lib/dyld (offset 12)
Load command 2
          cmd LC_BUILD_VERSION
     platform 1
        minos 14.0
          sdk 14.4
Load command 3
          cmd LC_CODE_SIGNATURE
"""


class DarwinInspection(unittest.TestCase):
    def test_header(self):
        header = [0xFEEDFACF, 0x0100000C, 0, 2, 4]
        self.assertEqual(inspect["inspect_header"](struct.pack("<5I", *header)), 4)
        for index, value in [(0, 0xBEBAFECA), (0, 0xFEEDFACE), (1, 0x01000007), (2, 2), (3, 6)]:
            invalid = header.copy()
            invalid[index] = value
            with self.assertRaises(ValueError):
                inspect["inspect_header"](struct.pack("<5I", *invalid))

    def test_commands(self):
        check = inspect["inspect_commands"]
        self.assertEqual(check(commands, 4)["sdk"], "14.4")
        legacy = commands.replace("LC_BUILD_VERSION", "LC_VERSION_MIN_MACOSX").replace("minos", "version")
        self.assertEqual(check(legacy, 4)["deployment_target"], "14.0")
        for cmd in [*inspect["DYLIB_COMMANDS"], "LC_RPATH", "LC_DYLD_ENVIRONMENT"]:
            for path in ["@rpath/x", "/opt/homebrew/x", "/nix/store/x", "/usr/lib/libcrypto.dylib", "local"]:
                extra = f"Load command 4\n  cmd {cmd}\n  name {path} (offset 24)\n"
                with self.subTest(cmd=cmd, path=path), self.assertRaises(ValueError):
                    check(commands + extra, 5)
        with self.assertRaises(ValueError):
            check(commands + "Load command 4\n cmd LC_RPATH\n path /usr/lib (offset 12)\n", 5)
        for old, new in [("platform 1", "platform 2"), ("sdk 14.4", "sdk n/a"),
                         ("minos 14.0", ""), ("/usr/lib/dyld", "@loader_path/dyld"),
                         ("LC_CODE_SIGNATURE", "LC_UUID"), ("Load command 1", "missing")]:
            with self.assertRaises(ValueError):
                check(commands.replace(old, new), 4)

    def test_providers(self):
        symbols = "_aws_lc_0_47_0_example T 1 0\n"
        inspect["inspect_symbols"](symbols)
        for wrong in ["", "_ring_core_example T 1 0", symbols + "_ring_core_extra t 2 0"]:
            with self.assertRaises(ValueError):
                inspect["inspect_symbols"](wrong)

    def test_iconv_install_name(self):
        def with_iconv(path):
            extra = f"Load command 4\n cmd LC_LOAD_DYLIB\n name {path} (offset 24)\n"
            return inspect["inspect_commands"](commands + extra, 5)

        system_iconv = "/usr/lib/libiconv.2.dylib"
        self.assertIn(system_iconv, with_iconv(system_iconv)["libraries"])
        with self.assertRaisesRegex(ValueError, "unexpected LC_LOAD_DYLIB dependency"):
            with_iconv("/nix/store/fixture-libiconv-115.100.1/lib/libiconv.2.dylib")

    def test_inventory(self):
        cli = {"name": "peerunlock", "version": "0.1.0", "source": "local", "root": True}
        rs, sys_crate, ring, fips = [
            {"name": name, "version": "1.0.0", "source": "registry"}
            for name in ("aws-lc-rs", "aws-lc-sys", "ring", "aws-lc-fips-sys")
        ]
        check = inspect["inspect_inventory"]
        check(json.dumps({"packages": [cli, rs, sys_crate, ring]}))
        for invalid in [[cli, rs], [cli, sys_crate], [cli, rs, sys_crate, fips],
                        [cli, rs, {**sys_crate, "kind": "build"}], [rs, sys_crate],
                        [cli, rs, {"name": "aws-lc-sys"}], [cli, rs, sys_crate, {**fips, "kind": "other"}]]:
            with self.assertRaises(ValueError):
                check(json.dumps({"packages": invalid}))
        for damaged in ["", "{}", "corrupt", '{"packages":[]}{}']:
            with self.assertRaises((ValueError, KeyError)):
                check(damaged)


if __name__ == "__main__":
    unittest.main()
