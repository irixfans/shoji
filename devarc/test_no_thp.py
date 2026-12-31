"""DEVARC_NO_THP: QEMU starts with transparent huge pages off, and only when asked."""
import ctypes
import importlib.util
import os
import pathlib
import subprocess
import sys
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)

PR_GET_THP_DISABLE = 42
ASK = [sys.executable, "-c", f"import ctypes; print(ctypes.CDLL(None).prctl({PR_GET_THP_DISABLE}, 0, 0, 0, 0))"]


def thp_disabled_in_the_started_program(value):
    env = {k: v for k, v in os.environ.items() if k != "DEVARC_NO_THP"} | ({"DEVARC_NO_THP": value} if value else {})
    with mock.patch.dict(os.environ, env, clear=True):
        p = run_qemu.start_qemu(ASK, stdout=subprocess.PIPE)
    return int(p.communicate()[0])


class NoThpTests(unittest.TestCase):
    def test_the_started_program_has_huge_pages_off_when_asked(self):
        self.assertEqual(thp_disabled_in_the_started_program("1"), 1)

    def test_nothing_changes_when_not_asked_and_the_launcher_keeps_its_own_setting(self):
        own = ctypes.CDLL(None).prctl(PR_GET_THP_DISABLE, 0, 0, 0, 0)
        thp_disabled_in_the_started_program("1")
        self.assertEqual(ctypes.CDLL(None).prctl(PR_GET_THP_DISABLE, 0, 0, 0, 0), own)
        self.assertEqual(thp_disabled_in_the_started_program(None), own)


if __name__ == "__main__":
    unittest.main()
