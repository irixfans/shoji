import importlib.util
import os
import pathlib
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)

CPU = "R5000,x-r5000-ec=3,x-r5000-ep=5,big-endian=off"


class ByteOrderTests(unittest.TestCase):
    def order(self, value):
        env = {} if value is None else {"DEVARC_O2_BYTE_ORDER": value}
        with mock.patch.dict(os.environ, env, clear=True), mock.patch("sys.stderr") as err:
            return run_qemu.o2_byte_order(CPU), "".join(c.args[0] for c in err.write.call_args_list)

    def test_the_default_is_little_endian_and_says_nothing(self):
        self.assertEqual(self.order(None), (CPU, ""))

    def test_big_flips_the_cpu_and_logs_the_approximation(self):
        cpu, said = self.order("big")
        self.assertEqual(cpu, CPU.replace("off", "on"))
        self.assertIn("APPROXIMATION", said)

    def test_little_is_logged_too(self):
        cpu, said = self.order("little")
        self.assertEqual(cpu, CPU)
        self.assertIn("APPROXIMATION", said)

    def test_anything_else_is_refused(self):
        with self.assertRaises(SystemExit):
            self.order("middle")

    def test_a_cpu_string_with_no_byte_order_is_refused_whatever_the_order(self):
        for order in (None, "big", "little"):
            with self.assertRaises(SystemExit) as e:
                with mock.patch.dict(os.environ, {} if order is None else {"DEVARC_O2_BYTE_ORDER": order}, clear=True), mock.patch("sys.stderr") as err:
                    run_qemu.o2_byte_order("R5000,x-r5000-ec=3")
            self.assertIn("big-endian=", str(e.exception))
            self.assertEqual(err.write.call_args_list, [])

    def test_big_endian_on_in_the_string_flips_to_little(self):
        with mock.patch.dict(os.environ, {"DEVARC_O2_BYTE_ORDER": "little"}, clear=True), mock.patch("sys.stderr"):
            self.assertEqual(run_qemu.o2_byte_order("R5000,big-endian=on"), "R5000,big-endian=off")


if __name__ == "__main__":
    unittest.main()
