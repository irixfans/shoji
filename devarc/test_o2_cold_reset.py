import importlib.util
import pathlib
import tempfile
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class ColdResetTests(unittest.TestCase):
    def reset_after(self, text):
        """Runs the cold-reset stand-in on a log with its grace period already spent; True if it reset the machine."""
        sent = []
        with tempfile.NamedTemporaryFile() as f:
            f.write(text)
            f.flush()
            run_qemu.LOG = f.name
            run_qemu.cold_deadline = time.time() - 1
            run_qemu.monitor = lambda mon, cmd: sent.append(cmd)
            run_qemu.o2_cold_reset("mon")
        return "system_reset" in sent

    def test_the_stage_start_after_a_request_means_no_reset(self):
        self.assertFalse(self.reset_after(b"devarc: bring-up and diagnostics firmware\nwindo2 HAL: cold reset\ndevarc: bring-up and diagnostics firmware\n"))

    def test_the_proms_start_after_a_request_means_no_reset(self):
        self.assertFalse(self.reset_after(b"Running power-on diagnostics...\nwindo2 HAL: cold reset\nRunning power-on diagnostics...\n"))

    def test_a_request_with_no_start_after_it_resets(self):
        self.assertTrue(self.reset_after(b"Running power-on diagnostics...\nwindo2 HAL: cold reset\n"))


if __name__ == "__main__":
    unittest.main()
