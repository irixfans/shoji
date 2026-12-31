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

    def test_the_routers_table_accessors_read_sgis_order(self):
        """leasm.py leaves an `asm!` with placeholder operands alone unless it asks for the swap; the tables are in SGI's order."""
        text = (SRCS / "router.rs").read_text()
        for name in ("lws", "lwu", "sw"):
            with self.subTest(name):
                at = text.index(f"unsafe fn {name}(")
                self.assertIn('"# leasm: swap"', text[at:text.index("\n}\n", at)])

    def test_board_tables_are_read_in_sgis_order(self):
        """The board and topology records are in SGI's order: a plain halfword, word or doubleword load reads them reversed."""
        plain = re.compile(r"read_volatile\(\(?(?:rec|addr)\b[^;]*as \*const i16\) as|\{ \*\(a as \*const u(?:16|32|64)\) \}")
        for path in ("klconfig.rs", "unknown.rs"):
            with self.subTest(path):
                self.assertEqual([line.strip() for line in (SRCS / path).read_text().splitlines() if plain.search(line) and "cell" not in line], [])

    def test_the_board_finders_pointers_are_read_back_as_stored(self):
        """find_node_board_entry and its kin store the pointers in the CPU's order."""
        self.assertNotRegex(body(SRCS / "router.rs", "connect_hub_port"), r"[rw][dr]64\(sp")
        self.assertNotIn("m64(board", (SRCS / "unknown.rs").read_text())


if __name__ == "__main__":
    unittest.main()
