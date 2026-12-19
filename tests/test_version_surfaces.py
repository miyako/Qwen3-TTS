"""The destination's own version surfaces stay synchronized without a fixture copy."""
import json
from pathlib import Path
import sys
import unittest


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import bump_release


class VersionSurfaceTests(unittest.TestCase):
    def test_current_destination_has_one_consistent_version_surface_set(self):
        config = json.loads((ROOT / "template.json").read_text(encoding="utf-8"))
        if not config["initialized"]:
            self.skipTest("an uninitialized template has no destination version surfaces")
        # plan() refuses on the first stale or missing surface, so a same-version
        # plan proves the real repository is self-consistent and rewritable.
        _, updates = bump_release.plan(ROOT, config["version"])
        self.assertEqual(updates, {}, "a same-version plan must not rewrite anything")

        version = self.next_patch(config["version"])
        _, changed = bump_release.plan(ROOT, version)
        self.assertIn("README.md", changed)
        self.assertIn("tests/host/contract.json", changed)
        self.assertIn("tests/host/Project/Sources/Methods/Smoke.4dm", changed)
        self.assertIn("tests/test_cli.py", changed)
        self.assertIn("component/Qwen3-TTS/Documentation/Classes/TTS.md", changed)
        protocol = '{"protocol":1,"version":"' + version + '"}'
        for relative, text in changed.items():
            original = (ROOT / relative).read_text(encoding="utf-8")
            self.assertNotEqual(text, original, "bump must change " + relative)
            self.assertIn(version, text, "bump missed a version in " + relative)
        self.assertIn(protocol, changed["README.md"])
        self.assertIn(version, changed["template.json"])
        self.assertIn(version, changed["tests/host/contract.json"])
        self.assertIn('"tag": "' + version + '"', changed["README.md"])
        # The native CLI vectors substitute $VERSION, so they never need a write.
        self.assertIn('"$VERSION"', (ROOT / "tests/cli-contract.json").read_text())
        if config["language"] == "rust":
            # The executable name belongs to the pinned upstream crate, so the
            # Cargo package has a distinct identity in Cargo.toml and Cargo.lock.
            self.assertIn('name = "' + config["cli_package"] + '"', changed["cli/Cargo.toml"])

    @staticmethod
    def next_patch(version):
        major, minor, patch = (int(part) for part in version.split("."))
        return f"{major}.{minor}.{patch + 1}"


if __name__ == "__main__":
    unittest.main()
