"""Run: python3 -m unittest test_revemap (from this directory). Hand-made images stand in for SGI's; with IP24PROM_PAYLOAD and
IP22PROM_PAYLOAD (the user's two images) set, the committed map is also rebuilt from them and checked."""
import os
import struct
import tempfile
import unittest

import revemap

HERE = os.path.dirname(os.path.abspath(__file__))
PROM = os.path.join(HERE, "..")
JAL = lambda off: 0x0C000000 | (0x1FC00000 + off) >> 2
JR_RA = 0x03E00008


def image(*funcs):
    """An image of the functions' words, back to back, and their (offset, size) list."""
    words, rows = [], []
    for f in funcs:
        rows.append((len(words) * 4, len(f) * 4))
        words += f
    return struct.pack(">%dI" % len(words), *words), rows


class Pair(unittest.TestCase):
    def test_call_targets_do_not_count_but_the_other_words_do(self):
        old, of = image([JAL(0x00), JR_RA, 0], [0x24020001, JR_RA, 0])
        new, nf = image([0x24020002, JR_RA, 0], [JAL(0x0C), JR_RA, 0], [0x24020001, JR_RA, 0])
        self.assertEqual(revemap.pair(old, of, new, nf), {0: 12, 12: 24})

    def test_a_routine_that_changed_has_no_row(self):
        old, of = image([0x24020001, JR_RA, 0])
        new, nf = image([0x24020002, JR_RA, 0])
        self.assertEqual(revemap.pair(old, of, new, nf), {})

    def test_routines_with_the_same_words_are_told_apart_by_the_callee_they_call(self):
        leaf1, leaf2 = [5, JR_RA, 0], [6, JR_RA, 0]
        old, of = image(leaf1, leaf2, [JAL(0x00), JR_RA, 0], [JAL(0x0C), JR_RA, 0])
        new, nf = image(leaf2, leaf1, [JAL(0x00), JR_RA, 0], [JAL(0x0C), JR_RA, 0])
        self.assertEqual(revemap.pair(old, of, new, nf), {0: 12, 12: 0, 24: 36, 36: 24})

    def test_identical_routines_between_paired_neighbours_take_their_order(self):
        leaf = [JR_RA, 0]
        old, of = image([1, JR_RA, 0], leaf, [2, JR_RA, 0])
        new, nf = image([9, JR_RA, 0], [1, JR_RA, 0], leaf, [2, JR_RA, 0], leaf)
        self.assertEqual(revemap.pair(old, of, new, nf), {0: 12, 12: 24, 20: 32})

    def test_two_old_routines_never_share_a_new_one(self):
        leaf = [JR_RA, 0]
        old, of = image(leaf, leaf)
        new, nf = image(leaf)
        self.assertEqual(revemap.pair(old, of, new, nf), {})

    def test_a_row_reads_back(self):
        old, of = image([1, JR_RA, 0])
        text = revemap.render({0: 0x40}, dict(of))
        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "map.txt"), "w") as f:
                f.write(text)
            self.assertEqual(revemap.read_rows(os.path.join(d, "map.txt")), {0: (0x40, 12)})


@unittest.skipUnless(os.environ.get("IP24PROM_PAYLOAD") and os.environ.get("IP22PROM_PAYLOAD"), "IP24PROM_PAYLOAD and IP22PROM_PAYLOAD (the user's images) are not set")
class CommittedMap(unittest.TestCase):
    def setUp(self):
        with open(os.environ["IP24PROM_PAYLOAD"], "rb") as f:
            self.old = f.read()
        with open(os.environ["IP22PROM_PAYLOAD"], "rb") as f:
            self.new = f.read()
        self.rows = revemap.read_rows(os.path.join(PROM, "reve-map.txt"))

    def test_the_images_give_the_map_back(self):
        old = revemap.functions(os.path.join(PROM, "functions.txt"))
        pairs = revemap.pair(self.old, old, self.new, revemap.functions(os.path.join(PROM, "functions-reve.txt")))
        with open(os.path.join(PROM, "reve-map.txt")) as f:
            self.assertEqual(f.read(), revemap.render(pairs, dict(old)))

    def test_every_pair_has_the_same_words_and_its_calls_go_to_pairs(self):
        for a, (b, size) in self.rows.items():
            wa, wb = revemap.words(self.old, a, size), revemap.words(self.new, b, size)
            self.assertEqual(revemap.masked(wa), revemap.masked(wb), hex(a))
            for x, y in zip(revemap.targets(wa), revemap.targets(wb)):
                if x is not None and x in self.rows:
                    self.assertEqual(self.rows[x][0], y, hex(a))


if __name__ == "__main__":
    unittest.main()
