import importlib.util
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class ColdResetTests(unittest.TestCase):
    def test_the_bench_never_resets_an_o2_the_guest_asked_to_restart(self):
        """The guest's CRIME store restarts the model; a bench that also reset it would hide a missing or refused store."""
        sent = []
        with tempfile.NamedTemporaryFile() as f:
            f.write(b"Running power-on diagnostics...\nwindo2 HAL: cold reset\n")
            f.flush()
            run_qemu.LOG = f.name
            run_qemu.cold_deadline = 0  # a stand-in's grace period, long spent
            run_qemu.monitor = lambda mon, cmd: sent.append(cmd) or ""
            run_qemu.idle("mon", "o2", 1)
        self.assertEqual(sent, [])


if __name__ == "__main__":
    unittest.main()
