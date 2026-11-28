"""Run: python3 -m unittest test_asmgen (from this directory). Hand-made rows stand in for objdump's output: nothing here is SGI's."""
import unittest

import asmgen

ROWS = [
    (0x100, 0x27BDFFE0, "addiu\tsp,sp,-32"),
    (0x104, 0x10400003, "beq\tv0,zero,0xbfc00114"),
    (0x108, 0, "sll\tzero,zero,0x0"),
    (0x10C, 0x0FF00080, "jal\t0xbfc00200"),
    (0x110, 0x3401F000, "dli\tat,0xf000"),
    (0x114, 0x40826000, "mtc0\tv0,c0_sr"),
    (0x118, 0x44041800, "mfc1\ta0,$f3"),
    (0x11C, 0x1400FFF8, "bne\tzero,zero,0xbfc00100"),
    (0x120, 0x03E00008, "jr\tra"),
    (0x124, 0x27BD0020, "addiu\tsp,sp,32"),
]
STARTS = [0x100, 0x200]


class RenderTests(unittest.TestCase):
    def setUp(self):
        self.out = "\n".join(asmgen.render(ROWS, STARTS, "demo", 0x100))

    def test_the_item_carries_the_flash_offset_in_its_names(self):
        self.assertIn('export_name = "rb_fn_00100"', self.out)
        self.assertIn('link_section = ".text.fn_00100"', self.out)
        self.assertIn("pub unsafe extern \"C\" fn demo()", self.out)

    def test_a_branch_inside_the_function_becomes_a_numbered_label(self):
        self.assertIn('"beq $v0, $zero, 2f"', self.out)
        self.assertIn('"bne $zero, $zero, 1b"', self.out)
        self.assertIn('"1:"', self.out)
        self.assertIn('"2:"', self.out)

    def test_a_call_names_the_function_it_lands_on(self):
        self.assertIn('"jal fn_00200"', self.out)

    def test_an_alias_objdump_keeps_becomes_its_real_instruction(self):
        self.assertIn('"ori $at, $zero, 0xf000"', self.out)

    def test_cop0_registers_are_numbers_and_floating_point_words_stay_words(self):
        self.assertIn('"mtc0 $v0, $12"', self.out)
        self.assertIn('".word 0x44041800 # mfc1 a0,$f3"', self.out)

    def test_a_zero_word_is_a_nop(self):
        self.assertIn('"nop"', self.out)

    def test_a_target_inside_another_function_is_that_function_plus_an_offset(self):
        rows = [(0x100, 0x08000000 | (0x1FC00210 >> 2 & 0x3FFFFFF), "j\t0xbfc00210"), (0x104, 0, "sll\tzero,zero,0x0")]
        out = "\n".join(asmgen.render(rows, STARTS, "demo", 0x100))
        self.assertIn('"j fn_00200 + 16"', out)


if __name__ == "__main__":
    unittest.main()
