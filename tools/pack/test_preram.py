"""Run: uv run --with lz4==4.3.3 --with brotli==1.1.0 python -m unittest test_preram (from this directory)."""
import struct
import unittest

import preram

NOP, JR_RA = 0, 0x03E00008


def jal(target):
    return 3 << 26 | ((0x1FC00000 + target) >> 2) & 0x3FFFFFF


def img(ws):
    return preram.Image(struct.pack(">%dI" % len(ws), *ws), [(0, 0x10, "fn_a"), (0x10, 0x10, "fn_b"), (0x20, 0x10, "fn_c")])


def tb(n, off):
    return {"n": n, "ic": n, "k": "tb", "pa": hex(0x1FC00000 + off)}


def io(n, pa, d):
    return {"n": n, "ic": n, "k": "io", "pa": hex(pa), "d": d, "w": 4, "v": "0x0"}


class Split(unittest.TestCase):
    def test_boundary_skips_a_test_cycle_and_a_store_never_read(self):
        recs = [tb(1, 0), io(2, 0x20000000, "w"), io(3, 0x20000000, "r"), {"n": 4, "k": "cache", "ic": 4},
                io(5, 0x08700000, "w"), io(6, 0x08700004, "w"), io(7, 0x08700004, "r")]
        self.assertEqual(preram.boundary(recs), (6, 4))

    def test_the_earliest_store_wins_even_when_read_last(self):
        recs = [{"n": 1, "k": "cache", "ic": 1}, io(2, 0x08700000, "w"), io(3, 0x08700004, "w"),
                io(4, 0x08700004, "r"), io(5, 0x08700000, "r")]
        self.assertEqual(preram.boundary(recs)[0], 2)

    def test_no_read_back_means_no_boundary(self):
        self.assertEqual(preram.boundary([{"n": 1, "k": "cache", "ic": 1}, io(2, 0x08700000, "w")])[0], None)

    def test_entry_order_and_static_callees(self):
        im = img([jal(0x10), NOP, JR_RA, NOP, jal(0x20), NOP, JR_RA, NOP, JR_RA, NOP, NOP, NOP, JR_RA, NOP, NOP, NOP])
        self.assertEqual(preram.first_entries(im, [tb(1, 0), tb(9, 0x10)]), {"fn_a": 1, "fn_b": 9})
        self.assertEqual(im.callees(im.byname["fn_a"]), {"fn_b"})
        self.assertEqual(im.closure(["fn_b"], {"fn_c"}), {"fn_b"})
        self.assertEqual(im.closure(["fn_a"], set()), {"fn_a", "fn_b", "fn_c"})

    def test_split_removes_overlapping_spans_once(self):
        raw, rest = preram.split(bytes(range(32)), [(4, 8, "x"), (6, 12, "y")], [10, 20])
        self.assertEqual((raw, rest), (bytes(range(4, 18)) + bytes(range(20, 24)),
                                       bytes(range(4)) + bytes(range(18, 20)) + bytes(range(24, 32))))


if __name__ == "__main__":
    unittest.main()
