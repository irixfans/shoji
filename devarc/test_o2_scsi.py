"""Both O2 front-ends leave the AIC-7880s as the stock PROM does (memory base, I/O base unassigned).

devarc is a no_std binary with no host test harness, so this reads the source; the register values are
tested in crates/arcfw (o2scsi).
"""
import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCES = {n: (ROOT / "devarc/src" / n).read_text() for n in ("o2.rs", "o2prom.rs")}


class ScsiTests(unittest.TestCase):
    def test_both_stages_run_the_proms_scan_and_chip_set_up(self):
        for name, src in SOURCES.items():
            self.assertIn("o2scsi::assign(", src, name)

    def test_no_stage_hands_out_the_io_ports_0x1000_and_0x1100(self):
        for name, src in SOURCES.items():
            self.assertNotIn("0x1000 + 0x100", src, name)
            self.assertNotIn("PCI_IO", src, name)

    def test_the_polled_driver_reaches_the_part_through_its_memory_base(self):
        self.assertIn("Aic::new(o2scsi::register_base(bar)", SOURCES["o2.rs"])

    def test_the_polled_driver_swaps_the_byte_lane_of_every_register_access(self):
        aic = (ROOT / "devarc/src/aic.rs").read_text()
        self.assertEqual(aic.count("o2scsi::register_address(self.io, reg)"), 2)
        self.assertNotIn("self.io + reg", aic)


if __name__ == "__main__":
    unittest.main()
