"""Run: python3 -m unittest test_asmgen (from this directory). Hand-made rows stand in for objdump's output: nothing here is SGI's."""
import unittest
from unittest import mock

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

    def test_64_bit_arithmetic_is_a_word_on_the_32_bit_register_target_only(self):
        rows = [(0x100, 0x00042238, "dsll\ta0,a0,0x8"), (0x104, 0xDC820000, "ld\tv0,0(a0)")]
        self.assertIn('".word 0x00042238 # dsll a0,a0,0x8"', "\n".join(asmgen.render(rows, STARTS, "demo", 0x100)))
        self.assertIn('".word 0xdc820000 # ld v0,0(a0)"', "\n".join(asmgen.render(rows, STARTS, "demo", 0x100)))
        self.assertIn('"dsll $a0, $a0, 0x8"', "\n".join(asmgen.render(rows, STARTS, "demo", 0x100, n64=True)))

    def test_a_zero_word_is_a_nop(self):
        self.assertIn('"nop"', self.out)

    def test_a_target_inside_another_function_is_that_function_plus_an_offset(self):
        rows = [(0x100, 0x08000000 | (0x1FC00210 >> 2 & 0x3FFFFFF), "j\t0xbfc00210"), (0x104, 0, "sll\tzero,zero,0x0")]
        out = "\n".join(asmgen.render(rows, STARTS, "demo", 0x100))
        self.assertIn('"j fn_00200 + 16"', out)

    def test_the_machine_flag_reaches_objdump(self):
        with mock.patch.object(asmgen.subprocess, "run", return_value=mock.Mock(stdout="")) as run:
            asmgen.disassemble("img", 0, 0, 4, mach="mips:10000")
        cmd = run.call_args.args[0]
        self.assertEqual(cmd[cmd.index("-m") + 1], "mips:10000")


class N64Tests(unittest.TestCase):
    def test_n64_names_and_labels_that_are_not_binary_literals(self):
        rows = [(0x100, 0x1100000A, "beq\ta4,zero,0x1fc00128")] + [(0x104 + 4 * i, 0, "sll\tzero,zero,0x0") for i in range(9)] + \
               [(0x128, 0x012D600B, "movn\tt0,a5,t1")]
        out = "\n".join(asmgen.render(rows, [0x100, 0x200], "demo", 0x100, n64=True))
        self.assertIn('"beq $a4, $zero, 2f"', out)
        self.assertIn('"2:"', out)
        self.assertIn('"movn $t0, $a5, $t1"', out)
        self.assertNotIn('"1:"', out)


if __name__ == "__main__":
    unittest.main()
