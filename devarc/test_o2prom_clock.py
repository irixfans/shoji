"""The PROM-carried layer takes its Count rate from the PROM's private vector 12, not from a rate of its own.

devarc is a no_std binary with no host test harness, so this reads the source; the vector's arithmetic is tested in arcfw's o2cpu.
"""
import pathlib
import unittest

PROM = (pathlib.Path(__file__).resolve().parent / "src/o2prom.rs").read_text()
STAGE = (pathlib.Path(__file__).resolve().parent / "src/o2.rs").read_text()


class CountRateTests(unittest.TestCase):
    def test_no_rate_is_a_literal_or_a_fallback(self):
        self.assertNotIn("97_500_000", PROM)
        self.assertNotIn("COUNT_HZ:", PROM)
        self.assertNotIn("NOMINAL_COUNT_HZ", PROM)
        self.assertNotIn("CRIME_TIMER", PROM)

    def test_the_rate_is_read_from_the_proms_vector_before_the_first_millis_call(self):
        self.assertIn("o2cpu::prom_count_hz_now()", PROM)
        self.assertLess(PROM.index("plat.count_hz = hz;"), PROM.index("fw::set_hooks"))

    def test_the_layer_reads_the_proms_block_in_the_proms_byte_order(self):
        self.assertNotIn("firmware_count_hz_now", PROM)

    def test_the_layer_publishes_the_rate_before_its_vector_replaces_the_proms(self):
        self.assertLess(PROM.index("fw::set_count_hz(hz)"), PROM.index("fw::install(1,"))

    def test_a_prom_that_reports_no_clock_is_declined_with_a_message(self):
        self.assertIn("the PROM reports no CPU clock", PROM)

    def test_millis_divides_by_the_measured_rate(self):
        self.assertIn("self.ticks / (u64::from(self.count_hz) / 1000)", PROM)

    def test_the_stand_alone_stage_publishes_its_rate_before_install(self):
        self.assertLess(STAGE.index("fw::set_count_hz(COUNT_HZ)"), STAGE.index("fw::install(1,"))


if __name__ == "__main__":
    unittest.main()
