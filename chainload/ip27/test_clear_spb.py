"""Host test for the Origin shim: `python3 -I test_clear_spb.py`.

The shim's cold reset leaves the stock PROM's ARCS parameter block at physical 0x1000. A processor the stage releases early reads
its signature as the stage's own, so every mode that resets into the stage must withdraw it first. The shim is a
no_std MIPS program; the test reads its source."""
import pathlib
import re
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SRC = (HERE / "src/main.rs").read_text()
BOARD = (HERE.parent.parent / "crates/chainload/src/ip27.rs").read_text()


def arm(mode):
    """The body of the shim's `match mode` arm for `mode`, up to the next arm."""
    start = SRC.index(f'        b"{mode}" => {{')
    end = SRC.index('\n        b"', start + 1)
    return SRC[start:end]


class ClearSpb(unittest.TestCase):
    def test_the_board_part_names_the_block_at_0x1000(self):
        self.assertRegex(BOARD, r"pub const SPB_PHYS: u32 = 0x1000;")

    def test_clear_spb_stores_zero_over_the_signature_word(self):
        body = SRC[SRC.index("fn clear_spb()") :]
        body = body[: body.index("\n}\n")]
        # through the cached window the shim flushes, so a dirty line cannot write the signature back over the zero
        self.assertIn("write_volatile(SPB as *mut u32, 0)", body)

    def test_both_committing_modes_clear_it_before_the_reset(self):
        for mode in ("commit", "flashcommit"):
            with self.subTest(mode=mode):
                body = arm(mode)
                self.assertIn("clear_spb();", body)
                self.assertLess(body.index("clear_spb();"), body.index("reset_node(fw)"))


if __name__ == "__main__":
    unittest.main()
