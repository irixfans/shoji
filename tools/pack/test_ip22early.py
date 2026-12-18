"""Tests for ip22early.py: the closure on a small image, then the two stock images when IP24PROM_PAYLOAD and IP22PROM_PAYLOAD name them."""
import os
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ip22early as E  # noqa: E402
import ip22reloc as R  # noqa: E402

ROOT = Path(__file__).resolve().parents[2] / "ip22" / "prom"
P9 = 0x9FC00000
JR_RA = 0x03E00008


def jal(off):
    return 0x0C000000 | (P9 + off) >> 2 & 0x03FFFFFF


def j(off):
    return 0x08000000 | (P9 + off) >> 2 & 0x03FFFFFF


# a vector table (0x3c0 bytes) whose reset slot goes to the reset routine (0x3c0), which calls a helper (0x400) that calls a leaf (0x440) and
# jumps to the main routine's body at 0x540, inside the monitor function at 0x500; the other slots go to a handler (0x480) and, for most, the
# default handler (0x4c0), which calls the monitor
FUNCS = [(0x000, 0x3C0, "fn_000"), (0x3C0, 0x40, "fn_3c0"), (0x400, 0x40, "fn_400"), (0x440, 0x40, "fn_440"), (0x480, 0x40, "fn_480"),
         (0x4C0, 0x40, "fn_4c0"), (0x500, 0x40, "fn_500"), (0x540, 0x40, "fn_540"), (0x580, 0x40, "fn_580")]


def image(extra=None):
    img = bytearray(0x600)
    words = {0x000: j(0x3C0), 0x008: j(0x4C0), 0x200: j(0x480), 0x280: j(0x480), 0x300: j(0x480), 0x380: j(0x480),
             0x3C0: jal(0x400), 0x3C4: 0, 0x3C8: j(0x540), 0x3CC: 0,
             0x400: jal(0x440), 0x404: 0, 0x408: JR_RA, 0x40C: 0, 0x440: JR_RA, 0x444: 0, 0x480: JR_RA, 0x484: 0,
             0x4C0: jal(0x500), 0x4C4: 0, 0x500: jal(0x580), 0x504: 0, 0x580: JR_RA, 0x584: 0}
    words.update(extra or {})
    for at, w in words.items():
        struct.pack_into(">I", img, at, w)
    return bytes(img)


class Closure(unittest.TestCase):
    ENTRIES = (0x540, 0x4C0)

    def test_the_reset_routine_its_callees_and_the_vector_targets_are_raw(self):
        got = E.closure(image(), FUNCS, self.ENTRIES)
        self.assertEqual(got, [0x000, 0x3C0, 0x400, 0x440, 0x480])

    def test_the_monitor_entries_and_what_only_they_call_are_not(self):
        got = E.closure(image(), FUNCS, self.ENTRIES)
        for off in (0x4C0, 0x500, 0x580):
            self.assertNotIn(off, got)

    def test_a_call_through_a_register_is_refused(self):
        with self.assertRaises(E.EarlyError):
            E.closure(image({0x404: 0x0080F809}), FUNCS, self.ENTRIES)

    def test_an_entry_outside_every_function_is_refused(self):
        with self.assertRaises(E.EarlyError):
            E.closure(image(), FUNCS, (0x1000,))

    def test_a_vector_that_is_not_a_jump_is_refused(self):
        with self.assertRaises(E.EarlyError):
            E.closure(image({0x280: 0}), FUNCS, self.ENTRIES)


@unittest.skipUnless(os.environ.get("IP24PROM_PAYLOAD"), "IP24PROM_PAYLOAD names the user's IP24 5.3 Rev B10 image")
class IndyImage(unittest.TestCase):
    def test_the_closure_is_the_set_the_slice_1_capture_measured(self):
        img = Path(os.environ["IP24PROM_PAYLOAD"]).read_bytes()
        funcs = R.load_functions(ROOT / "functions.txt")
        self.assertEqual(set(E.closure(img, funcs, E.BOARDS["b10"]["entries"])), R.load_early(ROOT / "early.txt"))


@unittest.skipUnless(os.environ.get("IP22PROM_PAYLOAD"), "IP22PROM_PAYLOAD names the user's IP22 5.3 Rev E image")
class IndigoImage(unittest.TestCase):
    def test_early_reve_is_the_closure_of_the_rev_e_image(self):
        img = Path(os.environ["IP22PROM_PAYLOAD"]).read_bytes()
        funcs = R.load_functions(ROOT / "functions-reve.txt")
        got = E.closure(img, funcs, E.BOARDS["reve"]["entries"])
        self.assertEqual(set(got), R.load_early(ROOT / "early-reve.txt"))
        self.assertEqual(len(got), 39)


if __name__ == "__main__":
    unittest.main()
