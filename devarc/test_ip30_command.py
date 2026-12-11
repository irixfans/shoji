"""The Octane's QEMU command from run-qemu.py: the processor count and where the stage lives."""
import importlib.util
import os
import pathlib
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class Ip30CommandTests(unittest.TestCase):
    def command(self, env=None, size=4096, cpu=None):
        with tempfile.TemporaryDirectory() as d, mock.patch.dict(os.environ, env or {}, clear=True):
            flash = pathlib.Path(d, "stage.bin")
            flash.write_bytes(b"\x5a" * size)
            cmd = run_qemu.ip30_command("qemu", str(flash), d, cpu)
            raw = pathlib.Path(d, "flash.raw")
            return cmd, (raw.read_bytes() if raw.exists() else None), d

    def test_one_processor_by_default_and_the_stage_is_a_bios(self):
        cmd, raw, d = self.command()
        self.assertEqual(cmd[3:7], ["-m", "128M", "-smp", "1"])
        self.assertEqual(cmd[1:3], ["-M", "octane,x-heart-bank-wrap=on"])
        self.assertIn("-bios", cmd)
        self.assertEqual(cmd[-1], "-S")
        self.assertIsNone(raw)

    def test_the_processor_count_and_machine_come_from_the_environment(self):
        cmd, _, _ = self.command({"DEVARC_SMP": "2", "DEVARC_MACHINE": "octane2", "DEVARC_MEM": "256M"})
        self.assertEqual(cmd[1:3], ["-M", "octane2,x-heart-bank-wrap=on"])
        self.assertEqual(cmd[cmd.index("-smp") + 1], "2")
        self.assertEqual(cmd[cmd.index("-m") + 1], "256M")

    def test_an_smp_in_the_extra_arguments_is_not_set_twice(self):
        cmd, _, _ = self.command({"DEVARC_SMP": "1", "DEVARC_QEMU_ARGS": "-vga none -smp 2"})
        self.assertNotIn("-smp", cmd)

    def test_pflash_binds_a_1_mib_copy_erased_above_the_stage(self):
        cmd, raw, d = self.command({"DEVARC_IP30_PFLASH": "1"}, size=5000)
        self.assertNotIn("-bios", cmd)
        self.assertEqual(cmd[2], "octane,x-heart-bank-wrap=on,node0-flash=flash")
        self.assertEqual(cmd[cmd.index("-blockdev") + 1], f"driver=file,filename={d}/flash.raw,node-name=flash")
        self.assertEqual(len(raw), 1 << 20)
        self.assertEqual(raw[:5000], b"\x5a" * 5000)
        self.assertEqual(raw[5000:], b"\xff" * ((1 << 20) - 5000))

    def test_a_stage_that_reaches_the_pds_block_is_refused(self):
        with self.assertRaises(SystemExit):
            self.command({"DEVARC_IP30_PFLASH": "1"}, size=run_qemu.IP30_PDS_START + 1)
        self.command({"DEVARC_IP30_PFLASH": "1"}, size=run_qemu.IP30_PDS_START)

    def test_a_cpu_is_passed_through(self):
        cmd, _, _ = self.command(cpu="R12000")
        self.assertEqual(cmd[-2:], ["-cpu", "R12000"])


if __name__ == "__main__":
    unittest.main()
