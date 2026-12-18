"""What run-qemu.py decides for an IP35 machine: the processor model it picks and how it waits for QEMU's monitor."""
import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class Ip35CpuTests(unittest.TestCase):
    def test_the_ip53_products_take_the_r16000_and_the_others_the_r14000(self):
        for machine in ("origin350,topology=origin350-ip53,nodes=1", "onyx350,topology=onyx350-ip53,nodes=1", "tezro,topology=tezro-ip53,nodes=1"):
            self.assertEqual(run_qemu.ip35_cpu(machine), "R16000", machine)
        for machine in ("origin300", "fuel,topology=fuel,nodes=1"):
            self.assertEqual(run_qemu.ip35_cpu(machine), "R14000", machine)


class AccelTests(unittest.TestCase):
    def test_icount_takes_single_threaded_tcg_because_qemu_refuses_it_with_mttcg(self):
        self.assertEqual(run_qemu.ip35prom_accel("-drive if=none,id=d0 -icount shift=3,sleep=off"), "tcg,thread=single")
        self.assertEqual(run_qemu.ip35prom_accel("-drive if=none,id=d0"), "tcg,thread=multi")


class MonitorWaitTests(unittest.TestCase):
    def test_a_qemu_that_quit_ends_the_wait_with_its_status_not_a_refused_connection(self):
        class Dead:
            returncode = 1

            def poll(self):
                return 1

        with self.assertRaises(SystemExit) as e:
            run_qemu.wait_for_monitor("/nonexistent/mon", Dead())
        self.assertIn("status 1", str(e.exception))


if __name__ == "__main__":
    unittest.main()
