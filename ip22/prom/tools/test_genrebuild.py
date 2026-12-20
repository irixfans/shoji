"""Run: python3 -m unittest test_genrebuild (from this directory). Hand-made rows stand in for objdump's output: nothing here is SGI's."""
import os
import tempfile
import unittest
from unittest import mock

import genrebuild

LIST = """# a header
0x00000 0x10 fn_00000
0x00010 0x8 data_00010
0x00018 0x8 fn_00018
"""
ROWS = [
    (0x00, 0x27BDFFE0, "addiu\tsp,sp,-32"),
    (0x04, 0x0C000006, "jal\t0xbfc00018"),
    (0x08, 0, "sll\tzero,zero,0x0"),
    (0x0C, 0x03E00008, "jr\tra"),
    (0x10, 0x74657374, "0x74657374"),
    (0x14, 0x74657374, "0x74657374"),
    (0x18, 0x03E00008, "jr\tra"),
    (0x1C, 0, "sll\tzero,zero,0x0"),
]


class Generate(unittest.TestCase):
    def setUp(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write(LIST)
        self.addCleanup(os.unlink, f.name)
        self.path = f.name

    def text(self, rows=ROWS):
        with mock.patch.object(genrebuild.asmgen, "disassemble", return_value=rows) as dis:
            out = genrebuild.generate("image.bin", self.path)
        dis.assert_called_once_with("image.bin", genrebuild.BASE, 0, 0x20)
        return out

    def test_each_function_is_an_item_at_its_own_offset(self):
        out = self.text()
        self.assertIn('export_name = "rb_fn_00000"', out)
        self.assertIn('link_section = ".text.fn_00018"', out)
        self.assertIn('"jal fn_00018"', out)

    def test_inline_data_is_left_in_the_image(self):
        self.assertNotIn("fn_00010", self.text().replace('"jal fn_00018"', ""))
        self.assertNotIn("0x74657374", self.text())

    def test_a_function_that_rust_rebuilds_is_not_written_again(self):
        with mock.patch.object(genrebuild.asmgen, "disassemble", return_value=ROWS):
            out = genrebuild.generate("image.bin", self.path, skip={0x18})
        self.assertIn('export_name = "rb_fn_00000"', out)
        self.assertNotIn('export_name = "rb_fn_00018"', out)

    def test_the_rust_modules_beside_the_output_name_what_to_skip(self):
        with tempfile.TemporaryDirectory() as d:
            for name, body in (("pk_reve_a.rs", '#[unsafe(export_name = "rb_fn_0c320")]\nwrapper!("rb_fn_00018", ".text.fn_00018", f, "fn_1", "nop");'),
                               ("pk_reve.rs", '#[unsafe(export_name = "rb_fn_00000")]'), ("pk_a.rs", '#[unsafe(export_name = "rb_fn_00044")]')):
                with open(os.path.join(d, name), "w") as f:
                    f.write(body)
            self.assertEqual(genrebuild.rebuilt(d), {0xC320, 0x18})

    def test_a_short_disassembly_is_refused(self):
        with self.assertRaises(ValueError):
            self.text(ROWS[:3] + ROWS[4:])


if __name__ == "__main__":
    unittest.main()
