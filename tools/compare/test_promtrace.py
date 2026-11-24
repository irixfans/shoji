"""Run: python3 -m unittest test_promtrace (from this directory)."""
import argparse
import json
import os
import tempfile
import unittest
from contextlib import redirect_stdout
from io import StringIO

import promtrace as p


def io(d, pa, v, w=4, va=None, **extra):
    return {"k": "io", "d": d, "pa": pa, "va": va or pa, "v": v, "w": w, "n": 1, **extra}


def reqs(recs):
    return list(p.requests(recs))


class Origin200Waits(unittest.TestCase):
    """The Origin 200's start-up polls the real-time counter and two Hub registers in one loop."""

    def setUp(self):
        p.set_profile("origin200")
        self.addCleanup(lambda: (p.PROFILE.update(group=False, rt=None, slack=0), setattr(p, "TIME_REGS", p.O2_TIME)))

    def loop(self, n, start):
        recs = []
        for i in range(n):
            recs += [io("r", "0x20001a20008", "0x81", w=8), io("r", "0x20001030100", hex(start + i * 12), w=8)]
        return recs

    def test_a_loop_over_the_timed_registers_is_one_wait(self):
        a = reqs(self.loop(5, 100) + [io("w", "0x20", "0x1")])
        b = reqs(self.loop(9, 100) + [io("w", "0x20", "0x1")])
        self.assertEqual(len(a), 2)
        self.assertTrue(p.same(a[0], b[0]))

    def test_a_shorter_wait_than_stock_s_fails(self):
        a = reqs(self.loop(9, 100) + [io("w", "0x20", "0x1")])
        b = reqs(self.loop(3, 100) + [io("w", "0x20", "0x1")])
        self.assertFalse(p.same(a[0], b[0]))

    def test_a_wait_a_few_ticks_short_is_inside_the_slack(self):
        a = reqs(self.loop(9, 100) + [io("w", "0x20", "0x1")])     # 96 ticks from first to last read
        b = reqs(self.loop(8, 100) + [io("w", "0x20", "0x1")])     # 84: 12 short of stock's
        self.assertTrue(p.same(a[0], b[0]))

    def test_a_stored_copy_of_the_counter_compares_as_the_counter(self):
        def run(now):
            recs = [io("r", "0x20001030100", hex(now), w=8),
                    {"k": "ram", "d": "w", "pa": "0x103948", "v": hex(now), "w": 8, "n": 2},
                    {"k": "ram", "d": "w", "pa": "0x103950", "v": "0x1234", "w": 8, "n": 3}]
            return list(p.ram_stores(recs, whole_run=True))
        self.assertEqual(run(0x65e37), run(0x65e44))
        self.assertEqual(run(0x65e37)[1], (8, 0x103950, 0x1234))

    def test_a_stored_code_address_compares_as_the_function_holding_it(self):
        p.FUNCTIONS[:] = [0x0, 0x800, 0x2000]
        self.addCleanup(p.FUNCTIONS.clear)
        def run(v):
            return list(p.ram_stores([{"k": "ram", "d": "w", "pa": "0x103000", "v": hex(v), "w": 8, "n": 1}], whole_run=True))
        base = 0xC00000001FC00000
        self.assertEqual(run(base + 0x2010), run(base + 0x2044))
        self.assertNotEqual(run(base + 0x2010), run(base + 0x1fc0))
        self.assertEqual(run(0x1234), [(8, 0x103000, 0x1234)])

    def test_stores_issued_by_a_listed_function_are_not_compared(self):
        recs = [{"k": "ram", "d": "w", "pa": "0x103000", "v": "0x5", "w": 8, "n": 1, "pc": "0xc00000001fc5ad90"},
                {"k": "ram", "d": "w", "pa": "0x103008", "v": "0x6", "w": 8, "n": 2, "pc": "0xc00000001fc01000"}]
        self.assertEqual(list(p.ram_stores(recs, whole_run=True, skip_pcs=[(0x5ad88, 0x5ae10)])),
                         [(8, 0x103008, 6)])

    def test_a_stored_address_in_the_overflow_tail_compares_as_its_function(self):
        p.FUNCTIONS[:] = [0x0, 0x2000]
        p.OVERFLOW[:] = [(0xdde00, 0xde000, 0x2000)]
        self.addCleanup(p.FUNCTIONS.clear)
        self.addCleanup(p.OVERFLOW.clear)
        base = 0xC00000001FC00000
        self.assertEqual(p.code_token(base + 0xdde40), p.code_token(base + 0x2088))

    def test_a_listed_write_compares_without_its_value(self):
        def run(v):
            rec = io("w", "0x10010000000", v, w=8, pc="0xc00000001fc0a830")
            return list(p.requests(p.mask_values([rec], [(0x10010000000, 0xa6dc, 0xa888)])))
        self.assertTrue(p.same(run("0xf")[0], run("0xf0")[0]))
        other = io("w", "0x10010000000", "0xf", w=8, pc="0xc00000001fc01000")
        self.assertEqual(list(p.mask_values([other], [(0x10010000000, 0xa6dc, 0xa888)]))[0]["v"], "0xf")

    def test_the_console_is_the_iocs_data_register(self):
        recs = [io("w", "0x20008620178", "0x49", w=1), io("w", "0x20008620170", "0x49", w=1)]
        self.assertEqual(p.console(recs), b"I")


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

    def test_unnamed_io_in_a_lowio_range_is_ram_traffic(self):
        low = io("w", "0x1014", "0x3", dev="")
        try:
            p.LOW_IO[:] = [(0, 0x2000)]
            self.assertEqual(reqs([low]), [])
            self.assertEqual(len(reqs([io("w", "0x1014", "0x3", dev="uart")])), 1)
        finally:
            p.LOW_IO[:] = []
        self.assertEqual(len(reqs([low])), 1)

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


class Idle(unittest.TestCase):
    def test_trailing_input_polls_are_dropped_and_earlier_ones_kept(self):
        poll = io("r", "0x1f320018", "0x0")
        recs = [poll, io("w", "0x20", "0x3"), poll, poll, io("r", "0x1f3a0c07", "0x0", w=1)]
        self.assertEqual(list(p.until_idle(recs)), recs[:2])

    def test_a_block_record_among_the_trailing_polls_does_not_end_the_wait(self):
        poll = io("r", "0x1f320018", "0x0")
        recs = [io("w", "0x20", "0x3"), poll, {"k": "tb", "va": "0x81000000", "pa": "0x1000000", "len": 4}, poll]
        self.assertEqual(list(p.until_idle(recs)), recs[:1])

    def test_a_trace_that_never_idles_is_unchanged(self):
        recs = [io("w", "0x20", "0x3"), io("r", "0x30", "0x1")]
        self.assertEqual(list(p.until_idle(recs)), recs)


class DelayedPolls(unittest.TestCase):
    def poll(self, n):
        out = [io("r", "0x50", "0x1")]
        for _ in range(n):
            out += [io("w", "0x14000038", "0x0"), io("r", "0x14000038", "0x5", rep=3, last="0x9"), io("r", "0x50", "0x1")]
        return list(p.fold_polls(reqs(out + [io("w", "0x60", "0x2")])))

    def test_a_poll_with_delays_is_one_read_whatever_its_length(self):
        a, b = self.poll(2), self.poll(7)
        self.assertEqual([r.key for r in a], [r.key for r in b])
        self.assertEqual(len(a), 2)


class TimeRegisters(unittest.TestCase):
    def test_reads_split_across_plugin_records_are_one_wait(self):
        # The plugin starts a new record at a fixed instruction count, so a
        # wait that straddles it arrives as two; the elapsed time is the sum.
        one = reqs([self.poll(100, 200, 11)])
        two = reqs([self.poll(100, 150, 6), self.poll(150, 200, 6)])
        self.assertEqual(len(two), 1)
        self.assertEqual(two[0].wait[0], one[0].wait[0])
        self.assertTrue(p.same(one[0], two[0]))

    def test_a_request_between_two_waits_keeps_them_apart(self):
        recs = [self.poll(0, 10, 3), io("w", "0x20", "0x1"), self.poll(10, 20, 3)]
        self.assertEqual(len(reqs(recs)), 3)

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

    def test_a_divergence_report_can_print_a_run(self):
        self.assertEqual(p.fmt_run((4, 0x10, 0, 1, 0x7, 0)), "4-byte store 0x10 <- 0x7")
        self.assertIn("3 x 8-byte stores from 0x8", p.fmt_run((8, 8, 8, 3, 0, 0)))

    def test_stores_stop_at_the_firmwares_first_block_when_asked(self):
        recs = [{"k": "ram", "d": "w", "w": 4, "pa": "0x10", "v": "0x1"},
                {"k": "tb", "va": "0xffffffffbfc04400"},
                {"k": "ram", "d": "w", "w": 4, "pa": "0x14", "v": "0x2"},
                {"k": "tb", "va": "0xffffffff81000000"},
                {"k": "ram", "d": "w", "w": 4, "pa": "0x18", "v": "0x3"}]
        self.assertEqual(list(p.ram_stores(iter(recs), until_firmware=True)), [(4, 0x10, 1), (4, 0x14, 2)])

    def test_the_divergence_list_drops_contained_stores_before_folding(self):
        allow = [(0xF00, 0x1000)]
        run = [(8, 0xEF8 + 8 * i, i) for i in range(4)]   # 0xef8 and 0xf00..0xf10, straddling the range
        kept = p.drop_allowed(run, allow)
        self.assertEqual(kept, [(8, 0xEF8, 0)])
        self.assertEqual(p.drop_allowed([(8, 0xFFC, 0)], allow), [(8, 0xFFC, 0)])   # runs past the end: kept


class Executed(unittest.TestCase):
    def test_blocks_are_listed_in_the_loader_range_or_the_windows(self):
        import argparse, contextlib, io as _io, json, tempfile
        recs = [{"schema": "prom-trace-draft/1"}] + [
            {"k": "tb", "va": va, "len": 8, "n": i} for i, va in
            enumerate(["0xffffffffbfc00048", "0xffffffffbfc04448", "0xffffffffa0004000", "0xffffffff81000000"])]
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl") as f:
            f.write("\n".join(json.dumps(r) for r in recs) + "\n")
            f.flush()
            def listed(window):
                out = _io.StringIO()
                with contextlib.redirect_stdout(out):
                    p.cmd_executed(argparse.Namespace(trace=f.name, window=window))
                return [line.split()[0] for line in out.getvalue().splitlines()]
            self.assertEqual(listed([]), ["0xbfc00048"])
            self.assertEqual(listed([["0xbfc04400", "0xbfc09144"], ["0xa0004000", "0xa0006150"]]),
                             ["0xbfc04448", "0xa0004000"])


class Console(unittest.TestCase):
    def test_bytes_written_to_the_transmit_register_in_order(self):
        recs = [io("w", "0x1f390007", hex(c), w=1) for c in b"ok"] + [io("w", "0x1f390008", "0x1", w=1)]
        self.assertEqual(p.console(recs), b"ok")


IRIS_HEADER = {"schema": "prom-trace-draft/0", "emulator": "iris", "version": "test",
               "source": "bus trace", "limit": 1000, "fold": True}
# Iris records carry no virtual address; a folded time-register read has rep and last.
IRIS_RECS = [
    {"k": "cp0", "pc": "0xbfc00010", "op": "mtc0", "reg": 12, "sel": 0, "v": "0x24000000"},
    {"k": "io", "pc": "0xbfc00014", "pa": "0x1f390007", "w": 1, "d": "w", "v": "0x6f"},
    {"k": "io", "pc": "0xbfc00018", "pa": "0x14000038", "w": 8, "d": "r", "v": "0x10", "rep": 3,
     "last": "0x30", "ic2": 30},
]
# The same requests as QEMU's pc-trace writes them: a virtual address on each access.
QEMU_HEADER = {"schema": "prom-trace-draft/1", "source": "pc-trace"}
QEMU_RECS = [
    {"k": "cp0", "pc": "0xbfc00010", "op": "mtc0", "reg": 12, "sel": 0, "v": "0x24000000"},
    {"k": "io", "pc": "0xbfc00014", "pa": "0x1f390007", "va": "0xbf390007", "w": 1, "d": "w", "v": "0x6f"},
    {"k": "io", "pc": "0xbfc00018", "pa": "0x14000038", "va": "0xb4000038", "w": 8, "d": "r", "v": "0x10",
     "rep": 3, "last": "0x30", "ic2": 30},
]


def write_trace(directory, name, header, recs):
    path = os.path.join(directory, name)
    with open(path, "w", encoding="utf-8") as f:
        f.write(json.dumps(header) + "\n")
        for i, r in enumerate(recs, 1):
            f.write(json.dumps({"n": i, "ic": 10 * i, **r}) + "\n")
        f.write(json.dumps({"k": "end", "n": len(recs), "ic": 10 * len(recs)}) + "\n")
    return path


def diff(stock, ours):
    args = argparse.Namespace(stock=stock, ours=ours, to_post1=False, ram=False, allow=None)
    out = StringIO()
    with redirect_stdout(out):
        status = p.cmd_diff(args)
    return status, out.getvalue()


class IrisTraces(unittest.TestCase):
    def test_an_iris_trace_parses_and_unknown_tags_are_refused(self):
        with tempfile.TemporaryDirectory() as d:
            path = write_trace(d, "iris.jsonl", IRIS_HEADER, IRIS_RECS)
            texts = [r.text for r in p.requests(p.raw(path))]
            for tag in p.SCHEMAS:
                write_trace(d, "tag.jsonl", dict(IRIS_HEADER, schema=tag), IRIS_RECS)
                self.assertEqual(len(list(p.raw(os.path.join(d, "tag.jsonl")))), 3)
            write_trace(d, "bad.jsonl", dict(IRIS_HEADER, schema="other/0"), IRIS_RECS)
            with self.assertRaises(SystemExit):
                list(p.raw(os.path.join(d, "bad.jsonl")))
        self.assertEqual(texts, ["cp0 mtc0 12 0 0x24000000", "io w 1 - 0x1f390007 0x6f",
                                 "io r 8 - 0x14000038 time"])

    def test_an_iris_stream_and_a_qemu_stream_of_the_same_requests_agree(self):
        with tempfile.TemporaryDirectory() as d:
            iris = write_trace(d, "iris.jsonl", IRIS_HEADER, IRIS_RECS)
            qemu = write_trace(d, "qemu.jsonl", QEMU_HEADER, QEMU_RECS)
            status, out = diff(qemu, iris)
        self.assertEqual(status, 0)
        self.assertIn("requests: identical, 3", out)

    def test_a_write_that_differs_is_reported_as_the_first_divergence(self):
        changed = [dict(IRIS_RECS[1], v="0x70")] + IRIS_RECS[2:]
        with tempfile.TemporaryDirectory() as d:
            qemu = write_trace(d, "qemu.jsonl", QEMU_HEADER, QEMU_RECS)
            iris = write_trace(d, "iris.jsonl", IRIS_HEADER, [IRIS_RECS[0]] + changed)
            status, out = diff(qemu, iris)
        self.assertEqual(status, 1)
        self.assertIn("requests: first divergence at request 2", out)
        self.assertIn("ours  io w 1 - 0x1f390007 0x70", out)


if __name__ == "__main__":
    unittest.main()


class Skips(unittest.TestCase):
    def rec(self, n, pc, pa="0x20"):
        return {"k": "io", "d": "w", "pa": pa, "va": pa, "v": "0x1", "w": 4, "n": n, "pc": pc}

    def test_skipped_code_and_windows_leave_the_stock_trace(self):
        import tempfile, pathlib
        with tempfile.TemporaryDirectory() as d:
            f = pathlib.Path(d) / "list"
            f.write_text("skip 0x81010000 0x81011000 gbe\nskipn 100 200 a helper's calls\nram 0 1 x\n")
            skips = p.load_skips(f)
        recs = [self.rec(1, "0x81000000"), self.rec(2, "0x81010004"), self.rec(150, "0x81000000"),
                self.rec(201, "0x81000000"), {"k": "tb", "va": "0x81010004", "n": 3}]
        kept = [r["n"] for r in p.drop_skipped(recs, skips)]
        self.assertEqual(kept, [1, 201, 3])

    def test_the_whole_run_includes_stores_after_the_firmware_starts(self):
        recs = [{"k": "tb", "va": "0x81000000", "n": 1},
                {"k": "ram", "d": "w", "pa": "0x100", "v": "0x1", "w": 4, "n": 2}]
        self.assertEqual(list(p.ram_stores(recs, until_firmware=True)), [])
        self.assertEqual(list(p.ram_stores(recs, whole_run=True)), [(4, 0x100, 1)])


class Polls(unittest.TestCase):
    def test_a_poll_of_any_length_is_one_request(self):
        poll = [io("r", "0x40", "0x1"), io("r", "0x40", "0x1"), io("r", "0x40", "0x0")]
        self.assertEqual(len(list(p.fold_polls(reqs(poll)))), 1)
        self.assertEqual(len(list(p.fold_polls(reqs(poll[:1])))), 1)

    def test_a_write_or_another_register_ends_a_poll(self):
        recs = [io("r", "0x40", "0x1"), io("w", "0x44", "0x1"), io("r", "0x40", "0x1"), io("r", "0x48", "0x1")]
        self.assertEqual(len(list(p.fold_polls(reqs(recs)))), 4)
