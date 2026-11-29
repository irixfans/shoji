"""genpk's operand and label rules, on hand-written rows (no objdump)."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(__file__))
import genpk  # noqa: E402


class GenpkTest(unittest.TestCase):
    def test_register_names_are_the_n64_ones(self):
        self.assertEqual(genpk.operands("ld", "$8,16($29)"), "$a4, 16($sp)")
        self.assertEqual(genpk.operands("or", "$12,$13,$0"), "$t0, $t1, $zero")

    def test_coprocessor_registers_stay_numbers(self):
        self.assertEqual(genpk.operands("mfc0", "$4,c0_sr"), "$a0, $12")
        self.assertEqual(genpk.operands("cfc1", "$4,$31"), "$a0, $31")

    def test_branch_labels_and_calls(self):
        rows = [(0x100, 0x10000002, "beq $0,$0,0x1fc00108"), (0x104, 0, "sll $0,$0,0"), (0x108, 0x0C000000, "jal 0x1fc04980")]
        out = "\n".join(genpk.render(genpk.parse(rows), [0x100, 0x4980], "f", 0x100, "/// doc"))
        self.assertIn('"beq $zero, $zero, 1f",', out)
        self.assertIn('"1:",', out)
        self.assertIn('"jal fn_04980",', out)

    def test_li_alias_becomes_the_real_instruction(self):
        parsed = genpk.parse([(0, 0x3407D000, "li $7,0xd000")])
        self.assertEqual(parsed[0][3:5], ("ori", "$a3, $zero, 0xd000"))


if __name__ == "__main__":
    unittest.main()
