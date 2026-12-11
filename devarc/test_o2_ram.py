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

    def test_the_stage_probes_every_bank_and_packs_them_as_the_prom_does(self):
        src = SOURCES["o2.rs"]
        self.assertIn("*b = probe_bank(n)", src)
        self.assertIn("crimeram::layout(&banks)", src)
        self.assertNotIn("present_banks", src)
        self.assertNotIn("controls_for", src)

    def test_a_bank_0_that_reads_back_nothing_halts_instead_of_running_on(self):
        src = SOURCES["o2.rs"]
        self.assertRegex(src, r"let Some\(controls\) = crimeram::layout\(&banks\) else \{[^}]*loop \{\}")

    def test_the_stages_own_data_sits_below_the_first_128_mib_not_at_a_fixed_address(self):
        src = SOURCES["o2.rs"]
        self.assertNotIn("RAM_BYTES", src)
        self.assertIn("crimeram::stage_bytes(plat.ram_bytes)", src)
        self.assertIn("gbe::Frames::below(ram_top)", src)
        self.assertNotIn("RAM_BYTES", (ROOT / "devarc/src/gbe.rs").read_text())


if __name__ == "__main__":
    unittest.main()
