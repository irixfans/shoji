"""Run: python3 -m unittest test_promtrace (from this directory)."""
import argparse
import json
import os
import re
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
    """The Origin 200's start-up polls a Hub register and the real-time counter in one loop."""

    def setUp(self):
        p.set_profile("origin200")
        self.addCleanup(lambda: (p.PROFILE.update(group=False, passes=False, rt=None, slack=0, free=()), setattr(p, "TIME_REGS", p.O2_TIME)))

    STATUS, UART_STATUS, UART_DATA, NI, TIMER = "0x20001400150", "0x20001a20008", "0x20001a20000", "0x20001600000", "0x20001a000a8"

    def poll(self, values, passes, reg=None, start=100):
        """Passes of one register's read and a counter read. `values` is (value, passes at it) pairs, scaled by `passes`."""
        recs, t = [], start
        for v, n in values:
            for _ in range(n * passes):
                recs += [io("r", reg or self.STATUS, v, w=8), io("r", "0x20001030100", hex(t), w=8)]
                t += 12
        return recs + [io("w", "0x20", "0x1")]

    def folded(self, recs):
        return list(p.fold_polls(reqs(recs)))

    def same(self, stock, ours):
        a, b = self.folded(stock), self.folded(ours)
        return len(a) == len(b) and all(p.same(x, y) for x, y in zip(a, b))

    def test_a_poll_is_one_request_whatever_its_length(self):
        a, b = self.folded(self.poll([("0x81", 1)], 5)), self.folded(self.poll([("0x81", 1)], 40))
        self.assertEqual((len(a), len(b)), (2, 2))
        self.assertTrue(self.same(self.poll([("0x81", 1)], 5), self.poll([("0x81", 1)], 40)))
        self.assertTrue(self.same(self.poll([("0x81", 1)], 40), self.poll([("0x81", 1)], 5)))

    def test_the_link_up_wait_is_covered_without_a_timed_entry_of_its_own(self):
        link = lambda n: self.poll([("0x10020030", 1)], n, reg=self.NI)
        self.assertTrue(self.same(link(5), link(400)))

    def test_every_distinct_value_and_the_value_that_ends_the_poll_must_match(self):
        stock = self.poll([("0x81", 3), ("0x83", 1)], 4)
        self.assertTrue(self.same(stock, self.poll([("0x81", 1), ("0x83", 1)], 9)))
        self.assertFalse(self.same(stock, self.poll([("0x81", 3), ("0x85", 1)], 4)), "ends on another value")
        self.assertFalse(self.same(stock, self.poll([("0x81", 3)], 4)), "fewer distinct values")
        self.assertFalse(self.same(stock, self.poll([("0x81", 3), ("0x82", 1), ("0x83", 1)], 4)), "more distinct values")
        self.assertFalse(self.same(stock, self.poll([("0x83", 1)], 4)), "starts on a later value")

    def test_a_pass_with_two_reads_repeats_as_a_whole(self):
        def poll(n):
            recs = []
            for i in range(n):
                recs += [io("r", self.STATUS, "0x89", w=8), io("r", self.NI, "0x10020030", w=8), io("r", "0x20001030100", hex(100 + i), w=8)]
            return recs + [io("w", "0x20", "0x1")]
        self.assertTrue(self.same(poll(3), poll(300)))

    def test_the_junk_bus_uart_is_one_wait_with_the_counter_whatever_its_codes_and_passes(self):
        def poll(code, n, reads):
            recs = []
            for i in range(n):
                recs += [io("r", self.UART_STATUS, "0x89", w=8), io("r", self.UART_DATA, code, w=8)] * reads
                recs += [io("r", "0x20001030100", hex(100 + i), w=8)]
            return recs + [io("w", "0x20", "0x1")]
        self.assertTrue(self.same(poll("0xe1", 4000, 2), poll("0xe0", 300, 1)))
        self.assertEqual(len(self.folded(poll("0xe1", 40, 2))), 2)
        stock = poll("0xe1", 4, 1)
        self.assertFalse(self.same(stock, [io("r", self.UART_STATUS, "0x89", w=8), io("r", "0x20001030100", "0x100", w=8),
                                          io("w", "0x20", "0x1")]), "a different set of registers")

    def test_a_timer_that_counts_does_not_compare_its_values(self):
        for reg in (self.TIMER,):
            self.assertTrue(self.same(self.poll([("0xe2", 1), ("0xe3", 1)], 4, reg=reg), self.poll([("0xe4", 1)], 9, reg=reg)), reg)
        self.assertFalse(self.same(self.poll([("0xe2", 1)], 4, reg=self.TIMER), self.poll([("0xe2", 1)], 4, reg=self.STATUS)))

    def test_a_read_of_the_flash_is_the_proms_own_bytes_and_does_not_compare(self):
        def copy(word):
            return [io("r", "0x10010000008", word, w=8, dev="sn0.node0.flash.hub"), io("r", "0x20001030100", "0x100", w=8),
                    io("w", "0x20", "0x1")]
        self.assertTrue(self.same(copy("0x3c01"), copy("0x4408")))

    def test_a_folded_run_compares_by_its_first_and_last_value(self):
        def run(first, last, rep, reg="0x20001400150"):
            return [io("r", reg, first, w=8, rep=rep, last=last), io("w", "0x20", "0x1")]
        self.assertTrue(self.same(run("0x0", "0x1", 4), run("0x0", "0x1", 4000)))
        self.assertFalse(self.same(run("0x0", "0x1", 4), run("0x0", "0x3", 4)))
        self.assertFalse(self.same(run("0x0", "0x1", 4), run("0x2", "0x1", 4)))
        self.assertFalse(self.same(run("0x0", "0x1", 4), [io("r", "0x20001400150", "0x1", w=8), io("w", "0x20", "0x1")]))
        self.assertTrue(self.same([io("r", "0x20001400150", "0x1", w=8)], [io("r", "0x20001400150", "0x2", w=8)]), "single reads stay diagnostic")
        self.assertTrue(self.same(run("0x1", "0x4", 4, self.TIMER), run("0x1", "0x9", 8, self.TIMER)), "a counting timer")

    def test_a_run_the_plugin_split_is_one_run(self):
        split = [io("r", self.STATUS, "0x81", w=8, rep=2, last="0x81"), io("r", self.STATUS, "0x81", w=8), io("r", "0x20001030100", "0x100", w=8)]
        self.assertEqual(len(self.folded(split + [io("w", "0x20", "0x1")])), 2)

    def test_a_wait_on_the_counter_alone_still_runs_as_long_as_stock_s(self):
        def counter(n):
            return [io("r", "0x20001030100", hex(100 + i * 12), w=8) for i in range(n)] + [io("w", "0x20", "0x1")]
        self.assertTrue(self.same(counter(9), counter(40)))
        self.assertFalse(self.same(counter(9), counter(3)))
        self.assertTrue(self.same(counter(9), counter(8)), "a few ticks short is inside the slack")

    def test_a_write_ends_a_pass(self):
        recs = [io("r", self.STATUS, "0x1", w=8), io("w", "0x20", "0x1"), io("r", "0x20001030100", "0x100", w=8)]
        self.assertEqual([r.key[1] for r in self.folded(recs)].count("pass"), 0)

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

    def test_a_listed_cp0_read_compares_without_its_value(self):
        def run(v, pc="0xffffffff9fc30a28"):
            rec = {"k": "cp0", "op": "mfc0", "reg": 9, "sel": 0, "v": v, "pc": pc}
            return reqs(p.mask_cp0([rec], [(0x30a28, 0x30a2c)]))[0]
        self.assertTrue(p.same(run("0x8f0ef92"), run("0x8f0ef07")))
        self.assertFalse(p.same(run("0x1", "0xffffffff9fc30a2c"), run("0x2", "0xffffffff9fc30a2c")))

    def test_the_console_is_the_iocs_data_register(self):
        recs = [io("w", "0x20008620178", "0x49", w=1), io("w", "0x20008620170", "0x49", w=1)]
        self.assertEqual(p.console(recs), b"I")


class IndyConsolePolls(unittest.TestCase):
    """The Indy's console wait runs passes (strap read, delay read, status reads) that end on the status register."""
    STRAP, DELAY, STATUS = "0x1fbd9858", "0x1fbd988b", "0x1fbd9833"

    def setUp(self):
        p.set_profile("indy")
        self.addCleanup(lambda: (p.PROFILE.update(group=False, passes=False, rt=None, slack=0, free=(), flash=None, ram=(), pass_end=(), fold=8),
                                 setattr(p, "TIME_REGS", p.O2_TIME)))

    def wait(self, passes, ready=0x2c, reads=3, delay=True):
        recs = []
        for n in range(passes + 1):
            v = ready if n == passes else 0x28
            recs += [io("r", self.STRAP, "0x26")] + ([io("r", self.DELAY, "0x0", w=1)] if delay else [])
            recs += [io("r", self.STATUS, hex(v if i == reads - 1 else 0x28), w=1) for i in range(reads)]
        return list(p.fold_polls(reqs(recs + [io("w", "0x1fbd9837", "0xa", w=1)])))

    def same(self, a, b):
        return len(a) == len(b) and all(p.same(x, y) for x, y in zip(a, b))

    def test_a_wait_is_the_same_whatever_its_pass_count_or_when_the_status_turned_ready(self):
        self.assertTrue(self.same(self.wait(3), self.wait(4)))
        self.assertTrue(self.same(self.wait(30), self.wait(2)))
        self.assertTrue(self.same(self.wait(3), self.wait(3, reads=2)))

    def test_the_value_that_ends_the_wait_and_a_missing_read_are_seen(self):
        self.assertFalse(self.same(self.wait(3), self.wait(3, ready=0x2d)))
        self.assertFalse(self.same(self.wait(3), self.wait(3, delay=False)))

    def test_a_pass_makes_as_many_stores_as_the_loop_does_and_they_fold_to_one_copy(self):
        one = [(4, 0x1000 + 8 * i, 0x40 + 3 * i * i) for i in range(40)]
        self.assertEqual(p.fold_repeats(one * 5, p.PROFILE["fold"]), one)
        self.assertEqual(p.fold_repeats(one * 5), one * 5)


class ByAddress(unittest.TestCase):
    """A little-endian CPU's trace compares with a big-endian one by the bytes at each address."""

    def test_a_wide_value_is_byte_reversed_and_a_byte_is_not(self):
        wide = p.by_address(io("w", "0x20", "0x44332211", w=4))
        self.assertEqual(wide["v"], 0x11223344)
        self.assertEqual(p.by_address(io("w", "0x20", "0xb1", w=1))["v"], "0xb1")
        self.assertEqual(p.by_address(io("r", "0x20", "0xb100000000000000", w=8, last="0x0100000000000000"))["last"], 1)

    def test_the_same_bytes_at_the_same_address_agree(self):
        big = reqs([io("w", "0x14000008", "0xb1", w=8)])[0]
        little = reqs([p.by_address(io("w", "0x14000008", "0xb100000000000000", w=8))])[0]
        self.assertTrue(p.same(big, little))
        self.assertFalse(p.same(big, reqs([io("w", "0x14000008", "0xb100000000000000", w=8)])[0]))

    def test_a_register_move_is_not_reversed(self):
        rec = {"k": "cp0", "op": "mtc0", "reg": 12, "v": "0x34410080"}
        self.assertEqual(p.by_address(dict(rec)), rec)

    def test_a_config_write_takes_the_big_endian_cpus_byte_order_bit(self):
        rec = {"k": "cp0", "op": "mtc0", "reg": 16, "v": "0x6c190603"}
        self.assertEqual(p.by_address(rec)["v"], 0x6c198603)


class Resync(unittest.TestCase):
    """A run that polls one time fewer finds its way back to the other."""

    def run_of(self, values):
        return reqs([io("w", hex(0x100 + v), hex(v)) for v in values])

    def test_a_missing_stretch_is_one_window(self):
        stock = self.run_of(list(range(40)))
        ours = self.run_of(list(range(10)) + list(range(25, 40)))
        self.assertEqual(p.diverge_windows(stock, ours), [(10, 10, 15, 0)])

    def test_runs_that_agree_have_no_window(self):
        stock = self.run_of(list(range(30)))
        self.assertEqual(p.diverge_windows(stock, self.run_of(list(range(30)))), [])

    def test_an_extra_stretch_is_counted_on_our_side(self):
        stock = self.run_of(list(range(10)) + list(range(25, 40)))
        ours = self.run_of(list(range(40)))
        self.assertEqual(p.diverge_windows(stock, ours), [(10, 10, 0, 15)])


def reg_write(pa, v, pc, w=4):
    return {"k": "io", "d": "w", "pa": pa, "va": pa, "v": v, "w": w, "pc": pc}


FLASH_PC = 0xFFFFFFFFBFC00000


def at(off):
    return hex(FLASH_PC + off)


class LittleEndianLines(unittest.TestCase):
    """`lewrite` lines for the Origin's mode word and Config's byte-order bit."""

    def setUp(self):
        self.addCleanup(p.LE_WRITES.clear)

    def lines(self, text):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "list.txt")
            with open(path, "w") as f:
                f.write(text)
            p.LE_WRITES[:] = p.load_lewrite(path)

    def little(self, rec):
        return reqs([p.apply_lewrite(p.by_address(rec))])[0]

    def test_a_declared_config_bit_is_the_one_that_applies(self):
        self.lines("lewrite cp0:16 0x8000 the strap sets the byte order\n")
        rec = {"k": "cp0", "op": "mtc0", "reg": 16, "v": "0x6c190603"}
        self.assertEqual(p.apply_lewrite(p.by_address(rec))["v"], 0x6c198603)

    def test_a_list_that_declares_config_replaces_the_built_in_bit(self):
        self.lines("lewrite cp0:16 0x0 declared, and no bit\n")
        rec = {"k": "cp0", "op": "mtc0", "reg": 16, "v": "0x6c190603"}
        self.assertEqual(p.apply_lewrite(p.by_address(rec))["v"], 0x6c190603)

    def test_another_register_is_not_touched(self):
        self.lines("lewrite cp0:16 0x8000 the strap sets the byte order\n")
        rec = {"k": "cp0", "op": "mtc0", "reg": 12, "v": "0x34410080"}
        self.assertEqual(p.apply_lewrite(p.by_address(rec))["v"], "0x34410080")

    def test_the_mode_word_stored_to_ram_carries_bit_15_of_the_big_endian_word(self):
        self.lines("lewrite ram:0x1800 0x8000 the flash word's byte-order bit is clear in the little-endian build\n")
        stock = {"k": "ram", "d": "w", "pa": "0x1800", "va": "0x1800", "w": 4, "v": "0x5219a785"}
        ours = dict(stock, v="0x85271952")      # the bytes 52 19 27 85, read by a little-endian CPU
        self.assertEqual(p.apply_lewrite(p.by_address(ours))["v"], 0x5219a785)
        # the same bytes with bit 15 still clear elsewhere do not match: only bit 15 is excused
        wrong = dict(stock, v="0x86271952")
        self.assertNotEqual(p.apply_lewrite(p.by_address(wrong))["v"], 0x5219a785)

    def test_a_store_to_another_address_is_not_touched(self):
        self.lines("lewrite ram:0x1800 0x8000 the mode word\n")
        ours = {"k": "ram", "d": "w", "pa": "0x1804", "va": "0x1804", "w": 4, "v": "0x85271952"}
        self.assertEqual(p.apply_lewrite(p.by_address(ours))["v"], 0x52192785)

    def test_an_io_write_line_still_names_a_physical_address(self):
        self.lines("lewrite 0x14000008 0x100 CRIME control bit 8\n")
        rec = io("w", "0x14000008", "0x0", w=4)
        self.assertEqual(p.apply_lewrite(p.by_address(rec))["v"], 0x100)

    def test_a_malformed_line_is_refused(self):
        for bad in ("lewrite cp0:x 0x8000 r\n", "lewrite ram:0x10 r\n", "lewrite\n"):
            with self.subTest(bad=bad), self.assertRaises(SystemExit):
                self.lines(bad)


class LittleEndianWindows(unittest.TestCase):
    """A timing window is declared by the code that issues it and by a bound on its length."""

    def stretch(self, pcs_values, base=0):
        return [reg_write(hex(0x100 + v), hex(v), at(pc)) for v, pc in pcs_values]

    def traces(self, extra_pc=0x1100, extra=15, ours_extra=0, ours_pc=None):
        """Stock has `extra` more requests than ours at positions 10 to 10+extra."""
        stock = [(v, 0x2000 + 4 * v) for v in range(10)]
        stock += [(100 + v, extra_pc + 4 * v) for v in range(extra)]
        stock += [(v, 0x2000 + 4 * v) for v in range(10, 40)]
        ours = [(v, 0x2000 + 4 * v) for v in range(10)]
        ours += [(500 + v, ours_pc or extra_pc) for v in range(ours_extra)]
        ours += [(v, 0x2000 + 4 * v) for v in range(10, 40)]
        return self.stretch(stock), self.stretch(ours)

    def run_diff(self, stock, ours, allow, **extra):
        with tempfile.TemporaryDirectory() as d:
            a = write_trace(d, "a.jsonl", {"schema": "prom-trace-draft/1"}, stock)
            b = write_trace(d, "b.jsonl", {"schema": "prom-trace-draft/1"}, ours)
            lst = os.path.join(d, "list.txt")
            with open(lst, "w") as f:
                f.write(allow)
            args = argparse.Namespace(stock=a, ours=b, allow=lst, to_post1=False, ram=False, resync=False, **extra)
            out = StringIO()
            with redirect_stdout(out):
                status = p.cmd_diff(args)
            return status, out.getvalue()

    def test_a_window_inside_its_bound_passes(self):
        status, out = self.run_diff(*self.traces(), "lewindow 0x1000 0x1200 15 SCSI selection time-out\n")
        self.assertEqual(status, 0, out)
        self.assertIn("1 declared", out)

    def test_one_request_over_the_bound_fails(self):
        status, out = self.run_diff(*self.traces(), "lewindow 0x1000 0x1200 14 SCSI selection time-out\n")
        self.assertEqual(status, 1)
        self.assertIn("longer than its bound", out)

    def test_a_window_from_undeclared_code_fails(self):
        status, out = self.run_diff(*self.traces(extra_pc=0x1800), "lewindow 0x1000 0x1200 15 SCSI selection time-out\n")
        self.assertEqual(status, 1)
        self.assertIn("outside every lewindow", out)

    def test_our_side_of_a_window_is_checked_too(self):
        stock, ours = self.traces(extra=0, ours_extra=15, ours_pc=0x1100)
        self.assertEqual(self.run_diff(stock, ours, "lewindow 0x1000 0x1200 15 ours polls more\n")[0], 0)
        stock, ours = self.traces(extra=0, ours_extra=15, ours_pc=0x1800)
        self.assertEqual(self.run_diff(stock, ours, "lewindow 0x1000 0x1200 15 ours polls more\n")[0], 1)

    def test_a_window_needs_one_line_to_cover_all_its_code_and_its_length(self):
        allow = "lewindow 0x1000 0x1120 15 first half\nlewindow 0x1120 0x1200 15 second half\n"
        self.assertEqual(self.run_diff(*self.traces(), allow)[0], 1)

    def test_a_run_that_never_agrees_again_fails_though_its_code_is_declared(self):
        stock, ours = self.traces()
        ours = ours[:12] + [reg_write("0x999", "0x1", at(0x1100))] * 5
        status, out = self.run_diff(stock, ours, "lewindow 0x1000 0x3000 100000 anything\n")
        self.assertEqual(status, 1)
        self.assertIn("never agree again", out)

    def test_identical_runs_pass_with_a_line_that_is_never_used(self):
        stock, _ = self.traces(extra=0)
        status, out = self.run_diff(stock, stock, "lewindow 0x1000 0x1200 15 unused\n")
        self.assertEqual(status, 0)
        self.assertIn("0 declared", out)

    def test_without_a_line_the_first_divergence_is_reported_as_before(self):
        status, out = self.run_diff(*self.traces(), "")
        self.assertEqual(status, 1)
        self.assertIn("first divergence at request 11", out)

    def test_ours_is_taken_back_through_the_link_map(self):
        # a pc of ours at 0x8004 stands for SGI's 0x1004, inside the declared range
        link = p.LinkMap([(0x8000, 0x8100, 0x1000)])
        lines = [(0x1000, 0x1200, 20, "x")]
        req = p.Req(("w",), "", FLASH_PC + 0x8004, 1, None, None)
        rest = [req] * 30
        self.assertEqual(p.window_check(rest, rest, (0, 0, 0, 1), lines, link)[1], None)
        self.assertIn("outside every lewindow", p.window_check(rest, rest, (0, 0, 0, 1), lines, ())[1])

    def test_a_malformed_line_is_refused(self):
        for bad in ("lewindow 0x1000 0x1200 many why\n", "lewindow 0x1000 0x1200 15\n", "lewindow 0x1200 0x1000 15 why\n",
                    "lewindow 0x1000 0x1200 0 why\n"):
            with self.subTest(bad=bad), tempfile.TemporaryDirectory() as d:
                path = os.path.join(d, "l.txt")
                with open(path, "w") as f:
                    f.write(bad)
                with self.assertRaises(SystemExit):
                    p.load_lewindows(path)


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


class StopBlock(unittest.TestCase):
    def test_a_trace_ends_before_the_first_run_of_the_named_block(self):
        recs = [{"k": "tb", "va": "0x1", "pa": "0x1fc00100", "len": 4}, io("w", "0x20", "0x3"),
                {"k": "tb", "va": "0x2", "pa": "0x1fc420c4", "len": 4}, io("w", "0x21", "0x4")]
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
            f.write(json.dumps({"schema": p.SCHEMAS[0]}) + "\n" + "".join(json.dumps(r) + "\n" for r in recs))
        try:
            p.STOP_BLOCK[:] = [0x1FC420C4]
            self.assertEqual(list(p.raw(f.name)), recs[:2])
        finally:
            p.STOP_BLOCK[:] = []
            os.unlink(f.name)


class PollGroups(unittest.TestCase):
    def grouped(self, recs):
        p.POLL_GROUPS[:] = [(0x1001B000000, 0x1001C000000)]
        try:
            return [r.text for r in p.group_polls(reqs(recs))]
        finally:
            p.POLL_GROUPS[:] = []

    def test_reads_of_a_grouped_range_are_one_request_whatever_their_order_and_number(self):
        a, b = io("r", "0x1001b072190", "0x0", 2), io("r", "0x1001b020100", "0x1")
        first = self.grouped([io("w", "0x20", "0x3"), a, b, a, b, a, io("w", "0x30", "0x4")])
        second = self.grouped([io("w", "0x20", "0x3"), a, b, io("w", "0x30", "0x4")])
        self.assertEqual(first, second)
        self.assertEqual(len(first), 3)

    def test_a_write_between_reads_or_a_read_outside_the_range_ends_the_group(self):
        a = io("r", "0x1001b072190", "0x0", 2)
        self.assertEqual(len(self.grouped([a, io("w", "0x30", "0x4"), a])), 3)
        self.assertEqual(len(self.grouped([a, io("r", "0x1f000024", "0x0"), a])), 3)

    def test_a_different_register_is_a_different_request(self):
        a, b = io("r", "0x1001b072190", "0x0", 2), io("r", "0x1001b020100", "0x1")
        self.assertNotEqual(self.grouped([a]), self.grouped([a, b]))

    def test_the_lists_lines_name_the_ranges(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write("pollgroup 0x1001b000000 0x1001c000000 a status poll\nramabs 0x9000000020f26b58 0x9000000020f26b5c a deadline\n")
        try:
            self.assertEqual(p.load_pollgroups(f.name), [(0x1001B000000, 0x1001C000000)])
            self.assertEqual(p.load_ramabs(f.name), [(0x9000000020F26B58, 0x9000000020F26B5C)])
        finally:
            os.unlink(f.name)

    def test_a_store_from_listed_ram_code_is_not_compared(self):
        recs = [{"k": "ram", "pc": "0x9000000020f26b58", "pa": "0x20ffed30", "w": 8, "d": "w", "v": "0x411590", "n": 1},
                {"k": "ram", "pc": "0x9fc00000", "pa": "0x20ffed38", "w": 2, "d": "w", "v": "0x80", "n": 2}]
        self.assertEqual(list(p.ram_stores(recs, whole_run=True, skip_abs=[(0x9000000020F26B58, 0x9000000020F26B5C)])),
                         [(2, 0x20FFED38, 0x80)])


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


class StreamingFolds(unittest.TestCase):
    """A slice 4 capture has 17 million requests a side; the folds must not hold a trace in memory."""

    def test_delayed_poll_fold_reads_a_few_requests_ahead_not_the_trace(self):
        seen = []

        def source():
            for i in range(10000):
                seen.append(i)
                yield p.Req(("w", 4, i, i, 0, "ok"), "io w", 0, i, None, None)

        out = iter(p.fold_delayed_polls(source()))
        next(out)
        self.assertLessEqual(len(seen), 8)

    def test_delayed_poll_fold_matches_the_list_version_on_mixed_runs(self):
        import itertools
        timer = p.TIMER_PA
        read = p.Req(("r", 4, 0x50, 0x50, "ok"), "r", 0, 1, None, 1)
        wr = p.Req(("w", 4, timer, timer, 0, "ok"), "w", 0, 2, None, None)
        wr2 = p.Req(("w", 4, timer, timer, 9, "ok"), "w2", 0, 3, None, None)
        tr = p.Req(("r", 4, timer, timer, "ok"), "t", 0, 4, None, 5)
        other = p.Req(("w", 4, 0x60, 0x60, 2, "ok"), "o", 0, 5, None, None)

        def listed(rs):
            rs = list(rs)
            out, i = [], 0
            while i < len(rs):
                r = rs[i]
                out.append(r)
                if r.key[0] == "r" and i + 1 < len(rs):
                    write = rs[i + 1].key
                    while (i + 3 < len(rs) and rs[i + 1].key == write and write[0] == "w" and write[3] == timer
                           and rs[i + 2].key[0] == "r" and rs[i + 2].key[3] == timer and rs[i + 3].key == r.key):
                        i += 3
                        out[-1] = rs[i]
                i += 1
            return out
        for n in range(1, 8):
            for seq in itertools.product((read, wr, wr2, tr, other), repeat=n):
                self.assertEqual(list(p.fold_delayed_polls(iter(seq))), listed(seq), [r.text for r in seq])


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


def store_word(op, base, rt=2, imm=16):
    return op << 26 | base << 21 | rt << 16 | imm


class Cut(unittest.TestCase):
    def test_a_trace_ends_at_the_byte_that_completes_the_text(self):
        p.set_profile("origin200")
        self.addCleanup(lambda: (p.PROFILE.update(group=False, passes=False, rt=None, slack=0, free=()), setattr(p, "TIME_REGS", p.O2_TIME)))
        recs = [{"schema": "x"}] + [{"n": i + 1, "ic": 10 * i, "k": "io", "d": "w", "w": 1, "pa": hex(p.UART_TX_PA), "v": hex(c)}
                                    for i, c in enumerate(b"ab\ncd")]
        with tempfile.TemporaryDirectory() as d:
            src, out = os.path.join(d, "t"), os.path.join(d, "o")
            with open(src, "w") as f:
                f.write("".join(json.dumps(r, separators=(",", ":")) + "\n" for r in recs))
            with redirect_stdout(StringIO()):
                self.assertEqual(p.cmd_cut(argparse.Namespace(trace=src, text="b\\nc", out=out)), 0)
                self.assertEqual(p.cmd_cut(argparse.Namespace(trace=src, text="zz", out=out + "2")), 1)
            with open(out) as f:
                lines = f.read().splitlines()
        self.assertEqual(len(lines), 6)
        self.assertIn('"stop":"text"', lines[-1])
        self.assertIn('"n":4', lines[-1])


class CodeWindow(unittest.TestCase):
    """The base I/O PROM runs from RAM at its load address, not from the flash aliases."""
    BASE = 0xC000000011C00000
    UNCACHED = 0xA800000001C00000       # the monitor's first instructions run here, before it maps itself

    def setUp(self):
        saved = (p.CODE_ALIASES, p.CODE_END, p.FLASH_SIZE, list(p.FUNCTIONS))
        self.addCleanup(lambda: (setattr(p, "CODE_ALIASES", saved[0]), setattr(p, "CODE_END", saved[1]),
                                 setattr(p, "FLASH_SIZE", saved[2]), p.FUNCTIONS.__setitem__(slice(None), saved[3])))
        p.set_code_window([self.BASE, self.UNCACHED], 0x80000)
        p.FUNCTIONS[:] = [0x140, 0x2b0]

    def test_a_code_address_in_the_window_is_the_function_holding_it(self):
        self.assertEqual(p.code_token(self.BASE + 0x2c0), p.FN_TOKEN | 0x2b0)
        self.assertEqual(p.code_token(self.UNCACHED + 0x2c0), p.FN_TOKEN | 0x2b0)
        self.assertEqual(p.code_token(self.BASE + 0x80000), self.BASE + 0x80000)

    def test_the_flash_aliases_are_no_longer_code(self):
        self.assertIsNone(p.flash_offset(0xC00000001FC00000))
        self.assertEqual(p.flash_offset(self.BASE + 0x2c0), 0x2c0)


class OwnFrame(unittest.TestCase):
    """A store through sp writes its function's own frame; any other store must still match."""
    BASE = 0xC00000001FC00000
    STACK = 0x103000

    def image(self, *words):
        return b"".join(w.to_bytes(4, "big") for w in words)

    def own(self, words, own=((0, 0x100),), loc=(), stk=(), overflow=()):
        return p.OwnFrame((list(own), list(loc), list(stk)), self.image(*words), overflow)

    def test_each_integer_store_through_sp_is_recognised_and_through_another_register_is_not(self):
        for op in (0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x38, 0x3C, 0x3F):     # sb sh swl sw sdl sdr swr sc scd sd
            self.assertTrue(p.sp_store(store_word(op, 29)), hex(op))
            self.assertFalse(p.sp_store(store_word(op, 30)), hex(op))     # fp is not sp
            self.assertFalse(p.sp_store(store_word(op, 4)), hex(op))

    def test_only_stores_count(self):
        for op in (0x23, 0x37, 0x09, 0x24, 0x39):       # lw ld addiu lbu swc1
            self.assertFalse(p.sp_store(store_word(op, 29)), hex(op))
        self.assertFalse(p.sp_store(0x03A0F825))        # move ra, sp
        self.assertFalse(p.sp_store(store_word(0x3F, 4, rt=29)))     # sp as the value stored

    def test_an_sp_store_inside_a_range_is_dropped_and_counted(self):
        own = self.own([store_word(0x3F, 29), store_word(0x3F, 4)])
        self.assertEqual(own(self.BASE, self.STACK), p.DROP)
        self.assertIsNone(own(self.BASE + 4, self.STACK))
        self.assertEqual(own.counts["ramown"], 1)

    def test_an_sp_store_outside_every_range_is_kept(self):
        own = self.own([store_word(0x3F, 29)] * 2, own=[(4, 8)])
        self.assertIsNone(own(self.BASE, self.STACK))
        self.assertEqual(own(self.BASE + 4, self.STACK), p.DROP)

    def test_the_reset_vector_alias_and_a_pc_outside_the_image_are_handled(self):
        own = self.own([store_word(0x2B, 29)])
        self.assertEqual(own(0xFFFFFFFFBFC00000, self.STACK), p.DROP)
        self.assertIsNone(own(0x81000000, self.STACK))                 # firmware in RAM: not flash code
        self.assertIsNone(own(self.BASE + 0x1000, self.STACK))         # past the image

    def test_a_store_in_the_overflow_tail_counts_as_the_function_it_stands_for(self):
        words = [0, 0, store_word(0x3F, 29), store_word(0x3F, 4)]
        own = self.own(words, own=[(0x100, 0x200)], overflow=[(8, 16, 0x180)])
        self.assertEqual(own(self.BASE + 8, self.STACK), p.DROP)
        self.assertIsNone(own(self.BASE + 12, self.STACK))
        self.assertIsNone(self.own(words, own=[(0x100, 0x200)])(self.BASE + 8, self.STACK))      # stock has no overflow

    def test_ramloc_compares_a_store_into_the_window_by_width_and_value_alone(self):
        own = self.own([store_word(0x3F, 4)] * 2, own=[], loc=[(0, 4, self.STACK, self.STACK + 0x1000)])
        self.assertEqual(own(self.BASE, self.STACK + 8), p.NO_ADDRESS)
        self.assertIsNone(own(self.BASE, 0x2000))                       # the same code, elsewhere in memory
        self.assertIsNone(own(self.BASE + 4, self.STACK + 8))           # other code, same place

    def test_ramstk_drops_a_store_into_the_window(self):
        own = self.own([store_word(0x3F, 4)], own=[], stk=[(0, 4, self.STACK, self.STACK + 0x1000)])
        self.assertEqual(own(self.BASE, self.STACK + 8), p.DROP)
        self.assertEqual(own.counts["ramstk"], 1)

    def test_the_stack_rules_are_read_from_the_divergence_list(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
            f.write("ram 0x10 0x20 x\nramown 0x0 0x78000 every function's own frame\nramfn 1 2 y\n"
                    "ramloc 0x5ae70 0x5af80 0x103000 0x104000 a pointer into a caller's frame\n"
                    "ramstk 0x58438 0x5847c 0x103000 0x104000 a stack address as the value\n")
            f.flush()
            self.assertEqual(p.load_ramown(f.name), ([(0, 0x78000)], [(0x5ae70, 0x5af80, 0x103000, 0x104000)],
                                                     [(0x58438, 0x5847c, 0x103000, 0x104000)]))
            with self.assertRaises(SystemExit):
                p.own_frame(f.name, None)
        self.assertIsNone(p.own_frame(None, None))

    def ram(self, i, pc, v, pa=None):
        return {"k": "ram", "d": "w", "w": 8, "pa": hex(self.STACK + 8 * i if pa is None else pa), "v": hex(v),
                "pc": hex(self.BASE + pc), "n": i}

    def stores(self, own, recs, **kw):
        return list(p.ram_stores(recs, whole_run=True, own=own, **kw))

    def test_a_pointer_store_into_a_frame_is_compared_and_an_sp_store_is_not(self):
        stock = self.own([store_word(0x3F, 29), store_word(0x3F, 4)])      # a local through sp, a callee's through a0
        def run(first, second):
            return self.stores(stock, [self.ram(0, 0, first), self.ram(1, 4, second)])
        self.assertEqual(run(7, 9), [(8, self.STACK + 8, 9)])
        self.assertEqual(run(8, 9), run(7, 9))          # the sp store's value may differ
        self.assertNotEqual(run(7, 10), run(7, 9))      # the pointer store's may not

    def test_a_ramloc_store_moves_with_its_frame_but_not_with_its_value(self):
        own = self.own([store_word(0x3F, 4)], own=[], loc=[(0, 4, self.STACK, self.STACK + 0x1000)])
        self.assertEqual(self.stores(own, [self.ram(0, 0, 5)]), self.stores(own, [self.ram(3, 0, 5)]))
        self.assertNotEqual(self.stores(own, [self.ram(0, 0, 5)]), self.stores(own, [self.ram(0, 0, 6)]))

    def test_a_listed_function_in_the_overflow_tail_is_skipped_and_one_inside_its_range_is_not(self):
        skip = [(0x100, 0x200)]
        recs = [self.ram(0, 0xe0, 1), self.ram(1, 0x10, 2)]      # the overflow code of 0x180, other code at 0x10
        self.assertEqual(self.stores(None, recs, skip_pcs=skip, overflow=[(0xe0, 0xf0, 0x180)]), [(8, self.STACK + 8, 2)])
        recs = [self.ram(0, 0x120, 1)]                           # other function's overflow code sitting inside 0x100..0x200
        self.assertEqual(self.stores(None, recs, skip_pcs=skip, overflow=[(0x120, 0x130, 0x40)]), [(8, self.STACK, 1)])

    def test_the_diff_reports_how_many_stores_each_side_left_out(self):
        with tempfile.TemporaryDirectory() as d:
            image = os.path.join(d, "image.bin")
            with open(image, "wb") as f:
                f.write(self.image(store_word(0x3F, 29), store_word(0x3F, 4)))
            allow = os.path.join(d, "allow.txt")
            with open(allow, "w") as f:
                f.write("ramown 0 0x100 every function's own frame\n")
            def run(first, second):
                args = argparse.Namespace(stock=write_trace(d, "a.jsonl", QEMU_HEADER, [self.ram(0, 0, 7), self.ram(1, 4, 9)]),
                                          ours=write_trace(d, "b.jsonl", QEMU_HEADER, [self.ram(0, 0, first), self.ram(1, 4, second)]),
                                          to_post1=False, ram=True, allow=allow, to_firmware=False, whole_run=True,
                                          ovf_map=None, stock_image=image, ours_image=image)
                out = StringIO()
                with redirect_stdout(out):
                    status = p.cmd_diff(args)
                return status, out.getvalue()
            status, out = run(8, 9)
            self.assertEqual(status, 0)
            self.assertIn("ramown 1 stock and 1 ours stores", out)
            self.assertEqual(run(8, 10)[0], 1)


class FrameClass(unittest.TestCase):
    """The stack-frame class: a function's stores into its own frame are not compared, any other store is."""
    BASE = 0xC00000001FC00000
    DATA, FRAME, CALLER = 0x2000, 0x103000, 0x103100
    PTR_STORE = store_word(0x3F, 4, 5, 0)
    SP_PAST = store_word(0x3F, 29, 5, 40)      # through sp, past a 32-byte frame: the caller's

    def setUp(self):
        p.FUNCTIONS[:] = [0x100, 0x200]
        self.addCleanup(p.FUNCTIONS.clear)

    def image(self, size=32, ra=24):
        words = {0x100: 0x19 << 26 | 29 << 21 | 29 << 16 | -size & 0xFFFF, 0x104: store_word(0x3F, 29, 31, ra),
                 0x108: self.PTR_STORE, 0x10C: self.SP_PAST}
        img = bytearray(0x300)
        for off, w in words.items():
            img[off:off + 4] = w.to_bytes(4, "big")
        return bytes(img)

    def ram(self, pc, pa, v):
        return {"k": "ram", "d": "w", "w": 8, "pa": hex(pa), "v": hex(v), "pc": hex(self.BASE + pc)}

    def diff(self, stock, ours, images=None, allow="ramframe 0 0x300 Rust lays out its own frame\n", ram=True):
        with tempfile.TemporaryDirectory() as d:
            paths = []
            for name, img in zip("ab", images or (self.image(), self.image(48, 40))):
                paths.append(os.path.join(d, name + ".bin"))
                with open(paths[-1], "wb") as f:
                    f.write(img)
            lst = os.path.join(d, "allow.txt")
            with open(lst, "w") as f:
                f.write(allow)
            args = argparse.Namespace(stock=write_trace(d, "a.jsonl", QEMU_HEADER, stock), ours=write_trace(d, "b.jsonl", QEMU_HEADER, ours),
                                      to_post1=False, ram=ram, allow=lst, to_firmware=False, whole_run=True,
                                      ovf_map=None, stock_image=paths[0], ours_image=paths[1])
            out = StringIO()
            with redirect_stdout(out):
                status = p.cmd_diff(args)
            return status, out.getvalue()

    def test_frame_stores_that_differ_in_place_and_value_compare_identical_and_are_counted(self):
        stock = [self.ram(0x104, self.FRAME + 24, 0x1000), self.ram(0x108, self.DATA, 7)]
        ours = [self.ram(0x104, self.FRAME + 40, 0x2000), self.ram(0x108, self.DATA, 7)]
        status, out = self.diff(stock, ours)
        self.assertEqual(status, 0, out)
        self.assertIn("stack-frame class (ram stores): 1 stock and 1 ours stores folded", out)

    def test_a_data_store_outside_the_stack_that_differs_still_diverges(self):
        stock = [self.ram(0x104, self.FRAME + 24, 0x1000), self.ram(0x108, self.DATA, 7)]
        ours = [self.ram(0x104, self.FRAME + 24, 0x1000), self.ram(0x108, self.DATA, 8)]
        self.assertEqual(self.diff(stock, ours)[0], 1)

    def test_a_store_into_the_callers_frame_still_diverges_through_a_pointer_or_through_sp(self):
        same = (self.image(),) * 2
        for pc in (0x108, 0x10C):
            stock = [self.ram(pc, self.CALLER, 7)]
            self.assertEqual(self.diff(stock, [self.ram(pc, self.CALLER, 7)], images=same)[0], 0, hex(pc))
            self.assertEqual(self.diff(stock, [self.ram(pc, self.CALLER, 8)], images=same)[0], 1, hex(pc))

    def test_without_a_ramframe_line_nothing_is_folded(self):
        stock = [self.ram(0x104, self.FRAME + 24, 0x1000)]
        status, out = self.diff(stock, [self.ram(0x104, self.FRAME + 40, 0x2000)], allow="ram 0x10 0x20 x\n")
        self.assertEqual(status, 1)
        self.assertNotIn("stack-frame class", out)

    def test_code_with_no_known_frame_size_compares(self):
        stock, ours = [self.ram(0x104, self.FRAME + 24, 1)], [self.ram(0x104, self.FRAME + 24, 2)]
        self.assertEqual(self.diff(stock, ours, images=(bytes(0x300),) * 2)[0], 1)

    def test_a_function_the_table_misses_gets_the_frame_of_its_own_prologue(self):
        img = bytearray(self.image())
        img[0x140:0x148] = (0x19 << 26 | 29 << 21 | 29 << 16 | -16 & 0xFFFF).to_bytes(4, "big") + self.SP_PAST.to_bytes(4, "big")
        stock, ours = [self.ram(0x144, self.CALLER, 1)], [self.ram(0x144, self.CALLER + 8, 2)]
        self.assertEqual(self.diff(stock, ours, images=(bytes(img),) * 2)[0], 1)      # sd 40(sp) is past 16 bytes
        img[0x144:0x148] = store_word(0x3F, 29, 5, 8).to_bytes(4, "big")
        self.assertEqual(self.diff(stock, ours, images=(bytes(img),) * 2)[0], 0)      # sd 8(sp) is inside them

    def test_the_stack_device_of_the_requests_is_folded_the_same_way(self):
        def req(pc, pa, v):
            return dict(self.ram(pc, pa, v), k="io", va=hex(pa), dev="sn1.node0.cpu0.promdata-filter")
        def run(frame_value, data_value):
            return self.diff([req(0x104, self.FRAME + 24, 1), req(0x108, self.DATA, 7)],
                             [req(0x104, self.FRAME + 40, frame_value), req(0x108, self.DATA, data_value)], ram=False)
        status, out = run(2, 7)
        self.assertEqual(status, 0, out)
        self.assertIn("stack-frame class (requests): 1 stock and 1 ours stores folded", out)
        self.assertEqual(run(2, 8)[0], 1)


class LinkMap(unittest.TestCase):
    """A free link places SGI's functions elsewhere: the map takes our pc back to SGI's function and offset."""
    BASE = 0xC00000001FC00000
    DATA, FRAME = 0x2000, 0x103000
    # SGI's function 0x100 sits at 0x400 in ours, and 0x200 at 0x300
    MAP = ("# SGI offset, our offset, length, labels\nfn_00100 0x400 0x80 entry=0x0 case=0x20\nfn_00200 0x300 0x80\n"
           "fn_00300 0x200 0x80\n")
    PTR_STORE = store_word(0x3F, 4, 5, 0)

    def setUp(self):
        p.FUNCTIONS[:] = [0x100, 0x200, 0x300]
        self.addCleanup(p.FUNCTIONS.clear)

    def image(self, at, size, ra, words=None):
        img = bytearray(0x600)
        for off, w in {at: 0x19 << 26 | 29 << 21 | 29 << 16 | -size & 0xFFFF, at + 4: store_word(0x3F, 29, 31, ra),
                       at + 8: self.PTR_STORE, **(words or {})}.items():
            img[off:off + 4] = w.to_bytes(4, "big")
        return bytes(img)

    def ram(self, pc, pa, v):
        return {"k": "ram", "d": "w", "w": 8, "pa": hex(pa), "v": hex(v), "pc": hex(self.BASE + pc)}

    def diff(self, stock, ours, allow, link=True, ours_frame=48, ovf=False, map_text=None, words=None):
        with tempfile.TemporaryDirectory() as d:
            files = {}
            for name, text in (("a.bin", self.image(0x100, 32, 24)), ("b.bin", self.image(0x400, ours_frame, 40, words)),
                               ("map.txt", map_text or self.MAP), ("allow.txt", allow)):
                files[name] = os.path.join(d, name)
                with open(files[name], "wb" if isinstance(text, bytes) else "w") as f:
                    f.write(text)
            args = argparse.Namespace(stock=write_trace(d, "a.jsonl", QEMU_HEADER, stock), ours=write_trace(d, "b.jsonl", QEMU_HEADER, ours),
                                      to_post1=False, ram=True, allow=files["allow.txt"], to_firmware=False, whole_run=True,
                                      ovf_map="x" if ovf else None, link_map=files["map.txt"] if link else None,
                                      stock_image=files["a.bin"], ours_image=files["b.bin"])
            out = StringIO()
            with redirect_stdout(out):
                status = p.cmd_diff(args)
            return status, out.getvalue()

    def test_the_map_lists_our_sections_with_their_sgi_offsets(self):
        m = p.parse_link_map(self.MAP)
        self.assertEqual(list(m), [(0x200, 0x280, 0x300), (0x300, 0x380, 0x200), (0x400, 0x480, 0x100)])
        self.assertEqual((m.named(0x300), m.named(0x37c), m.named(0x424)), (0x200, 0x27c, 0x124))
        self.assertEqual((m.named(0x1ff), m.named(0x380), m.named(0x1000)), (0x1ff, 0x380, 0x1000))   # unplaced: as is
        self.assertEqual((m.start(0x424), m.start(0x500)), (0x400, None))

    def test_a_map_with_overlapping_sections_or_a_bad_line_is_refused(self):
        for text in ("fn_00100 0x400 0x80\nfn_00200 0x440 0x80\n", "fn_00100 0x400 0\n", "fn_00100 0x400\n",
                     "0x100 0x400 0x80\n", "fn_00100 0x400 0x80\nfn_00100 0x500 0x80\n"):
            with self.assertRaises(SystemExit, msg=text):
                p.parse_link_map(text)

    def test_stores_by_our_function_keep_sgis_offsets_in_every_range_rule(self):
        own = p.OwnFrame(([(0x100, 0x200)], [(0x100, 0x200, self.FRAME, self.FRAME + 0x100)], []), self.image(0x400, 48, 40),
                         p.parse_link_map(self.MAP))
        self.assertEqual(own(self.BASE + 0x404, self.FRAME), p.DROP)                 # sd ra,40(sp) in 0x100's range
        self.assertEqual(own(self.BASE + 0x408, self.FRAME + 8), p.NO_ADDRESS)       # a pointer store: ramloc
        self.assertIsNone(own(self.BASE + 0x304, self.FRAME))                        # 0x200's code, outside 0x100..0x200
        self.assertEqual(p.named_offset(0x424, p.parse_link_map(self.MAP)), 0x124)

    def test_the_frame_size_is_read_at_our_address_and_the_range_is_sgis(self):
        stock = [self.ram(0x104, self.FRAME + 24, 0x1000), self.ram(0x108, self.DATA, 7)]
        ours = [self.ram(0x404, self.FRAME + 40, 0x2000), self.ram(0x408, self.DATA, 7)]
        allow = "ramframe 0x100 0x200 Rust lays out its own frame\n"
        status, out = self.diff(stock, ours, allow)
        self.assertEqual(status, 0, out)
        self.assertIn("stack-frame class (ram stores): 1 stock and 1 ours stores folded", out)
        self.assertEqual(self.diff(stock, ours, allow, link=False)[0], 1)            # unmapped, our pc is nobody's frame
        self.assertEqual(self.diff(stock, ours, allow, ours_frame=32)[0], 1)         # our prologue takes 32: 40(sp) is the caller's

    def test_a_stored_code_address_of_the_right_function_compares_equal(self):
        stock = [self.ram(0x108, self.DATA, self.BASE + 0x210)]            # SGI's 0x200 plus 0x10
        allow = "ramcode 0x100 0x200 a jump buffer holds code addresses\n"
        right = [self.ram(0x408, self.DATA, self.BASE + 0x31c)]            # ours: 0x200 now at 0x300, another offset in it
        status, out = self.diff(stock, right, allow)
        self.assertEqual(status, 0, out)

    def test_a_stored_address_of_a_neighbouring_function_diverges(self):
        stock = [self.ram(0x108, self.DATA, self.BASE + 0x210)]
        allow = "ramcode 0x100 0x200 a jump buffer holds code addresses\n"
        self.assertEqual(self.diff(stock, [self.ram(0x408, self.DATA, self.BASE + 0x410)], allow)[0], 1)    # 0x100's code
        self.assertEqual(self.diff(stock, [self.ram(0x408, self.DATA, self.BASE + 0x210)], allow)[0], 1)    # SGI's value, left unrelocated

    def test_a_code_address_stored_by_code_no_ramcode_line_names_diverges(self):
        stock = [self.ram(0x108, self.DATA, self.BASE + 0x210)]
        ours = [self.ram(0x408, self.DATA, self.BASE + 0x31c)]
        self.assertEqual(self.diff(stock, ours, "ramcode 0x200 0x300 elsewhere\n")[0], 1)
        self.assertEqual(self.diff(stock, ours, "ram 0x10 0x20 x\n")[0], 1)

    def test_a_pointer_to_data_that_did_not_move_compares_in_any_code(self):
        stock = [self.ram(0x108, self.DATA, self.BASE + 0x1000)]       # past every section: data stays at SGI's offsets
        self.assertEqual(self.diff(stock, [self.ram(0x408, self.DATA, self.BASE + 0x1000)], "ram 0x10 0x20 x\n")[0], 0)

    def test_other_values_compare_as_before_in_a_ramcode_range(self):
        allow = "ramcode 0x100 0x200 a jump buffer holds code addresses\n"
        self.assertEqual(self.diff([self.ram(0x108, self.DATA, 7)], [self.ram(0x408, self.DATA, 7)], allow)[0], 0)
        self.assertEqual(self.diff([self.ram(0x108, self.DATA, 7)], [self.ram(0x408, self.DATA, 8)], allow)[0], 1)

    def test_the_ramcode_lines_are_read_from_the_divergence_list(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
            f.write("ram 0x10 0x20 x\nramcode 0x100 0x200 a jump buffer\n")
            f.flush()
            self.assertEqual(p.load_ramcode(f.name), [(0x100, 0x200)])

    def test_a_map_needs_the_function_table_and_excludes_the_overflow_list(self):
        p.FUNCTIONS.clear()
        with self.assertRaises(SystemExit):
            self.diff([], [], "ram 0x10 0x20 x\n")
        p.FUNCTIONS[:] = [0x100]
        p.OVERFLOW[:] = [(0xe0, 0xf0, 0x180)]
        self.addCleanup(p.OVERFLOW.clear)
        with self.assertRaises(SystemExit):
            self.diff([], [], "ram 0x10 0x20 x\n", ovf=True)

    def test_the_overflow_list_still_names_the_function_and_not_an_offset(self):
        self.assertEqual(p.named_offset(0xe8, [(0xe0, 0xf0, 0x180)]), 0x180)

    GROWN = "fn_00100 0x400 0x80 span=0x40\nfn_00140 0x300 0x40\nfn_00200 0x200 0x80\n"

    def test_a_pc_past_the_sgi_span_of_a_grown_function_is_still_that_function(self):
        p.FUNCTIONS[:] = [0x100, 0x140, 0x200]
        m = p.parse_link_map(self.GROWN)
        self.assertEqual((m.named(0x400), m.named(0x43c), m.named(0x440), m.named(0x47c)), (0x100, 0x13c, 0x13c, 0x13c))
        stock = [self.ram(0x108, self.DATA, self.BASE + 0x110)]
        allow = "ramcode 0x100 0x140 a jump buffer holds code addresses\n"
        ours = [self.ram(0x408, self.DATA, self.BASE + 0x470)]               # 0x70 into a function SGI had 0x40 long
        status, out = self.diff(stock, ours, allow, map_text=self.GROWN)
        self.assertEqual(status, 0, out)
        self.assertEqual(self.diff(stock, ours, allow, map_text=self.GROWN.replace(" span=0x40", ""))[0], 1)  # read as 0x140's code

    def test_a_pinned_function_past_its_sgi_span_is_still_that_function(self):
        p.FUNCTIONS[:] = [0x100, 0x140, 0x200]
        pinned = self.GROWN.replace("fn_00100 0x400", "fn_00100 0x100")
        self.assertEqual(p.parse_link_map(pinned).named(0x170), 0x13c)
        stock = [self.ram(0x108, self.DATA, self.BASE + 0x110)]
        allow = "ramcode 0x100 0x140 a jump buffer holds code addresses\n"
        self.assertEqual(self.diff(stock, [self.ram(0x108, self.DATA, self.BASE + 0x170)], allow, map_text=pinned)[0], 0)
        self.assertEqual(self.diff(stock, [self.ram(0x108, self.DATA, self.BASE + 0x170)], allow,
                                   map_text=pinned.replace(" span=0x40", ""))[0], 1)

    PIECES = "fn_00100 0x400 0x80 span=0x80\nfn_00100 0x500 0x40 piece\nfn_00200 0x300 0x80\n"

    def test_an_overflow_piece_stands_for_its_function_as_a_whole(self):
        p.FUNCTIONS[:] = [0x100, 0x200, 0x300]
        m = p.parse_link_map(self.PIECES)
        self.assertEqual((m.named(0x404), m.named(0x500), m.named(0x53c)), (0x104, 0x100, 0x100))
        self.assertEqual((m.start(0x520), m.frame_range(0x520), m.frame_range(0x404)), (0x500, (0x400, 0x47c), (0x400, 0x404)))
        stock = [self.ram(0x108, self.DATA, self.BASE + 0x110)]
        allow = "ramcode 0x100 0x200 a jump buffer holds code addresses\n"
        status, out = self.diff(stock, [self.ram(0x408, self.DATA, self.BASE + 0x520)], allow, map_text=self.PIECES)
        self.assertEqual(status, 0, out)                                   # an address in the piece is the function's
        self.assertEqual(self.diff(stock, [self.ram(0x408, self.DATA, self.BASE + 0x320)], allow, map_text=self.PIECES)[0], 1)

    def test_a_store_through_sp_in_a_piece_takes_the_frame_of_the_main_piece(self):
        p.FUNCTIONS[:] = [0x100, 0x200, 0x300]
        stock = [self.ram(0x104, self.FRAME + 24, 0x1000)]
        ours = [self.ram(0x504, self.FRAME + 40, 0x2000)]                  # sd ra,40(sp) in the piece, 48-byte frame at 0x400
        words = {0x504: store_word(0x3F, 29, 31, 40)}
        allow = "ramframe 0x100 0x200 Rust lays out its own frame\n"
        status, out = self.diff(stock, ours, allow, map_text=self.PIECES, words=words)
        self.assertEqual(status, 0, out)
        self.assertIn("stack-frame class (ram stores): 1 stock and 1 ours stores folded", out)

    def test_a_piece_may_come_before_its_function_in_the_file(self):
        m = p.parse_link_map("fn_00100 0x300 0x40 piece\nfn_00100 0x400 0x80 span=0x80\n")
        self.assertEqual((m.named(0x320), m.named(0x404), m.frame_range(0x320)), (0x100, 0x104, (0x400, 0x47c)))

    def test_the_value_rules_by_pc_name_sgi_offsets_for_our_pcs(self):
        link = p.parse_link_map(self.MAP)
        write = {"k": "io", "d": "w", "pa": hex(0x20001000020), "v": "0x5", "pc": hex(self.BASE + 0x40c)}
        cp0 = {"k": "cp0", "op": "mfc0", "reg": 9, "v": "0x7", "pc": hex(self.BASE + 0x40c)}
        run = {"k": "cache", "op": 3, "pc": hex(self.BASE + 0x40c), "h": "x"}
        rules = [(0x20001000020, 0x100, 0x200)]
        self.assertEqual(list(p.mask_values([write], rules, link))[0]["v"], "0x0")            # ours 0x40c is SGI's 0x10c
        self.assertEqual(list(p.mask_values([write], rules))[0]["v"], "0x5")                  # unmapped, 0x40c is nobody's
        self.assertEqual(list(p.mask_cp0([cp0], [(0x100, 0x200)], link))[0]["v"], "0x0")
        self.assertEqual(list(p.mask_cp0([cp0], [(0x100, 0x200)]))[0]["v"], "0x7")
        self.assertTrue(list(p.mask_cache_runs([run], [(0x100, 0x200)], link))[0].get("free"))
        self.assertFalse(list(p.mask_cache_runs([run], [(0x100, 0x200)]))[0].get("free"))

    def test_a_map_without_span_or_piece_reads_as_before(self):
        m = p.parse_link_map("fn_00100 0x400 0x80\n")
        self.assertEqual((m.named(0x47c), m.named(0x480)), (0x17c, 0x480))

    def test_a_bad_span_or_a_piece_without_its_function_is_refused(self):
        for text in ("fn_00100 0x400 0x80 span=0\n", "fn_00100 0x400 0x80 span=zz\n", "fn_00100 0x500 0x40 piece\n",
                     "fn_00100 0x400 0x80\nfn_00100 0x500 0x40 piece span=0x40\n", "fn_00100 0x400 0x80 bogus\n",
                     "fn_00100 0x400 0x80\nfn_00100 0x500 0x80\n"):
            with self.assertRaises(SystemExit, msg=text):
                p.parse_link_map(text)


class LinkMapTools(unittest.TestCase):
    """The IP27 helpers that read a trace or its image take the same address map."""
    MAP = "fn_00100 0x400 0x80\nfn_00200 0x300 0x80\n"
    TOOLS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "ip27", "prom", "tools")

    def tool(self, name):
        import importlib.util
        spec = importlib.util.spec_from_file_location(name, os.path.join(self.TOOLS, name + ".py"))
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        return mod

    def test_precopy_names_the_sgi_function_a_pc_of_ours_runs(self):
        pre = self.tool("precopy")
        def tb(va, pa):
            return json.dumps({"k": "tb", "va": hex(va), "pa": hex(pa)}, separators=(",", ":"))
        with tempfile.TemporaryDirectory() as d:
            trace = os.path.join(d, "t.jsonl")
            with open(trace, "w") as f:      # ours: 0x200's code (at 0x310) from flash, 0x100's (at 0x410) from the copy
                f.write(tb(0xFFFFFFFFBFC00310, 0x1FC00310) + "\n" + tb(0xFFFFFFFFBFC00410, 0x1A00410) + "\n")
            m = os.path.join(d, "map.txt")
            with open(m, "w") as f:
                f.write(self.MAP)
            self.assertEqual(pre.classify([0x100, 0x200], [trace], pre.link_map(m)), ({0x200}, {0x100}))
            self.assertEqual(pre.classify([0x100, 0x200], [trace]), ({0x200}, {0x200}))      # unmapped, both pcs are 0x200's

    def test_copycheck_names_the_sgi_offset_of_a_wrong_byte(self):
        cc = self.tool("copycheck")
        with tempfile.TemporaryDirectory() as d:
            image = bytearray(0xDD740)
            image[0xDD700:0xDD710] = (0x40).to_bytes(8, "big") + bytes(8)      # end and start: a 64-byte copy
            paths = {}
            for name, data in (("image.bin", image), ("flash.raw", image), ("map.txt", b"fn_00100 0x0 0x80\n")):
                paths[name] = os.path.join(d, name)
                with open(paths[name], "wb") as f:
                    f.write(data)
            store = {"k": "ram", "d": "w", "w": 8, "pa": hex(0x1A00000 + 0x30), "v": "0x1"}      # the last byte, 0x37, is wrong
            trace = os.path.join(d, "t.jsonl")
            with open(trace, "w") as f:
                f.write(json.dumps(store, separators=(",", ":")) + "\n")
            def run(*opt):
                out = StringIO()
                with redirect_stdout(out):
                    status = cc.main(["copycheck.py", *opt, trace, paths["image.bin"], paths["flash.raw"]])
                return status, out.getvalue()
            status, out = run("--link-map", paths["map.txt"])
            self.assertEqual(status, 1)
            self.assertIn("first at flash offset 0x37 (SGI's offset 0x137)", out)
            self.assertIn("first at flash offset 0x37 (ram", run()[1])      # without the map, the offset alone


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


class ConsoleMask(unittest.TestCase):
    RULES = [re.compile(r"in\s(\d+)\susec")]
    A = b"Found 3 objects (1 2) in 1234 usec\nOK\n"

    def test_a_masked_pair_differing_only_in_the_digits_is_equal(self):
        b = b"Found 3 objects (1 2) in 999 usec\nOK\n"
        self.assertEqual(p.mask_console(self.A, self.RULES), p.mask_console(b, self.RULES))

    def test_a_changed_word_on_the_masked_line_still_differs(self):
        b = b"Found 3 items (1 2) in 1234 usec\nOK\n"
        self.assertNotEqual(p.mask_console(self.A, self.RULES), p.mask_console(b, self.RULES))

    def test_a_changed_line_elsewhere_still_differs(self):
        b = b"Found 3 objects (1 2) in 999 usec\nFAIL\n"
        self.assertNotEqual(p.mask_console(self.A, self.RULES), p.mask_console(b, self.RULES))

    def test_no_rule_leaves_the_console_alone(self):
        self.assertEqual(p.mask_console(self.A, []), self.A)

    def test_the_directive_is_read_from_a_divergence_list_and_applied_to_the_console(self):
        with tempfile.TemporaryDirectory() as d:
            allow = os.path.join(d, "allow.txt")
            with open(allow, "w", encoding="utf-8") as f:
                f.write("ram 0 1 x\nconmask in\\s(\\d+)\\susec Hub counter ticks\n")
            self.assertEqual(p.load_conmask(allow)[0].pattern, r"in\s(\d+)\susec")
            bad = os.path.join(d, "bad.txt")
            with open(bad, "w", encoding="utf-8") as f:
                f.write("conmask in\\susec no group\n")
            with self.assertRaises(SystemExit):
                p.load_conmask(bad)
            outs = []
            for text in (self.A, b"Found 3 objects (1 2) in 999 usec\nOK\n"):
                rec = [io("w", hex(p.UART_TX_PA), hex(c), w=1) for c in text]
                outs.append(write_trace(d, "con-%d.jsonl" % len(outs), QEMU_HEADER, rec))
            for allow_path, want in ((allow, "identical"), (None, "differs")):
                args = argparse.Namespace(stock=outs[0], ours=outs[1], to_post1=False, ram=False, allow=allow_path)
                out = StringIO()
                with redirect_stdout(out):
                    p.cmd_diff(args)
                console = [line for line in out.getvalue().splitlines() if line.startswith("console:")]
                self.assertTrue(console[0].startswith("console: " + want), console)


IRIS_HEADER ={"schema": "prom-trace-draft/0", "emulator": "iris", "version": "test",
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


class IndyProfile(unittest.TestCase):
    """The Indy and Indigo2 under iris: a trace with no device names, uncached RAM as io records, and the PROM's flash window."""

    def setUp(self):
        saved = (dict(p.PROFILE), p.UART_TX_PA, p.TIME_REGS, p.CODE_END, p.FLASH_SIZE, list(p.STATE_FILES))
        p.set_profile("indy")

        def restore():
            p.PROFILE.clear()
            p.PROFILE.update(saved[0])
            p.UART_TX_PA, p.TIME_REGS, p.CODE_END, p.FLASH_SIZE = saved[1:5]
            p.STATE_FILES[:] = saved[5]
        self.addCleanup(restore)

    def store(self, n, pc, pa, v):
        return {"k": "io", "d": "w", "pa": pa, "v": v, "w": 4, "n": n, "pc": pc}

    def test_the_profile_names_the_console_the_counter_and_the_state_files(self):
        self.assertEqual((p.UART_TX_PA, p.PROFILE["rt"], p.STATE_FILES), (0x1FBD9837, 0x1FA01004, ["nvram.bin", "nveeprom.bin"]))

    def test_unnamed_io_in_the_ram_ranges_is_ram_and_other_io_is_a_request(self):
        self.assertTrue(p.is_ram_io(io("w", "0x87fef2c", "0x1")))
        self.assertTrue(p.is_ram_io(io("w", "0x20000100", "0x1")))
        self.assertFalse(p.is_ram_io(io("w", "0x1fa00004", "0x1")))
        texts = [r.text for r in reqs([io("w", "0x87fef2c", "0x1"), io("w", "0x1fa00004", "0x1")])]
        self.assertEqual(len(texts), 1)
        self.assertTrue(texts[0].endswith("0x1fa00004 0x1"), texts)

    def test_a_read_of_the_proms_own_bytes_is_data_whose_value_is_not_compared(self):
        rec = io("r", "0x1fc4ca78", "0x41", w=1)
        self.assertTrue(p.is_flash_io(rec))
        self.assertFalse(p.is_flash_io(io("r", "0x1fbd9833", "0x4", w=1)))

    def test_a_ramfn_range_drops_a_store_of_iris_ram_and_a_neighbour_stays(self):
        recs = [self.store(1, "0xffffffffbfc31284", "0x87fef3c", "0x47868c6"), self.store(2, "0xffffffffbfc31288", "0x87fef40", "0x5")]
        kept = list(p.ram_stores(recs, whole_run=True, skip_pcs=[(0x31284, 0x31288)]))
        self.assertEqual(kept, [(4, 0x87fef40, 5)])

    def test_stores_a_poll_loop_makes_each_pass_fold_to_one_copy_and_nothing_else_does(self):
        a, b, c = (4, 0x87fed2c, 0x9fc203f4), (4, 0x87fed30, 2), (4, 0x87fee60, 0)
        self.assertEqual(p.fold_repeats([a, b, a, b, a, b, c]), [a, b, c])
        self.assertEqual(p.fold_repeats([a, b, a, b, c]), p.fold_repeats([a, b, c]) and [a, b, c])
        self.assertNotEqual(p.fold_repeats([a, b, c]), p.fold_repeats([a, c, c]))
        self.assertEqual(p.fold_repeats([a, b, (4, 0x87fed2c, 0x9fc20410), b]), [a, b, (4, 0x87fed2c, 0x9fc20410), b])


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

    def test_skipours_drops_requests_from_code_only_our_build_has(self):
        import tempfile, pathlib
        with tempfile.TemporaryDirectory() as d:
            f = pathlib.Path(d) / "list"
            f.write_text("skipours 0x1fc5b200 0x1fc5c000 unpacker\nskip 0x1fc05668 0x1fc056e0 copy\n")
            ours = (p.load_skips_ours(f), [])
            self.assertEqual(p.load_skips(f)[0], [(0x1FC05668, 0x1FC056E0)])
        recs = [self.rec(1, "0xc00000001fc5b210"), self.rec(2, "0xc00000001fc05670"), self.rec(3, "0xc00000001fc5c000")]
        self.assertEqual([r["n"] for r in p.drop_skipped(recs, ours)], [2, 3])

    def test_skipours_also_drops_console_bytes_from_that_code(self):
        uart = hex(p.UART_TX_PA)
        recs = [io("w", uart, hex(ord(c)), w=1, pc=pc) for c, pc in (("a", "0xffffffff81080500"), (".", "0xffffffff81081000"), ("b", "0xffffffff81080500"))]
        self.assertEqual(p.console(recs), b"a.b")
        self.assertEqual(p.console(recs, [(0x81081000, 0x81081100)]), b"ab")

    def test_the_whole_run_includes_stores_after_the_firmware_starts(self):
        recs = [{"k": "tb", "va": "0x81000000", "n": 1},
                {"k": "ram", "d": "w", "pa": "0x100", "v": "0x1", "w": 4, "n": 2}]
        self.assertEqual(list(p.ram_stores(recs, until_firmware=True)), [])
        self.assertEqual(list(p.ram_stores(recs, whole_run=True)), [(4, 0x100, 1)])


class HeapPointers(unittest.TestCase):
    HEAP = ([(0x1073040, 0x10f3040)], {0x1A00103E})

    def wild(self, recs):
        return [r.key for r in p.wild_heap(p.requests(recs), self.HEAP)]

    def test_heap_pointers_compare_equal_wherever_the_heap_put_them(self):
        a = self.wild([io("w", "0x1a001050", "0x1074100"), {"k": "cache", "op": 21, "va": "0xffffffff81074100", "n": 1}])
        b = self.wild([io("w", "0x1a001050", "0x1073f00"), {"k": "cache", "op": 21, "va": "0xffffffff81073f00", "n": 1}])
        self.assertEqual(a, b)

    def test_other_values_and_the_pointer_byte_register_are_still_compared(self):
        self.assertNotEqual(self.wild([io("w", "0x1a001050", "0x20")]), self.wild([io("w", "0x1a001050", "0x21")]))
        self.assertNotEqual(self.wild([io("w", "0x1a001050", "0x1074100")]), self.wild([io("w", "0x1a001050", "0x30")]))
        self.assertEqual(self.wild([io("w", "0x1a00103e", "0x41", w=1)]), self.wild([io("w", "0x1a00103e", "0x3f", w=1)]))
        self.assertNotEqual(self.wild([io("w", "0x1a00103d", "0x41", w=1)]), self.wild([io("w", "0x1a00103d", "0x3f", w=1)]))


class Polls(unittest.TestCase):
    def test_a_poll_of_any_length_is_one_request(self):
        poll = [io("r", "0x40", "0x1"), io("r", "0x40", "0x1"), io("r", "0x40", "0x0")]
        self.assertEqual(len(list(p.fold_polls(reqs(poll)))), 1)
        self.assertEqual(len(list(p.fold_polls(reqs(poll[:1])))), 1)

    def test_a_write_or_another_register_ends_a_poll(self):
        recs = [io("r", "0x40", "0x1"), io("w", "0x44", "0x1"), io("r", "0x40", "0x1"), io("r", "0x48", "0x1")]
        self.assertEqual(len(list(p.fold_polls(reqs(recs)))), 4)


class Origin300Folds(unittest.TestCase):
    """The Origin 300's plugin folds a repeated poll pass into a `rep` record and a run of cache operations into
    one `cache` record; the comparison sees the last pass and the run's length and hash."""

    def setUp(self):
        p.set_profile("origin300")
        self.addCleanup(lambda: (p.PROFILE.update(group=False, passes=False, rt=None, slack=0, free=()),
                                 setattr(p, "TIME_REGS", p.O2_TIME), setattr(p, "CODE_END", 0x78000),
                                 setattr(p, "FLASH_SIZE", 0x100000), setattr(p, "UART_TX_PA", 0x1F390007)))

    def trace(self, records):
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
            f.write(json.dumps({"schema": "prom-trace-draft/1"}) + "\n")
            for n, r in enumerate(records, 1):
                f.write(json.dumps({"n": n, "ic": n, **r}) + "\n")
            f.write(json.dumps({"k": "end", "n": len(records), "ic": 0, "stop": "ic"}) + "\n")
        self.addCleanup(os.unlink, f.name)
        return f.name

    LOCK, RT = "0x20001790010", "0x20001030100"

    def read(self, pa, v):
        return {"k": "io", "d": "r", "pa": pa, "va": pa, "v": v, "w": 8, "pc": "0x1000"}

    def rep(self, passes, last):
        return {"k": "rep", "len": len(last), "rep": passes, "last": last, "ic2": 0}

    def test_a_rep_record_stands_for_its_last_pass(self):
        recs = [self.read(self.LOCK, "0x10000"), self.read(self.RT, "0x10"),
                self.read(self.LOCK, "0x10000"), self.read(self.RT, "0x20"),
                self.rep(900, [self.read(self.LOCK, "0x10000"), self.read(self.RT, "0x9000")]),
                {"k": "io", "d": "w", "pa": "0x20", "va": "0x20", "v": "0x1", "w": 8, "pc": "0x1004"}]
        out = list(p.raw(self.trace(recs)))
        self.assertEqual([r["k"] for r in out], ["io"] * 7)
        self.assertEqual(out[5]["v"], "0x9000")

    def test_a_poll_folded_into_a_rep_record_compares_with_the_same_poll_unfolded_by_its_passes(self):
        def poll(passes):
            recs = []
            for t in range(passes):
                recs += [self.read(self.LOCK, "0x10000"), self.read(self.RT, hex(16 + t))]
            return recs
        end = [{"k": "io", "d": "w", "pa": "0x20", "va": "0x20", "v": "0x1", "w": 8, "pc": "0x1004"}]
        short = poll(3) + end
        long_folded = poll(2) + [self.rep(400, [self.read(self.LOCK, "0x10000"), self.read(self.RT, "0x3000")])] + end
        a = list(p.fold_polls(p.requests(p.raw(self.trace(short)))))
        b = list(p.fold_polls(p.requests(p.raw(self.trace(long_folded)))))
        self.assertEqual(len(a), len(b))
        self.assertTrue(all(p.same(x, y) for x, y in zip(a, b)))

    def test_a_lock_that_reads_another_value_in_the_last_pass_is_a_different_poll(self):
        good = [self.read(self.LOCK, "0x10000"), self.read(self.RT, "0x10"),
                self.read(self.LOCK, "0x10000"), self.read(self.RT, "0x20")]
        bad = good[:2] + [self.read(self.LOCK, "0x0"), self.read(self.RT, "0x20")]
        a = list(p.fold_polls(p.requests(p.raw(self.trace(good)))))
        b = list(p.fold_polls(p.requests(p.raw(self.trace(bad)))))
        self.assertFalse(len(a) == len(b) and all(p.same(x, y) for x, y in zip(a, b)))

    def test_a_cache_run_compares_by_its_length_and_hash(self):
        run = lambda n, h: {"k": "cache", "pc": "0x1000", "op": 11, "va": "0x0", "rep": n, "h": h, "ic2": 0}
        a, b = reqs(p.raw(self.trace([run(100, "0xabc")]))), reqs(p.raw(self.trace([run(100, "0xabc")])))
        c, d = reqs(p.raw(self.trace([run(101, "0xabc")]))), reqs(p.raw(self.trace([run(100, "0xabd")])))
        self.assertTrue(p.same(a[0], b[0]))
        self.assertFalse(p.same(a[0], c[0]))
        self.assertFalse(p.same(a[0], d[0]))

    def test_the_profile_names_the_bedrock_counter_and_the_io_board_uart(self):
        self.assertEqual((p.PROFILE["rt"], p.UART_TX_PA), (0x20001030100, p.IP35_UART_TX_PA))


class OctaneProfile(unittest.TestCase):
    """The Octane times its waits on HEART's counter and writes its console through the IOC3's UART 0."""

    def setUp(self):
        states = list(p.STATE_FILES)
        p.set_profile("octane")
        self.addCleanup(lambda: (p.PROFILE.update(group=False, passes=False, rt=None, slack=0, free=()),
                                 setattr(p, "TIME_REGS", p.O2_TIME), setattr(p, "CODE_END", 0x78000),
                                 setattr(p, "UART_TX_PA", 0x1F390007), p.STATE_FILES.__setitem__(slice(None), states)))

    def test_the_state_files_are_the_flash_and_the_two_nvram_files(self):
        self.assertEqual(p.STATE_FILES, ["node0-flash.raw", "nvram0.raw", "nvram0-clock.raw"])

    def test_the_profile_names_heart_s_counter_and_the_iocs_uart(self):
        self.assertEqual((p.PROFILE["rt"], p.UART_TX_PA, p.CODE_END), (0xFF20000, 0x1F620178, 0x921C0))

    def test_a_poll_of_a_heart_register_is_one_request_whatever_its_length(self):
        def poll(passes):
            recs = []
            for t in range(passes):
                recs += [io("r", "0xff00080", "0x118", w=8), io("r", "0xff20000", hex(100 + 12 * t), w=8)]
            return recs + [io("w", "0xff00000", "0x1", w=8)]
        a, b = (list(p.fold_polls(reqs(poll(n)))) for n in (4, 30))
        self.assertEqual((len(a), len(b)), (2, 2))
        self.assertTrue(all(p.same(x, y) for x, y in zip(a, b)))

    def test_a_poll_of_another_value_is_a_different_poll(self):
        poll = lambda v: [io("r", "0xff00080", v, w=8), io("r", "0xff20000", "0x10", w=8), io("w", "0xff00000", "0x1", w=8)]
        a, b = (list(p.fold_polls(reqs(poll(v)))) for v in ("0x118", "0x119"))
        self.assertFalse(all(p.same(x, y) for x, y in zip(a, b)))


class FreeCacheRuns(unittest.TestCase):
    """Slice 4's cache sweep at flash offsets 0x3720 to 0x372c lasts a host-timed number of passes."""

    ALLOW = "cacherun 0x3720 0x3730 sweep that ends on host timing\n"

    def setUp(self):
        p.set_profile("origin300")
        self.addCleanup(lambda: (p.PROFILE.update(group=False, passes=False, rt=None, slack=0, free=()),
                                 setattr(p, "TIME_REGS", p.O2_TIME), setattr(p, "CODE_END", 0x78000),
                                 setattr(p, "FLASH_SIZE", 0x100000), setattr(p, "UART_TX_PA", 0x1F390007)))

    def trace(self, passes, after=0x1, ic=100, pc="0xffffffffbfc03720", first=0x1):
        recs = [io("w", "0x20", hex(first), 8, pc="0x1000"),
                {"k": "cache", "pc": pc, "op": 11, "va": "0x9000000000000000", "rep": passes, "h": hex(passes * 7)},
                io("w", "0x20", hex(after), 8, pc="0x1004")]
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
            f.write(json.dumps({"schema": "prom-trace-draft/1"}) + "\n")
            for n, r in enumerate(recs, 1):
                f.write(json.dumps({"n": n, "ic": ic * passes + n, **r}) + "\n")
            f.write(json.dumps({"k": "end", "n": len(recs), "ic": 0, "stop": "ic"}) + "\n")
        self.addCleanup(os.unlink, f.name)
        return f.name

    def allow(self, text=None):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write(self.ALLOW if text is None else text)
        self.addCleanup(os.unlink, f.name)
        return f.name

    def diff(self, a, b, allow):
        args = argparse.Namespace(stock=a, ours=b, allow=allow, to_post1=False, ram=False, resync=False)
        out = StringIO()
        with redirect_stdout(out):
            status = p.cmd_diff(args)
        return status, out.getvalue()

    def test_twins_with_different_pass_counts_compare_identical(self):
        status, out = self.diff(self.trace(19677), self.trace(20562, ic=101), self.allow())
        self.assertEqual(status, 0, out)
        self.assertIn("requests: identical, 3", out)

    def test_a_changed_store_after_the_run_is_still_a_divergence(self):
        status, out = self.diff(self.trace(19677), self.trace(20562, after=0x2), self.allow())
        self.assertEqual(status, 1)
        self.assertIn("first divergence at request 3", out)

    def test_a_changed_store_before_the_run_is_still_a_divergence(self):
        status, out = self.diff(self.trace(19677), self.trace(20562, first=0x3), self.allow())
        self.assertEqual(status, 1)
        self.assertIn("first divergence at request 1", out)

    def test_without_the_rule_the_pass_counts_diverge(self):
        status, _ = self.diff(self.trace(19677), self.trace(20562), self.allow(""))
        self.assertEqual(status, 1)

    def test_a_run_outside_the_declared_code_still_compares(self):
        status, _ = self.diff(self.trace(19677, pc="0xffffffffbfc05000"), self.trace(20562, pc="0xffffffffbfc05000"),
                              self.allow())
        self.assertEqual(status, 1)

    def test_the_divergence_list_parses_with_allow(self):
        path = os.path.join(os.path.dirname(__file__), "..", "..", "ip35", "prom", "divergences.d", "s4.txt")
        self.assertEqual(p.load_cacheruns(path), [(0x3720, 0x3730)])
        p.load_allow(path), p.load_ramfn(path), p.load_skips(path)


class CacheCodeOperand(unittest.TestCase):
    """The flush fills the line of its own loop: SGI's at one address, ours at another."""

    ALLOW = "cachecode 0x14 0xffffffffa1000000 0xffffffffa1060000 the flush's own line\n"

    def run_diff(self, stock, ours, allow=ALLOW):
        def trace(op, va):
            rec = {"n": 1, "ic": 1, "k": "cache", "pc": "0xffffffff81006548", "op": op, "va": va}
            with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
                f.write(json.dumps({"schema": "prom-trace-draft/1"}) + "\n" + json.dumps(rec) + "\n")
                f.write(json.dumps({"k": "end", "n": 1, "ic": 1, "stop": "ic"}) + "\n")
            self.addCleanup(os.unlink, f.name)
            return f.name
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write(allow)
        self.addCleanup(os.unlink, f.name)
        args = argparse.Namespace(stock=trace(*stock), ours=trace(*ours), allow=f.name, to_post1=False, ram=False, resync=False)
        with redirect_stdout(StringIO()):
            return p.cmd_diff(args)

    def test_a_fill_of_code_at_another_address_compares_equal(self):
        self.assertEqual(self.run_diff((20, "0xffffffffa1006554"), (20, "0xffffffffa1006944")), 0)

    def test_without_the_rule_the_addresses_diverge(self):
        self.assertEqual(self.run_diff((20, "0xffffffffa1006554"), (20, "0xffffffffa1006944"), ""), 1)

    def test_a_fill_outside_the_code_still_compares_its_address(self):
        self.assertEqual(self.run_diff((20, "0xffffffff80003fe0"), (20, "0xffffffff80003fc0")), 1)

    def test_another_operation_in_the_code_still_compares_its_address(self):
        self.assertEqual(self.run_diff((24, "0xffffffffa1006554"), (24, "0xffffffffa1006944")), 1)


class PerRegister(unittest.TestCase):
    def trace(self, records):
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
            f.write(json.dumps({"schema": "prom-trace-draft/1"}) + "\n")
            for r in records:
                f.write(json.dumps(r) + "\n")
        self.addCleanup(os.unlink, f.name)
        return f.name

    def w(self, pa, v, dev="d"):
        return {"k": "io", "d": "w", "pa": pa, "v": v, "w": 8, "dev": dev}

    def test_two_processors_interleaved_differently_still_agree_per_register(self):
        import perreg
        a = self.trace([self.w("0x10", "0x1"), self.w("0x20", "0x2"), self.w("0x10", "0x3")])
        b = self.trace([self.w("0x20", "0x2"), self.w("0x10", "0x1"), self.w("0x10", "0x3")])
        self.assertEqual(perreg.compare(a, b)[1:2], (2,))
        self.assertEqual(perreg.compare(a, b)[2], [])

    def test_a_different_value_in_one_register_is_reported(self):
        import perreg
        a = self.trace([self.w("0x10", "0x1"), self.w("0x20", "0x2")])
        b = self.trace([self.w("0x10", "0x1"), self.w("0x20", "0x9")])
        self.assertEqual([k[1] for k, _, _ in perreg.compare(a, b)[2]], [0x20])


class ChimeTopUp(unittest.TestCase):
    """The chime's top-up loop makes as many passes as the timer's phase allows; the data it moves does not change."""

    POS, STATUS, TIMER, LO, HI = 0x1F300050, 0x1F300000, 0x14000038, 0x1101000, 0x1102000
    ALLOW = "topup 0x1f300050 0x1f300000 0x14000038 0x1101000 0x1102000 chime top-up\n"

    def loop(self, chunks, flip=None, positions=None):
        """Records of a loop that copies `chunks` bytes a pass (words of a counting pattern, `flip` one changed)."""
        recs, at, total = [io("w", hex(self.POS), "0x0", w=8)], 0, 0
        for i, n in enumerate(chunks):
            recs += [io("w", hex(self.TIMER), "0x0", w=8), io("r", hex(self.TIMER), "0x5", w=8), io("r", hex(self.STATUS), "0x2", w=8)]
            for off in range(0, n, 4):
                word = (total + off) // 4 + (1 if flip == total + off else 0)
                recs.append({"k": "ram", "d": "w", "pa": hex(self.LO + (total + off) % 0x1000), "v": hex(word), "w": 4, "n": 1})
            total += n
            recs.append(io("w", hex(self.POS), hex((positions[i] if positions else total) % 0x1000), w=8))
        return recs + [io("r", "0x1f310008", "0x0", w=8)]

    def diff(self, stock, ours):
        def trace(recs):
            with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
                f.write(json.dumps({"schema": "prom-trace-draft/1"}) + "\n")
                f.writelines(json.dumps(r) + "\n" for r in recs)
            self.addCleanup(os.unlink, f.name)
            return f.name
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write(self.ALLOW)
        self.addCleanup(os.unlink, f.name)
        args = argparse.Namespace(stock=trace(stock), ours=trace(ours), allow=f.name, to_post1=False, ram=False, resync=False)
        out = StringIO()
        with redirect_stdout(out):
            return p.cmd_diff(args), out.getvalue()

    def test_other_pass_counts_and_chunks_move_the_same_data(self):
        status, out = self.diff(self.loop([0xFF0, 0x100, 0x100, 0x800, 0x100]), self.loop([0xFF0, 0xB00]))
        self.assertEqual(status, 0, out)
        self.assertIn("6 position writes", out)

    def test_one_changed_sample_diverges(self):
        self.assertEqual(self.diff(self.loop([0xFF0, 0x100]), self.loop([0xFF0, 0x100], flip=0x200))[0], 1)

    def test_less_data_diverges(self):
        self.assertEqual(self.diff(self.loop([0xFF0, 0x100]), self.loop([0xFF0, 0xF0]))[0], 1)

    def test_a_position_ahead_of_its_data_diverges(self):
        status, out = self.diff(self.loop([0xFF0, 0x100]), self.loop([0xFF0, 0x100], positions=[0xFF0, 0x120]))
        self.assertEqual(status, 1)
        self.assertIn("not 0x", out)

    def test_a_request_inside_the_loop_ends_it_and_compares(self):
        extra = io("w", "0x1f340000", "0x1", w=8)
        stock, ours = self.loop([0xFF0, 0x10]), self.loop([0xFF0, 0x10])
        self.assertEqual(self.diff(stock, ours[:-1] + [extra] + ours[-1:])[0], 1)

    def test_a_loop_with_no_ring_store_is_refused(self):
        with self.assertRaises(SystemExit):
            self.diff(self.loop([]), self.loop([]))
