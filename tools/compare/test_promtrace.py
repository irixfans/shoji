"""Run: python3 -m unittest test_promtrace (from this directory)."""
import unittest

import promtrace as p


def io(d, pa, v, w=4, va=None, **extra):
    return {"k": "io", "d": d, "pa": pa, "va": va or pa, "v": v, "w": w, "n": 1, **extra}


def reqs(recs):
    return list(p.requests(recs))


class Requests(unittest.TestCase):
    def test_reads_compare_by_register_not_by_value(self):
        a, b = reqs([io("r", "0x10", "0x1")]), reqs([io("r", "0x10", "0x2")])
        self.assertTrue(p.same(a[0], b[0]))
        self.assertNotEqual(a[0].read, b[0].read)

    def test_writes_compare_by_value_and_width(self):
        a = reqs([io("w", "0x20", "0x3")])[0]
        self.assertFalse(p.same(a, reqs([io("w", "0x20", "0x4")])[0]))
        self.assertFalse(p.same(a, reqs([io("w", "0x20", "0x3", w=8)])[0]))

    def test_the_cache_attribute_is_part_of_the_request(self):
        a = reqs([io("w", "0x20", "0x3", va="0xa0000020")])[0]
        self.assertFalse(p.same(a, reqs([io("w", "0x20", "0x3", va="0x80000020")])[0]))

    def test_pc_count_and_device_are_not_compared(self):
        a = reqs([io("w", "0x20", "0x3", pc="0x1", n=1, ic=5, dev="x")])[0]
        b = reqs([io("w", "0x20", "0x3", pc="0x9", n=7, ic=99)])[0]
        self.assertTrue(p.same(a, b))

    def test_cp0_cache_and_sync_compare_exactly(self):
        cp0 = {"k": "cp0", "op": "mtc0", "reg": 12, "sel": 0, "v": "0x24000000"}
        self.assertTrue(p.same(*[reqs([cp0])[0]] * 2))
        self.assertFalse(p.same(reqs([cp0])[0], reqs([dict(cp0, v="0x1")])[0]))
        self.assertFalse(p.same(reqs([{"k": "cache", "op": 9, "va": "0x80000000"}])[0],
                                reqs([{"k": "cache", "op": 9, "va": "0x80000001"}])[0]))

    def test_stack_traffic_is_not_a_request(self):
        self.assertEqual(reqs([io("w", "0xff8", "0x1", dev="r10k-staged-lines")]), [])


class TimeRegisters(unittest.TestCase):
    def poll(self, first, last, rep):
        return io("r", "0x14000038", hex(first), w=8, rep=rep, last=hex(last))

    def test_a_time_register_read_compares_as_a_read(self):
        a, b = reqs([io("r", "0x14000038", "0x10", w=8)])[0], reqs([io("r", "0x14000038", "0x99", w=8)])[0]
        self.assertTrue(p.same(a, b))

    def test_a_wait_passes_when_ours_lasts_as_long_less_one_interval(self):
        stock = reqs([self.poll(100, 200, 11)])[0]          # elapsed 100, 10 per read
        self.assertTrue(p.same(stock, reqs([self.poll(0, 90, 10)])[0]))
        self.assertTrue(p.same(stock, reqs([self.poll(0, 400, 50)])[0]))
        self.assertFalse(p.same(stock, reqs([self.poll(0, 89, 10)])[0]))


class Stores(unittest.TestCase):
    def test_a_run_with_constant_strides_folds(self):
        stores = [(8, 0xFF8 - 8 * i, 0x100 + 8 * i) for i in range(5)]
        self.assertEqual(list(p.fold_stores(stores)), [(8, 0xFF8, -8, 5, 0x100, 8)])

    def test_two_stores_do_not_fold(self):
        stores = [(4, 0x10, 1), (4, 0x14, 2)]
        self.assertEqual(len(list(p.fold_stores(stores))), 2)

    def test_width_change_ends_a_run(self):
        stores = [(4, 0, 0), (4, 4, 0), (4, 8, 0), (8, 16, 0)]
        self.assertEqual([r[3] for r in p.fold_stores(stores)], [3, 1])

    def test_stores_stop_at_the_first_block_outside_the_loader(self):
        recs = [{"k": "ram", "d": "w", "w": 4, "pa": "0x10", "v": "0x1"},
                {"k": "tb", "va": "0xffffffffbfc04400"},
                {"k": "ram", "d": "w", "w": 4, "pa": "0x14", "v": "0x2"}]
        self.assertEqual(list(p.ram_stores(iter(recs))), [(4, 0x10, 0x1)])

    def test_staged_lines_count_as_ram(self):
        recs = [io("w", "0xff8", "0x1", dev="r10k-staged-lines"), io("r", "0xff8", "0x1", dev="r10k-staged-lines")]
        self.assertEqual(list(p.ram_stores(iter(recs))), [(4, 0xFF8, 1)])

    def test_the_divergence_list_excludes_contained_runs_only(self):
        allow = [(0xF00, 0x1000)]
        self.assertTrue(p.in_allowed((4, 0xFF0, 0, 1, 1, 0), allow))
        self.assertFalse(p.in_allowed((8, 0xFF8, -8, 511, 1, 8), allow))


class Console(unittest.TestCase):
    def test_bytes_written_to_the_transmit_register_in_order(self):
        recs = [io("w", "0x1f390007", hex(c), w=1) for c in b"ok"] + [io("w", "0x1f390008", "0x1", w=1)]
        self.assertEqual(p.console(recs), b"ok")


if __name__ == "__main__":
    unittest.main()
