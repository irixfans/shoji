"""Run: python3 -m unittest test_modmap (from this directory)."""
import pathlib
import tempfile
import unittest

import modmap


class Executed(unittest.TestCase):
    def test_a_comment_line_in_an_executed_list_is_skipped(self):
        with tempfile.TemporaryDirectory() as d:
            crate = pathlib.Path(d)
            (crate / "executed.d").mkdir()
            (crate / "executed.d" / "b1.txt").write_text("# the base I/O run's blocks\n0x00144 0xc\n0x00300 0x4\n")
            fns = [(0x140, 0x40), (0x2b0, 0x80)]
            self.assertEqual(modmap.executed(crate, "b1", fns), {(0x140, 0x40), (0x2b0, 0x80)})


class Rebuilt(unittest.TestCase):
    def test_a_function_linked_past_the_image_still_counts_as_rebuilt(self):
        with tempfile.TemporaryDirectory() as d:
            crate = pathlib.Path(d)
            (crate / "src").mkdir()
            (crate / "src" / "pk_r.rs").write_text('#[link_section = ".text.fn_00140"]\n#[link_section = ".text.ovf.fn_2a870"]\n#[link_section = ".text.k1.fn_00200"]\n')
            self.assertEqual(modmap.rebuilt(crate), {0x140, 0x2a870, 0x200})


if __name__ == "__main__":
    unittest.main()
