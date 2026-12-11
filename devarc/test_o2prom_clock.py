"""The PROM-carried layer times its disk waits with a Count rate it measured, not one pinned to the emulator's clock.

devarc is a no_std binary with no host test harness, so this reads the source; the arithmetic is tested in arcfw's o2cpu.
"""
import pathlib
import unittest

PROM = (pathlib.Path(__file__).resolve().parent / "src/o2prom.rs").read_text()


class CountRateTests(unittest.TestCase):
    def test_no_rate_is_a_literal(self):
        self.assertNotIn("97_500_000", PROM)
        self.assertNotIn("COUNT_HZ:", PROM)

    def test_the_rate_is_measured_before_the_first_millis_call(self):
        self.assertLess(PROM.index("plat.count_hz = measure_count_hz();"), PROM.index("fw::set_hooks"))

    def test_millis_divides_by_the_measured_rate(self):
        self.assertIn("self.ticks / (u64::from(self.count_hz) / 1000)", PROM)

    def test_a_timer_that_does_not_run_falls_back_to_the_nominal_rate(self):
        self.assertIn("o2cpu::count_hz(counts, ticks).unwrap_or(o2cpu::NOMINAL_COUNT_HZ)", PROM)


if __name__ == "__main__":
    unittest.main()
