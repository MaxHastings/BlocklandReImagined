"""Reproduce the tracked derived overrides from their exact Git bases."""

from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
CASES = (
    (
        "gamemode_slayer-on_tick.patch",
        "09a6c3931^",
        "crates/addon-import/ports/gamemode_slayer/rules/slayer.rhai",
    ),
    (
        "gamemode_slayer_ctf-last-known-drop.patch",
        "03034fecfcca03cdaa04cf8b3766d6f2718e2983",
        "crates/addon-import/ports/gamemode_slayer_ctf/rules/ctf.rhai",
    ),
)


def git_show(revision: str, path: str) -> bytes:
    return subprocess.check_output(
        ["git", "show", f"{revision}:{path}"], cwd=ROOT
    )


class DerivedOverrides(unittest.TestCase):
    def test_patches_reproduce_the_current_templates(self):
        for patch, base, relative in CASES:
            with self.subTest(patch=patch), tempfile.TemporaryDirectory() as folder:
                subprocess.run(["git", "init", "-q"], cwd=folder, check=True)
                target = Path(folder) / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(git_show(base, relative))
                subprocess.run(
                    ["git", "apply", str(ROOT / "overrides" / patch)],
                    cwd=folder,
                    check=True,
                    capture_output=True,
                )
                self.assertEqual(target.read_bytes(), (ROOT / relative).read_bytes())


if __name__ == "__main__":
    unittest.main()
