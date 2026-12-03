"""Run: python3 -m unittest test_ovf_layout (from this directory)."""
import contextlib
import io
import os
import sys
import tempfile
import unittest

import ovf_layout

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tools", "pack"))
from test_overlay import elf  # noqa: E402

ADDR = 0xC00000001FC00000


class Layout(unittest.TestCase):
    def run_layout(self, fns, secs, pre=None, extra=None, executed=None, out=None, port=()):
        """The placements ovf_layout chooses for functions.txt lines `fns` and ELF sections `secs`. `out`, if
        given, collects the layout's printed lines."""
        with tempfile.TemporaryDirectory() as d:
            open(os.path.join(d, "functions.txt"), "w").write("# c\n" + fns)
            if pre is not None:
                open(os.path.join(d, "pre_copy.txt"), "w").write(pre)
            if extra is not None:
                open(os.path.join(d, "extra_holes.txt"), "w").write(extra)
            if executed is not None:
                open(os.path.join(d, "executed.txt"), "w").write("# c\n" + executed)
            open(os.path.join(d, "elf"), "wb").write(elf([(n, ADDR, b"\x11" * size) for n, size in secs]))
            with contextlib.redirect_stdout(out if out is not None else io.StringIO()):
                ovf_layout.main(["", *port, os.path.join(d, "elf"), os.path.join(d, "functions.txt"), os.path.join(d, "out")])
            return {k: int(v, 16) - ADDR for k, v in (l.split() for l in open(os.path.join(d, "out")))}

    # fn_00200's code leaves a hole of 0x3fe0 bytes, bigger than the tail (0x2200), so best fit alone takes the tail.
    FNS = "0x00100 0x80 fn_00100\n0x00200 0x4000 fn_00200\n"
    SECS = [(".text.ovf.fn_00100", 0x300), (".text.fn_00200", 0x20)]

    def test_a_function_that_can_run_after_the_copy_stays_below_its_end(self):
        placed = self.run_layout(self.FNS, self.SECS)
        self.assertEqual(placed["fn_00100"], 0x220)

    def test_a_function_that_runs_only_before_the_copy_may_take_the_tail(self):
        placed = self.run_layout(self.FNS, self.SECS, pre="# c\n0x00100 fn_00100\n")
        self.assertEqual(placed["fn_00100"], 0xDDE00)

    def test_the_build_fails_when_a_function_that_can_run_after_the_copy_fits_nowhere_below(self):
        with self.assertRaises(SystemExit) as e:
            self.run_layout("0x00100 0x80 fn_00100\n", [(".text.ovf.fn_00100", 0x300)])
        self.assertIn("fn_00100", str(e.exception))
        self.assertIn("largest hole below it is 120 bytes", str(e.exception))

    def test_holes_that_touch_are_one_hole(self):
        # fn_00100's cleared end (0x108-0x200) and the extra range (0x200-0x400) are one hole of 0x2f8 bytes.
        fns = "0x00100 0x100 fn_00100\n0x00800 0x20 fn_00800\n"
        secs = [(".text.fn_00100", 8), (".text.ovf.fn_00800", 0x2E0)]
        out = io.StringIO()
        self.assertEqual(self.run_layout(fns, secs, extra="0x200 0x400\n", out=out)["fn_00800"], 0x108)
        self.assertIn("capacity below 0xdde00: 784 bytes free, 736 bytes of overflow after the copy placed, "
                      "48 bytes left, largest hole 24 bytes", out.getvalue())

    def test_equal_sized_functions_are_placed_in_offset_order_whatever_the_section_order(self):
        fns = "0x00100 0x400 fn_00100\n0x00200 0x400 fn_00200\n"
        secs = [(".text.ovf.fn_00100", 0x100), (".text.ovf.fn_00200", 0x100)]
        self.assertEqual(self.run_layout(fns, secs), self.run_layout(fns, secs[::-1]))

    def test_a_second_piece_is_placed_on_its_own_and_adds_no_hole(self):
        fns = "0x00100 0x1000 fn_00100\n"
        secs = [(".text.ovf.fn_00100", 0xF00), (".text.ovf.fn_00100.post", 0x300)]
        placed = self.run_layout(fns, secs, extra="0x2000 0x2400\n")
        self.assertEqual((placed["fn_00100"], placed["fn_00100.post"]), (0x108, 0x2000))

    def test_an_extra_range_holds_a_function_that_fits_nowhere_else(self):
        self.assertEqual(self.run_layout("0x00100 0x80 fn_00100\n", [(".text.ovf.fn_00100", 0x300)],
                                         extra="0x1000 0x1400\n")["fn_00100"], 0x1000)

    def test_an_extra_range_may_not_hold_an_executed_block(self):
        with self.assertRaises(SystemExit) as e:
            self.run_layout("0x00100 0x80 fn_00100\n", [(".text.ovf.fn_00100", 0x300)],
                            extra="0x1000 0x1400\n", executed="0x01100 0x10\n")
        self.assertIn("0x1000-0x1400 holds the executed block at 0x1100", str(e.exception))

    def test_a_hole_that_straddles_the_copy_end_is_usable_only_below_it(self):
        fns = "0x00100 0x80 fn_00100\n0xdd000 0x1000 fn_dd000\n"
        secs = [(".text.ovf.fn_00100", 0xDE0), (".text.fn_dd000", 0x20)]
        self.assertEqual(self.run_layout(fns, secs)["fn_00100"], 0xDD020)
        with self.assertRaises(SystemExit):
            self.run_layout(fns, [(".text.ovf.fn_00100", 0xDE4), (".text.fn_dd000", 0x20)])

    IP35 = ("--port", "ip35")

    def test_ip35_has_no_tail_so_an_overflow_function_takes_the_cleared_end_of_another(self):
        fns = "0x00100 0x80 fn_00100\n0x00200 0x100 fn_00200\n"
        secs = [(".text.ovf.fn_00100", 0xA0), (".text.fn_00200", 0x20)]
        self.assertEqual(self.run_layout(fns, secs, port=self.IP35)["fn_00100"], 0x220)

    def test_ip35_fails_when_no_hole_below_the_payload_end_is_big_enough(self):
        with self.assertRaises(SystemExit) as e:
            self.run_layout("0x00100 0x80 fn_00100\n", [(".text.ovf.fn_00100", 0x300)], port=self.IP35)
        self.assertIn("below 0x1686a8", str(e.exception))

    def test_ip35_extra_range_is_bounded_by_the_payload_end(self):
        with self.assertRaises(SystemExit) as e:
            self.run_layout("0x00100 0x80 fn_00100\n", [(".text.ovf.fn_00100", 0x300)], extra="0x168000 0x169000\n", port=self.IP35)
        self.assertIn("bad range", str(e.exception))


if __name__ == "__main__":
    unittest.main()
