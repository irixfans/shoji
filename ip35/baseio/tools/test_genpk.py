"""genpk's operand and label rules on hand-written rows (no objdump), and that src/ holds every function of functions.txt."""
import os
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(__file__))
import genpk  # noqa: E402

CRATE = Path(__file__).resolve().parent.parent


class GenpkTest(unittest.TestCase):
    def test_register_names_are_the_n64_ones(self):
        self.assertEqual(genpk.operands("ld", "$8,16($29)"), "$a4, 16($sp)")
        self.assertEqual(genpk.operands("mfc0", "$4,c0_sr"), "$a0, $12")
        self.assertEqual(genpk.operands("cfc1", "$2,c1_fcsr"), "$v0, $31")
        self.assertEqual(genpk.operands("cfc1", "$2,c1_fir"), "$v0, $0")

    def test_branch_labels_skip_binary_looking_numbers_and_calls_name_the_function(self):
        rows = [(0x140, 0x10000002, "beq $0,$0,0x13000148"), (0x144, 0, "sll $0,$0,0"), (0x148, 0x0C000000, "jal 0x13000200")]
        out = "\n".join(genpk.render(genpk.parse(rows), [0x140, 0x200], "f", 0x140, 12))
        self.assertIn('"beq $zero, $zero, 2f",', out)
        self.assertNotIn('"1:",', out)
        self.assertIn('"2:",', out)
        self.assertIn('"jal fn_00200",', out)

    def test_a_target_inside_another_function_is_that_function_plus_the_distance(self):
        out = "\n".join(genpk.render(genpk.parse([(0x140, 0x08000000, "j 0x13000210")]), [0x140, 0x200], "f", 0x140, 4))
        self.assertIn('"j fn_00200 + 16",', out)

    def test_words_the_assembler_cannot_be_trusted_with_stay_words(self):
        parsed = genpk.parse([(0x140, 0x46000000, "add.s $f0,$f0,$f0"), (0x144, 0x08fffffe, "j 0x1ffffff8"), (0x148, 0x44040000, "mfc1 $4,$f0")])
        self.assertEqual([p[2] for p in parsed], ["word", "word", "op"])

    def test_every_function_is_in_the_sources_once(self):
        listed = [int(l.split()[0], 16) for l in (CRATE / "functions.txt").read_text().splitlines() if l.strip() and not l.startswith("#")]
        found = []
        for p in sorted((CRATE / "src").glob("pk_*.rs")):
            found += [int(m, 16) for m in re.findall(r'link_section = "\.text\.fn_([0-9a-f]+)"', p.read_text())]
        self.assertEqual(sorted(found), sorted(listed))
        self.assertEqual(len(listed), 3110)

    def test_every_module_is_declared(self):
        lib = (CRATE / "src" / "lib.rs").read_text()
        for p in (CRATE / "src").glob("pk_*.rs"):
            self.assertIn("pub mod %s;" % p.stem, lib)


if __name__ == "__main__":
    unittest.main()
