import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "sync_version.py"


class SyncVersionTests(unittest.TestCase):
    def make_project(self, base: Path) -> None:
        (base / "src-tauri").mkdir(parents=True)
        (base / "package.json").write_text('{\n  "name": "comparer",\n  "version": "0.1.0"\n}\n', encoding="utf-8")
        (base / "src-tauri" / "tauri.conf.json").write_text('{\n  "version": "0.1.0"\n}\n', encoding="utf-8")
        (base / "src-tauri" / "Cargo.toml").write_text(
            '[package]\nname = "comparer"\nversion = "0.1.0"\n', encoding="utf-8"
        )
        (base / "README.md").write_text("badge version-0.1.0-green.svg Comparer_Setup_0.1.0.exe\n", encoding="utf-8")
        (base / "README_EN.md").write_text("badge version-0.1.0-green.svg Comparer_Setup_0.1.0.exe\n", encoding="utf-8")

    def run_script(self, version: str, base: Path) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, str(SCRIPT), version, "--root", str(base)],
            text=True,
            capture_output=True,
        )

    def test_syncs_all_config_files(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            self.make_project(base)
            result = self.run_script("v1.0.1", base)
            self.assertEqual(result.returncode, 0, result.stderr)

            self.assertEqual(json.loads((base / "package.json").read_text(encoding="utf-8"))["version"], "1.0.1")
            self.assertEqual(
                json.loads((base / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["version"],
                "1.0.1",
            )
            self.assertIn('version = "1.0.1"', (base / "src-tauri" / "Cargo.toml").read_text(encoding="utf-8"))
            readme = (base / "README.md").read_text(encoding="utf-8")
            self.assertIn("version-1.0.1-green.svg", readme)
            self.assertIn("Comparer_Setup_1.0.1.exe", readme)

    def test_is_idempotent(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            self.make_project(base)
            self.assertEqual(self.run_script("1.0.1", base).returncode, 0)
            first = (base / "README.md").read_text(encoding="utf-8")
            self.assertEqual(self.run_script("1.0.1", base).returncode, 0)
            self.assertEqual(first, (base / "README.md").read_text(encoding="utf-8"))

    def test_rejects_invalid_version(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            self.make_project(base)
            result = self.run_script("release-1", base)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("版本号不合法", result.stderr)


if __name__ == "__main__":
    unittest.main()
