"""Host test for the configuration record of the Origin boards' flash images: `python3 -m unittest test_flash_conf` in this directory."""
import importlib.util
import pathlib
import struct
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("flash_conf", HERE / "flash-conf.py")
flash_conf = importlib.util.module_from_spec(spec)
spec.loader.exec_module(flash_conf)


class FlashConf(unittest.TestCase):
    def test_the_record_is_signed_and_its_mode_word_says_little_endian(self):
        image = b"\1" * 0x60 + bytes(0x50) + b"\2" * 0x100
        out = flash_conf.with_record(image)
        self.assertEqual(out[0x68:0x70], b"ip27conf")
        self.assertEqual(struct.unpack_from(">I", out, 0x64)[0] & 0x8000, 0)
        self.assertEqual((out[:0x60], out[0xb0:]), (image[:0x60], image[0xb0:]))

    def test_code_in_the_records_place_is_refused(self):
        for at in (0x60, 0xaf):
            image = bytearray(0x200)
            image[at] = 1
            with self.subTest(at=hex(at)), self.assertRaises(SystemExit):
                flash_conf.with_record(bytes(image))


if __name__ == "__main__":
    unittest.main()
