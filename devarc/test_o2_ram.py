"""Both O2 front-ends size RAM from CRIME's bank controls and give NT what is above the low aliases.

devarc is a no_std binary with no host test harness, so this reads the source; the sizing rule itself is
tested in crates/arcfw (crimeram).
"""
import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCES = {n: (ROOT / "devarc/src" / n).read_text() for n in ("o2.rs", "o2prom.rs")}


class RamTests(unittest.TestCase):
    def test_the_size_comes_from_the_bank_controls(self):
        for name, src in SOURCES.items():
            self.assertIn("crimeram::total_bytes(", src, name)
            self.assertNotIn("ram_pages: RAM_BYTES", src, name)

    def test_ram_above_the_low_aliases_is_described_as_the_extra_block(self):
        for name, src in SOURCES.items():
            self.assertIn("extra: (ram.extra_first, ram.extra_pages)", src, name)
            self.assertNotIn("extra: (0, 0)", src, name)

    def test_the_stage_tests_each_bank_before_it_counts_it(self):
        self.assertIn("present_banks(bank_answers)", SOURCES["o2.rs"])


if __name__ == "__main__":
    unittest.main()
