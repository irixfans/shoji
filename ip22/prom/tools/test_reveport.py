"""Run: python3 -m unittest test_reveport (from this directory). The source is a hand-made module: nothing here is SGI's."""
import unittest

import reveport

SRC = '''//! Work package x: a made-up module.

use core::arch::naked_asm;

use crate::hw::{rd32, wr32};

unsafe extern "C" {
    fn fn_00100(a: u32) -> u32;
    fn fn_00200(a: u32) -> u32;
}

/// Pairs, calls a pair.
#[unsafe(export_name = "rb_fn_00010")]
#[unsafe(link_section = ".text.fn_00010")]
#[inline(never)]
pub unsafe extern "C" fn first(a: u32) -> u32 {
    unsafe { fn_00100(a) + rd32(a) }
}

/// Has no counterpart.
#[unsafe(export_name = "rb_fn_00020")]
#[unsafe(link_section = ".text.fn_00020")]
#[inline(never)]
pub unsafe extern "C" fn second(a: u32) {
    unsafe { wr32(a, 1) }
}

/// Pairs, but calls a routine that has no counterpart.
#[unsafe(export_name = "rb_fn_00030")]
#[unsafe(link_section = ".text.fn_00030")]
#[inline(never)]
pub unsafe extern "C" fn third(a: u32) -> u32 {
    unsafe { fn_00200(a) }
}

macro_rules! wrapper {
    ($export:literal, $section:literal, $name:ident, $target:literal) => {
        #[unsafe(export_name = $export)]
        #[unsafe(link_section = $section)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $name() -> u32 {
            naked_asm!("jal {}", $target)
        }
    };
}
wrapper!("rb_fn_00040", ".text.fn_00040", call_100, "fn_00100");

const _: unsafe extern "C" fn(u32) -> u32 = fn_00100;
const _: unsafe extern "C" fn(u32) -> u32 = fn_00200;
'''
PAIRS = {0x10: 0x50, 0x30: 0x70, 0x40: 0x80, 0x100: 0x150}


class Port(unittest.TestCase):
    def test_a_function_moves_to_its_rev_e_offset_with_its_callees(self):
        text, held = reveport.port(SRC, PAIRS)
        self.assertEqual(held, [(0x10, 0x50), (0x40, 0x80)])
        self.assertIn('export_name = "rb_fn_00050"', text)
        self.assertIn('link_section = ".text.fn_00050"', text)
        self.assertIn("fn_00150(a)", text)
        self.assertIn('wrapper!("rb_fn_00080", ".text.fn_00080", call_100, "fn_00150");', text)

    def test_a_function_with_no_counterpart_or_an_unpaired_callee_is_left_out(self):
        text, _ = reveport.port(SRC, PAIRS)
        for gone in ("second", "third", "fn_00020", "fn_00200", "fn_00070"):
            self.assertNotIn(gone, text)

    def test_a_skipped_function_is_left_out(self):
        text, held = reveport.port(SRC, PAIRS, skip={0x10})
        self.assertEqual(held, [(0x40, 0x80)])
        self.assertNotIn("fn first", text)

    def test_what_nothing_uses_goes_too(self):
        text, _ = reveport.port(SRC, PAIRS, skip={0x40})
        self.assertNotIn("macro_rules", text)
        self.assertNotIn("naked_asm", text)
        self.assertIn("use crate::hw::rd32;", text)
        self.assertNotIn("wr32", text)

    def test_the_module_header_comment_is_not_carried(self):
        self.assertNotIn("//!", reveport.port(SRC, PAIRS)[0])

    def test_chunks_give_the_file_back_but_for_blank_lines(self):
        lines = lambda t: [l for l in t.split("\n") if l.strip()]
        self.assertEqual(lines("\n".join(reveport.chunks(SRC))), lines(SRC))


if __name__ == "__main__":
    unittest.main()
