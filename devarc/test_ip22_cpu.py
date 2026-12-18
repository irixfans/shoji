"""The Indy and Indigo2 stage names its processor from PRId and times its delays by the Count rate it measured.

devarc is a no_std binary with no host test harness, so this reads the source; the PRId table and the rate
arithmetic are tested in ip22/hal (cpuid).
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
STAGE = (ROOT / "devarc/src/ip22.rs").read_text()


class CpuNameTests(unittest.TestCase):
    def test_the_tree_names_the_processor_and_fpu_from_prid_not_one_blanket_label(self):
        tree = STAGE[STAGE.index("fn build_tree"):]
        self.assertIn("cpuid::names(prid())", tree)
        self.assertNotIn('"MIPS-R4400', STAGE)
        self.assertNotIn('"MIPS-R5000', STAGE)

    def test_an_unknown_part_halts_with_its_prid_and_is_not_given_a_name(self):
        boot = STAGE[STAGE.index("fn boot() -> !"):]
        self.assertRegex(boot, r"(?s)let Some\(cpu\) = cpuid::names\(prid\(\)\) else \{.*?PRId.*?loop \{\}")


class CountRateTests(unittest.TestCase):
    def test_no_delay_assumes_a_count_rate(self):
        self.assertNotRegex(STAGE, r"const COUNT_HZ")
        self.assertNotRegex(STAGE, r"\b75_000_000\b|\b300_000_000\b")

    def test_the_rate_is_measured_against_counter_2_before_the_first_delay(self):
        boot = STAGE[STAGE.index("fn boot() -> !"):]
        self.assertLess(boot.index("measure_count_hz()"), boot.index("ctl(port).init()"))
        self.assertLess(boot.index("measure_count_hz()"), boot.index("scsi("))

    def test_the_measurement_does_not_wait_on_a_count_derived_window(self):
        m = STAGE[STAGE.index("fn measure_count_hz"):]
        m = m[:m.index("\n}\n")]
        self.assertNotRegex(m, r"(?<![_a-z])count_hz\(\)")
        self.assertRegex(m, r"cpuid::rate_hz\(")


if __name__ == "__main__":
    unittest.main()
