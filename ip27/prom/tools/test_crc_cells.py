"""Run: python3 -m unittest test_crc_cells (from this directory).

`onewire_crc16_step` keeps the running CRC in a halfword it reads and writes through `rd16`/`wr16`, which is SGI's order, so a caller
that tests the result with a plain volatile load sees it byte-reversed on the little-endian build: every NIC read then failed its CRC
check and the bridge's part text came back as "data not available", so the console was never found. The callers must read the cell with
`rd16`."""
import re
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parent.parent / "src" / "nic.rs"
PLAIN = re.compile(r"\brv\(crc16\)")


class CrcCells(unittest.TestCase):
    def test_no_caller_reads_the_crc_cell_in_the_cpus_order(self):
        lines = [(n + 1, l.strip()) for n, l in enumerate(SRC.read_text().splitlines()) if PLAIN.search(l)]
        self.assertEqual(lines, [])

    def test_both_page_readers_test_the_cell_through_rd16(self):
        text = SRC.read_text()
        self.assertEqual(len(re.findall(r"rd16\(crc16 as u64\) (?:==|!=) 0xb001", text)), 2)


if __name__ == "__main__":
    unittest.main()
