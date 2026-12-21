"""The run helpers name ORIGAMI_RUNS when it is unset instead of looking in a fixed directory (python3 -I ip32/prom/tools/run/test_run_env.py)."""
import importlib.util
import os
import pathlib
import subprocess
import sys
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
RECORD = HERE.parent.parent / "firmware" / "tests" / "record" / "ip32_alt_copy_qemu.py"


def bare_env(**extra):
    return {**{k: v for k, v in os.environ.items() if k != "LAUNCHER_RUNS"}, **extra}


class RunsDirectory(unittest.TestCase):
    def test_stop_at_end_refuses_to_guess_the_runs_directory(self):
        r = subprocess.run([sys.executable, "-I", str(HERE / "stop_at_end.py"), "x"], env=bare_env(), capture_output=True, text=True)
        self.assertEqual(r.returncode, 2)
        self.assertIn("LAUNCHER_RUNS", r.stderr)

    def test_dialog_needs_a_qemu_and_no_origami(self):
        env = bare_env(M5_RUN="r")
        for k in ("QSRC", "QEMU_O2", "QEMU", "M5_QEMU", "LAUNCHER", "M5_ORIGAMI"):
            env.pop(k, None)
        r = subprocess.run(["bash", str(HERE / "dialog.sh"), "img", "out"], env=env, capture_output=True, text=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("QEMU_O2", r.stderr)
        self.assertNotIn("LAUNCHER", (HERE / "dialog.sh").read_text())

    def test_the_alt_copy_recorder_refuses_it_too(self):
        spec = importlib.util.spec_from_file_location("alt_copy", RECORD)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        with mock.patch.dict(os.environ):
            os.environ.pop("LAUNCHER_RUNS", None)
            with self.assertRaises(SystemExit) as e:
                mod.runs_root()
        self.assertIn("LAUNCHER_RUNS", str(e.exception))


if __name__ == "__main__":
    unittest.main()
