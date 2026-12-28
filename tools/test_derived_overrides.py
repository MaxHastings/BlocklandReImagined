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


def run_git(args, cwd):
    command = " ".join(str(arg) for arg in args)
    result = subprocess.run(
        [str(arg) for arg in args], cwd=cwd, capture_output=True
    )
    if result.returncode:
        stdout = result.stdout.decode("utf-8", errors="replace")
        stderr = result.stderr.decode("utf-8", errors="replace")
        raise AssertionError(
            f"command failed ({result.returncode}): {command}\n"
            f"stdout:\n{stdout}\nstderr:\n{stderr}"
        )
    return result.stdout


def git_show(revision: str, path: str) -> bytes:
    # An empty revision addresses the index. Git object bytes are LF here;
    # checkout conversion must not become part of the reproduction contract.
    return run_git(["git", "show", f"{revision}:{path}"], ROOT)


class DerivedOverrides(unittest.TestCase):
    def test_patches_reproduce_the_current_templates(self):
        # Attributes and payload all come from Git objects, so checkout
        # conversion cannot change either the apply environment or assertion.
        attributes = git_show("", ".gitattributes")
        for autocrlf in ("false", "true"):
            for patch, base, relative in CASES:
                with self.subTest(patch=patch, autocrlf=autocrlf), tempfile.TemporaryDirectory() as folder:
                    run_git(["git", "init", "-q"], folder)
                    run_git(["git", "config", "core.autocrlf", autocrlf], folder)
                    (Path(folder) / ".gitattributes").write_bytes(attributes)
                    target = Path(folder) / relative
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(git_show(base, relative))
                    patch_path = Path(folder) / "overrides" / patch
                    patch_path.parent.mkdir(parents=True, exist_ok=True)
                    patch_path.write_bytes(git_show("", f"overrides/{patch}"))
                    run_git(["git", "apply", str(patch_path)], folder)
                    self.assertEqual(target.read_bytes(), git_show("", relative))


if __name__ == "__main__":
    unittest.main()
