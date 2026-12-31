"""Run: python3 -m unittest test_frame_tables (from this directory).

A table built with `st64!` must not be read with `rd64`: the byte orders differ, and a restart on the little-endian
PROM faulted on it."""
import re
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parent.parent / "src" / "boot.rs"


class FrameTables(unittest.TestCase):
    def test_no_table_built_in_the_cpus_order_is_read_in_sgis(self):
        text = SRC.read_text()
        built = set(re.findall(r"st64!\((F_\w+) \+ \d+,", text))
        self.assertLessEqual({"F_TBL_LEVEL", "F_TBL_STOP"}, built)
        self.assertEqual(sorted(t for t in built if re.search(rf"\brd64\(fr!\({t}\)", text)), [])


if __name__ == "__main__":
    unittest.main()
