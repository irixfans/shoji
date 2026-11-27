"""Run: python3 -m unittest test_vhdisk (from this directory)."""
import importlib.machinery
import importlib.util
import pathlib
import struct
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
_l = importlib.machinery.SourceFileLoader("vhdisk", str(HERE / "vhdisk"))
_s = importlib.util.spec_from_loader("vhdisk", _l)
vh = importlib.util.module_from_spec(_s)
sys.modules["vhdisk"] = vh
_l.exec_module(vh)


class BuildTests(unittest.TestCase):
    def setUp(self):
        self.files = [("shim", bytes(range(256)) * 5), ("layer", b"L" * 513), ("ntenv", b"A=1\n")]
        self.img = vh.build(self.files, bootfile="shim")

    def test_header_sums_to_zero_and_files_round_trip(self):
        self.assertTrue(vh.checksum_ok(self.img))
        for name, data in self.files:
            self.assertEqual(vh.extract(self.img, name), data)

    def test_files_sit_on_block_boundaries_after_the_header(self):
        starts = [b for _, b, _ in vh.entries(self.img)]
        self.assertEqual(starts, [1, 1 + 3, 1 + 3 + 2])
        self.assertEqual(len(self.img) % vh.SECTOR, 0)

    def test_partitions_and_bootfile(self):
        blocks, first, kind = struct.unpack(">III", self.img[vh.PT_AT + 96:vh.PT_AT + 108])
        self.assertEqual((blocks, first, kind), (1 + 3 + 2 + 1, 0, vh.PT_VOLHDR))
        self.assertEqual(self.img[8:12], b"shim")

    def test_a_flipped_byte_breaks_the_checksum(self):
        bad = bytearray(self.img)
        bad[0x60] ^= 1
        with self.assertRaises(ValueError):
            vh.entries(bytes(bad))

    def test_unused_entries_are_free(self):
        for i in range(len(self.files), vh.FILES):
            at = vh.VD_AT + 16 * i
            self.assertEqual(struct.unpack(">i", self.img[at + 8:at + 12])[0], -1)

    def test_refusals(self):
        for bad in ([], [("x" * 9, b"1")], [("a", b"1"), ("a", b"2")], [("", b"1")]):
            with self.assertRaises(ValueError):
                vh.build(bad)
        with self.assertRaises(ValueError):
            vh.build([("a", b"1")], bootfile="b")
        with self.assertRaises(ValueError):
            vh.build([(f"f{i}", b"1") for i in range(16)])

    def test_size_pads_the_disk(self):
        img = vh.build([("a", b"1")], size=1 << 20)
        self.assertEqual(len(img), 1 << 20)
        self.assertTrue(vh.checksum_ok(img))


if __name__ == "__main__":
    unittest.main()
