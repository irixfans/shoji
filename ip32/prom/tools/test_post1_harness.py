"""The post1 harness against the stock image, and against QEMU's trace of it.

    SHOJI_STOCK_PROM=FLASH [SHOJI_POST1_TRACE=TRACE.jsonl] [SHOJI_POST1_BUILD=DIR] \\
        python3 -m unittest test_post1_harness

FLASH is the stock 4.18 image as a 512 KiB flash part (tools/pack/pack.py builds one from an unpack
of it). TRACE is a QEMU prom-trace of that image with `dev`, `dev ram` and `dev tb` on, which
makes the cold-boot self-check run. DIR holds post1.bin from toolchain/build.sh, which is held to
the answers recorded from the stock segment (post1/tests/harness-fixtures.json). Needs unicorn (sgi-retools' toolchain container has it);
each test skips without what it needs.
"""
import json
import os
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[2] / "tools" / "pack"))
FIXTURES = HERE.parent / "post1" / "tests" / "harness-fixtures.json"

try:
    import post1_harness as H
    import post1_scenarios as S
except ImportError as e:      # unicorn missing
    H = None
    WHY = str(e)

POST1_IN_FLASH = (0x4400, 0x9200)


def patch(flash, word, new):
    """`flash` with the first instruction word `word` inside post1 replaced by `new`."""
    pat = word.to_bytes(4, "big")
    at = flash.index(pat, POST1_IN_FLASH[0], POST1_IN_FLASH[1])
    return flash[:at] + new.to_bytes(4, "big") + flash[at + 4:]


@unittest.skipIf(H is None, "needs unicorn")
class Harness(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        path = os.environ.get("SHOJI_STOCK_PROM")
        if not path:
            raise unittest.SkipTest("needs SHOJI_STOCK_PROM (the stock 4.18 flash image)")
        cls.flash = pathlib.Path(path).read_bytes()
        if len(cls.flash) != H.FLASH_SIZE:
            raise unittest.SkipTest("SHOJI_STOCK_PROM is not a 512 KiB flash part")
        cls.cold, cls.cold_out = S.run_one(cls.flash, "cold")

    def test_cold_boot_reaches_the_firmware(self):
        self.assertEqual((self.cold_out["end"], self.cold_out["a0"], self.cold_out["a1"]), ("firmware", 0, 1))
        self.assertEqual(self.cold_out["pc"], H.FIRMWARE)

    def test_stock_against_stock_is_identical(self):
        for name in ("cold", "bank0-absent"):
            a, oa = S.run_one(self.flash, name)
            b, ob = S.run_one(self.flash, name)
            ok, lines = H.compare(a, b)
            self.assertTrue(ok, lines)
            self.assertEqual(S.outcome_diff(oa, ob), [])

    def test_changed_first_page_pattern_is_a_ram_store_difference(self):
        mutated = patch(self.flash, 0x3C0B5A5A, 0x3C0B5A5B)     # lui t3,0x5a5a -> 0x5a5b
        log, out = S.run_one(mutated, "cold")
        ok, lines = H.compare(self.cold, log, label=("stock", "mutated"))
        self.assertFalse(ok)
        self.assertTrue(any(l.startswith("requests: identical") for l in lines), lines)
        self.assertTrue(any(l.startswith("ram stores: first difference") for l in lines), lines)
        # the page is the loader's stack page: an allow list for it hides the difference
        ok, _ = H.compare(self.cold, log, ([(0, 0x1010)], []))
        self.assertTrue(ok)

    def test_changed_bank_control_is_a_request_difference(self):
        mutated = patch(self.flash, 0x37230100, 0x37230200)     # ori v1,t9,0x100 -> 0x200
        log, out = S.run_one(mutated, "cold")
        ok, lines = H.compare(self.cold, log, label=("stock", "mutated"))
        self.assertFalse(ok)
        self.assertTrue(any(l.startswith("requests: first difference") for l in lines), lines)

    def test_a_defective_firmware_segment_returns_to_the_caller(self):
        log, out = S.run_one(self.flash, "fw-type-not-3")
        self.assertEqual((out["end"], out["v0"]), ("return", 1))

    def test_a_bad_first_page_blinks_the_lamps(self):
        log, out = S.run_one(self.flash, "page-neighbour")
        self.assertEqual((out["end"], out["lamps"][:4]), ("lamps", [0x30, 0, 0x30, 0]))

    def test_cold_boot_matches_the_qemu_trace(self):
        trace = os.environ.get("SHOJI_POST1_TRACE")
        if not trace:
            self.skipTest("needs SHOJI_POST1_TRACE (a QEMU prom-trace of the stock image)")
        ok, lines = H.compare(self.cold, H.qemu_norm(trace), label=("unicorn", "qemu"))
        self.assertTrue(ok, lines)


@unittest.skipIf(H is None, "needs unicorn")
class Rebuild(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        stock, build = os.environ.get("SHOJI_STOCK_PROM"), os.environ.get("SHOJI_POST1_BUILD")
        if not (stock and build):
            raise unittest.SkipTest("needs SHOJI_STOCK_PROM and SHOJI_POST1_BUILD")
        import pack
        flash = pathlib.Path(stock).read_bytes()
        seg = pack.fix_sums((pathlib.Path(build) / "post1.bin").read_bytes())
        cls.ours = flash[:POST1_IN_FLASH[0]] + seg + flash[POST1_IN_FLASH[0] + len(seg):]
        cls.want = json.loads(FIXTURES.read_text())

    def test_every_scenario_matches_the_recorded_stock_answer(self):
        for name in S.SCENARIOS:
            with self.subTest(name):
                log, out = S.run_one(self.ours, name)
                got = json.loads(json.dumps(S.summary(log, out)))
                want = self.want[name]
                for k in ("requests", "ram", "outcome"):
                    self.assertEqual(got[k], want[k], k)


if __name__ == "__main__":
    unittest.main()
