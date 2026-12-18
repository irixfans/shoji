import importlib.util
import pathlib
import tempfile
import time
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class Proc:
    """A QEMU that quits with `status` after `polls` looks, or never."""

    def __init__(self, status=None, polls=0):
        self.returncode, self.status, self.polls = None, status, polls

    def poll(self):
        if self.status is not None and self.polls <= 0:
            self.returncode = self.status
        self.polls -= 1
        return self.returncode


class WaitExit(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.addCleanup(self.d.cleanup)
        self.report = pathlib.Path(self.d.name) / "exit.txt"
        patch = mock.patch.object(run_qemu.time, "sleep", lambda s: None)  # the polls need no real seconds
        patch.start()
        self.addCleanup(patch.stop)

    def run_wait(self, p, deadline=None, reached=True):
        run_qemu.wait_exit(p, time.time() + 5 if deadline is None else deadline, str(self.report), reached)
        return self.report.read_text()

    def test_a_qemu_that_quits_by_itself_is_reported_with_its_status(self):
        self.assertRegex(self.run_wait(Proc(0, polls=3)), r"^qemu exited by itself with status 0 \d+ s after the shutdown request\n$")

    def test_a_crash_is_not_a_clean_exit(self):
        self.assertIn("with status -11", self.run_wait(Proc(-11)))

    def test_a_qemu_still_running_at_the_deadline_is_reported_as_running(self):
        self.assertRegex(self.run_wait(Proc(), deadline=time.time() - 1), r"^qemu still running \d+ s after the shutdown request\n$")

    def test_a_script_that_never_reached_the_shutdown_does_not_wait_and_says_so(self):
        p = Proc()
        self.assertIn("script ended before the shutdown request", self.run_wait(p, reached=False))


if __name__ == "__main__":
    unittest.main()
