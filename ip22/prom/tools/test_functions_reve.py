"""Run: python3 -m unittest test_functions_reve (from this directory). With IP22PROM_PAYLOAD (the user's Rev E image) set, the list
is also rebuilt from the image and compared."""
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
PROM = os.path.join(HERE, "..")
PACK = os.path.join(HERE, "..", "..", "..", "tools", "pack")


class FunctionListTests(unittest.TestCase):
    """The Rev E list is contiguous, covers the code, and is what the image gives."""

    def lines(self, name):
        with open(os.path.join(PROM, name)) as f:
            rows = [line.split() for line in f if line.strip() and not line.startswith("#")]
        return [(int(off, 16), int(size, 16), fn) for off, size, fn in rows]

    def test_the_rev_e_list_covers_its_code_without_a_gap(self):
        rows = self.lines("functions-reve.txt")
        self.assertEqual(rows[0][0], 0)
        for (a, size, _), (b, _, _) in zip(rows, rows[1:]):
            self.assertEqual(a + size, b)
        self.assertEqual(rows[-1][0] + rows[-1][1], 0x52B70)
        self.assertTrue(all(off % 4 == 0 and size % 4 == 0 for off, size, _ in rows))

    def test_the_rev_e_list_names_each_start_by_its_offset(self):
        for off, _, name in self.lines("functions-reve.txt"):
            self.assertIn(name, ("fn_%05x" % off, "data_%05x" % off))

    def test_the_main_routine_the_reset_routine_jumps_to_is_a_function_of_its_own(self):
        # fn_0212c's last word is padding, and the one-image flash keeps the error-path function before it raw while the main routine moves
        starts = {off: size for off, size, _ in self.lines("functions-reve.txt")}
        self.assertEqual((starts[0x212C], starts.get(0x21A0)), (0x74, 0x308))

    @unittest.skipUnless(os.environ.get("IP22PROM_PAYLOAD"), "IP22PROM_PAYLOAD (the user's Rev E image) is not set")
    def test_the_image_gives_the_list_back(self):
        sys.path.insert(0, PACK)
        import funcmap
        with open(os.environ["IP22PROM_PAYLOAD"], "rb") as f:
            data = f.read()
        self.assertEqual(len(data), 524288)
        add, drop = funcmap.read_hand(os.path.join(PROM, "hand-reve.txt"))
        starts, text, calls = funcmap.plan(data, 0x52B70, [(0, 0x400)], add, drop, text=True)
        want = funcmap.format_list(starts, 0x52B70, "IP22 5.3 Rev E", text)
        with open(os.path.join(PROM, "functions-reve.txt")) as f:
            got = [l for l in f if not l.startswith("#")]
        self.assertEqual(got, [l for l in want.splitlines(True) if not l.startswith("#")])




if __name__ == "__main__":
    unittest.main()
