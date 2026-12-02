"""Host test for the node-flash image of the Origin boards: `python3 -m unittest test_flash_lane` in this directory.

QEMU hands a little-endian IP27 CPU each flash doubleword unchanged, so the word it fetches at A is the image's
big-endian word at A ^ 4. An image stored as linked (little-endian words) runs as garbage there."""
import importlib.util
import pathlib
import struct
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("flash_lane", HERE / "flash-lane.py")
flash_lane = importlib.util.module_from_spec(spec)
spec.loader.exec_module(flash_lane)


def le_fetch(image, a):
    """The word a little-endian CPU gets at flash offset a (the node's doubleword reading)."""
    return struct.unpack(">I", image[a ^ 4:(a ^ 4) + 4])[0]


class FlashLane(unittest.TestCase):
    def test_a_little_endian_fetch_reads_every_linked_word(self):
        words = [0x40806800, 0x3c084020, 0x3c094020, 0x35298000, 0x01000003, 0x10210010, 0xdeadbeef]
        linked = b"".join(struct.pack("<I", w) for w in words)
        image = flash_lane.wordpairs(linked)
        for i, w in enumerate(words):
            self.assertEqual(le_fetch(image, 4 * i), w, hex(4 * i))

    def test_the_image_is_a_whole_number_of_doublewords(self):
        self.assertEqual(len(flash_lane.wordpairs(b"\1\2\3\4")) % 8, 0)

    def test_bytes_and_halfwords_of_rodata_read_back_too(self):
        linked = bytes(range(16))
        image = flash_lane.wordpairs(linked)
        for a in range(16):
            self.assertEqual(image[a ^ 7], linked[a], a)


if __name__ == "__main__":
    unittest.main()
