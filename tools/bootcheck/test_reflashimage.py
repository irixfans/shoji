import importlib.machinery
import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("reflashimage", str(HERE / "reflashimage"))
mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("reflashimage", loader))
loader.exec_module(mod)

# a payload shaped like 6.210's: 1,476,264 bytes whose sum is a multiple of 256
PAYLOAD = bytes((i * 7) % 251 for i in range(1_476_263))
PAYLOAD += bytes([-sum(PAYLOAD) % 256])


class ReflashImage(unittest.TestCase):
    def test_the_image_keeps_the_payload_pads_after_it_and_sums_to_zero(self):
        img = mod.build(PAYLOAD, 0x1E_0000)
        self.assertEqual(len(img), 0x1E_0000)
        self.assertEqual(img[: len(PAYLOAD)], PAYLOAD)
        self.assertEqual(sum(img) % 256, 0)
        self.assertEqual(img[len(PAYLOAD)], mod.PAD)

    def test_the_origin_200_end_leaves_the_pattern_in_the_last_sector(self):
        payload = bytes(range(251)) * 3617  # 0xdddd0 bytes in the real payload; any length that sums to zero will do
        payload += bytes([-sum(payload) % 256])
        img = mod.build(payload, 0xE_0000)
        self.assertEqual((len(img), sum(img) % 256, img[len(payload)]), (0xE_0000, 0, mod.PAD))

    def test_a_payload_that_does_not_sum_to_zero_or_an_end_outside_the_code_area_is_refused(self):
        with self.assertRaises(SystemExit):
            mod.build(PAYLOAD[:-1] + bytes([PAYLOAD[-1] ^ 1]), 0x1E_0000)
        for end in (len(PAYLOAD), 0x20_0002, 0x1E_0001):
            with self.assertRaises(SystemExit):
                mod.build(PAYLOAD, end)


if __name__ == "__main__":
    unittest.main()
