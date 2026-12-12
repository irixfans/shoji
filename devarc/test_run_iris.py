import importlib.machinery
import importlib.util
import pathlib
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("run_iris", str(HERE / "run-iris.py"))
run_iris = importlib.util.module_from_spec(importlib.util.spec_from_loader("run_iris", loader))
loader.exec_module(run_iris)


def config(**env):
    return tomllib.loads(run_iris.config_text(env, "/o", "/w/vh.img", "/w/serial.log", "/w/ser", "/w/ci"))


class Config(unittest.TestCase):
    def test_the_default_run_has_the_console_socket_and_no_other_board_or_channel(self):
        c = config()
        self.assertEqual(c["serial_socket_b"], "/w/ser")
        self.assertNotIn("serial_socket_a", c)
        self.assertNotIn("graphics", c)
        self.assertTrue(c["headless"])

    def test_an_express_board_is_the_graphics_table_and_a_screen_turns_headless_off(self):
        c = config(DEVARC_GRAPHICS="xz", DEVARC_SHOT="/w/s.png", DEVARC_DISK="/d/big.img")
        self.assertEqual(c["graphics"], {"board": "xz"})
        self.assertFalse(c["headless"])
        self.assertEqual(c["scsi"]["2"]["path"], "/d/big.img")

    def test_channel_a_is_served_on_its_own_socket_beside_the_console(self):
        c = config(DEVARC_SERIAL_A="/w/a.sock")
        self.assertEqual((c["serial_socket_a"], c["serial_socket_b"]), ("/w/a.sock", "/w/ser"))

    def test_the_little_endian_prom_is_the_chip_image_with_no_patch_or_volume_header(self):
        c = config(DEVARC_LE_FLASH="/f/flash.bin", DEVARC_DISK="/d/big.img")
        self.assertEqual((c["prom"], c["nvram"]), ("/f/flash.bin", "/w/nvram.bin"))
        self.assertNotIn("prom_patch", c)
        self.assertEqual(list(c["scsi"]), ["2"])

    def test_the_cpu_config_eerom_file_starts_little_endian_and_is_256_bytes(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            run_iris.write_le_eerom(f"{d}/e")
            b = pathlib.Path(d, "e").read_bytes()
        self.assertEqual((len(b), b[:2], set(b[2:])), (256, b"\xfb\xff", {0xFF}))


if __name__ == "__main__":
    unittest.main()
