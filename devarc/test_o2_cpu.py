"""The O2 stage gives the HAL the entry state it assumes: Config.K0 = 3, an initialised TLB and empty caches.

devarc is a no_std binary with no host test harness, so this reads the source; the operation sequences are
tested in crates/arcfw (o2cpu).
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
O2 = (ROOT / "devarc/src/o2.rs").read_text()


class CpuTests(unittest.TestCase):
    def test_the_reset_vector_sets_k0_before_any_ram_is_used(self):
        start = O2[O2.index('"_start:"'):O2.index('"2: j fw_main"')]
        k0 = re.search(r'mfc0 \$8, \$16.*?ori \$8, \$8, 7.*?xori \$8, \$8, 4.*?mtc0 \$8, \$16', start, re.S)
        self.assertTrue(k0, "K0 := 3 is read-modify-write of Config with ori 7, xori 4")
        self.assertLess(k0.start(), start.index("sw $zero"), "before the bss clear")

    def test_the_caches_are_initialised_before_banks_are_probed_or_ram_is_used(self):
        boot = O2[O2.index("fn boot() -> !"):]
        self.assertLess(boot.index("init_cpu()"), boot.index("load_ramtext()"))
        self.assertLess(boot.index("init_cpu()"), boot.index("probe_bank(n)"))

    def test_an_unsupported_cpu_halts_with_its_prid(self):
        boot = O2[O2.index("fn boot() -> !"):]
        self.assertRegex(boot, r"(?s)if let Err\(why\) = cpu \{.*?PRId.*?loop \{\}")

    def test_flush_all_caches_runs_the_prom_sequence_and_not_just_the_scsi_quiesce(self):
        flush = O2[O2.index("fn flush_caches(&mut self)"):]
        flush = flush[:flush.index("fn rtc")]
        self.assertIn("o2cpu::flush_ops(", flush)
        self.assertIn("a.quiesce()", flush)

    def test_every_cache_operation_the_sequences_issue_has_an_instruction(self):
        ops = (ROOT / "crates/arcfw/src/o2cpu.rs").read_text()
        issued = set(re.findall(r"pub const (INDEX_\w+): u8", ops))
        arms = set(re.findall(r"^\s+(INDEX_\w+) => go!\(", O2, re.M))
        self.assertEqual(issued, arms)

    def test_the_run_only_has_zero_initialised_ram(self):
        # a niche in an Option would put the static in .data, which the linker script refuses
        self.assertNotIn("Global<Option<o2cpu::Geometry>>", O2)


if __name__ == "__main__":
    unittest.main()
