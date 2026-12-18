import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class ScriptRestart(unittest.TestCase):
    """A script step that restarts the guest (Start > Shut Down > Restart) leaves the CPUs big-endian unless the script's waits watch for it."""

    def setUp(self):
        self.sent = []
        self.order = ['"big"']

        def monitor(mon, cmd):
            self.sent.append(cmd)
            if cmd.startswith("qom-get"):
                return self.order[0]
            if cmd.startswith("qom-set"):
                self.order[0] = '"little"'
            return ""

        run_qemu.monitor = monitor

    def run_wait(self, sleep):
        bc = run_qemu.bootcheck()
        return bc.run_script("wait 1", run_qemu.Console("mon", 0), 1e12, "failed.ppm", sleep=sleep)

    def test_the_scripts_waits_put_the_processors_back_little_endian_after_a_restart(self):
        self.assertTrue(self.run_wait(run_qemu.script_sleep("mon", "ip30")))
        self.assertIn("qom-set /machine x-cpu-byte-order little", self.sent)
        self.assertEqual(self.sent[-1], "cont")

    def test_the_runners_own_sleep_does_not(self):
        self.assertTrue(self.run_wait(lambda s: None))
        self.assertNotIn("qom-set /machine x-cpu-byte-order little", self.sent)


if __name__ == "__main__":
    unittest.main()
