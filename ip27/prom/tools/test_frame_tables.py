"""Run: python3 -m unittest test_frame_tables (from this directory).

A table built with `st64!` must not be read with `rd64`: the byte orders differ, and a restart on the little-endian
PROM faulted on it."""
import re
import unittest
from pathlib import Path

SRCS = Path(__file__).resolve().parent.parent / "src"
SRC = SRCS / "boot.rs"


def body(path, name):
    text = path.read_text()
    start = text.index(f"extern \"C\" fn {name}(")
    return text[start:text.index("\n}\n", start)]


class FrameTables(unittest.TestCase):
    def test_no_table_built_in_the_cpus_order_is_read_in_sgis(self):
        text = SRC.read_text()
        built = set(re.findall(r"st64!\((F_\w+) \+ \d+,", text))
        self.assertLessEqual({"F_TBL_LEVEL", "F_TBL_STOP"}, built)
        self.assertEqual(sorted(t for t in built if re.search(rf"\brd64\(fr!\({t}\)", text)), [])

    def test_callees_get_the_buffer_and_not_the_bottom_of_the_stack(self):
        """The little-endian build keeps spill slots below the buffer, so only the buffer's own pointer finds it."""
        for path, name in (("partition.rs", "set_xbox_nasid_variable"), ("klconfig.rs", "build_node_board"), ("router.rs", "assign_meta_ports")):
            with self.subTest(name):
                self.assertNotRegex(body(SRCS / path, name), r"\$sp\b|sp_at!|spx!\((?!fp, )")


if __name__ == "__main__":
    unittest.main()
