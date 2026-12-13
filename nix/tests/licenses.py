"""Exercise the distribution license review gates with small offline sources."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import tempfile
import unittest


tool = Path(__file__).resolve().parents[1] / "licenses/generate.py"
generate = runpy.run_path(os.environ.get("LICENSE_GENERATOR", tool))["generate"]


class LicenseTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.crate = root / "alpha-1.0"
        self.crate.mkdir()
        (self.crate / "LICENSE").write_text("Terms from the package.\n")
        (root / "NOTICE").write_text("Inherited notice.\n")
        (root / "tree").write_text("alpha v1.0\npeerunlock v0.1.0 (/fixture)\n\n")
        (root / "crates.txt").write_text("linux|alpha-1.0|LICENSE @NOTICE\n")
        (root / "runtime.txt").write_text("linux|Native runtime|project:@NOTICE\n")
        (root / "Cargo.lock").write_text("locked")

        def sha(name):
            return hashlib.sha256((root / name).read_bytes()).hexdigest()

        (root / "sources.json").write_text(json.dumps({"NOTICE": {"sha256": sha("NOTICE")}}))
        self.review = {"inputs": {"Cargo.lock": sha("Cargo.lock")}, "licenses": {}}
        self.args = argparse.Namespace(catalog=root, system="x86_64-linux", project=root, tree=root / "tree",
                                       target_tree=root / "tree", vendor=root, std=root, musl=root,
                                       extra=root, output=root / "out",
                                       review_output=True)
        self.save_review()
        generate(self.args)
        self.review["licenses"][self.args.system] = sha("out")
        self.save_review()
        self.args.review_output = False

    def save_review(self):
        (self.args.catalog / "reviewed.json").write_text(json.dumps(self.review))

    def test_deterministic_with_associations(self):
        before = self.args.output.read_bytes()
        self.args.tree.write_text("peerunlock v0.1.1 (/other/path)\nalpha v1.0\nalpha v1.0 (*)\n")
        generate(self.args)
        self.assertEqual(before, self.args.output.read_bytes())
        self.assertEqual(before.count(b"Inherited notice."), 1)
        self.assertIn(b"Native runtime\nalpha-1.0", before)

    def test_changes_and_missing_inputs(self):
        cases = [(self.crate / "LICENSE", "Different terms", "unexpected LICENSES"),
                 (self.args.extra / "NOTICE", "New attribution", "changed supplemental"),
                 (self.args.tree, "unknown v1.1", "unreviewed Cargo graph"),
                 (self.args.project / "Cargo.lock", "new pin", "licensing review")]
        for path, change, message in cases:
            original = path.read_bytes()
            path.write_text(change)
            with self.subTest(path=path.name), self.assertRaisesRegex(ValueError, message):
                generate(self.args)
            path.write_bytes(original)
        (self.args.extra / "NOTICE").unlink()
        with self.assertRaises(FileNotFoundError):
            generate(self.args)

    def test_shared_file_preserves_source_names_and_checks_each_pin(self):
        catalog = self.args.catalog / "sources.json"
        sources = json.loads(catalog.read_text())
        sources["other"] = dict(sources["NOTICE"], file="NOTICE")
        catalog.write_text(json.dumps(sources))
        (self.args.catalog / "crates.txt").write_text("linux|alpha-1.0|LICENSE\n")
        (self.args.catalog / "runtime.txt").write_text("linux|Other|project:@other#1-1\n")
        self.args.review_output = True
        generate(self.args)
        self.assertIn("Other (other)", self.args.output.read_text())
        sources["NOTICE"]["sha256"] = "0" * 64
        catalog.write_text(json.dumps(sources))
        with self.assertRaisesRegex(ValueError, "changed supplemental source: NOTICE"):
            generate(self.args)

    def test_target_package_cannot_be_classified_as_host_only(self):
        (self.args.catalog / "crates.txt").write_text("linux|alpha-1.0|host-only\n")
        with self.assertRaisesRegex(ValueError, "host-only classification invalid"):
            generate(self.args)

    def test_incorrect_platform(self):
        self.args.system = "aarch64-darwin"
        with self.assertRaisesRegex(ValueError, "unreviewed Cargo graph"):
            generate(self.args)


if __name__ == "__main__":
    unittest.main()
