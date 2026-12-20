"""Harness self-tests on hand-encoded code (no SGI bytes), then the scenarios against the user's payload.

    python3 -m unittest test_harness        (in the toolchain image, which has unicorn)

The payload tests skip without IP27PROM_PAYLOAD (promkit's segments/ip27prom.bin) and IP27PROM_ELF (the rebuild's
ip27prom.elf, from ip27/prom/build.sh; IP27PROM_LAYOUT=sgi if it is from --layout sgi).
"""
import os
import struct
import sys
import tempfile
import types
import unittest
import unittest.mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
try:
    import harness as H
except ImportError:            # no unicorn outside the toolchain image
    H = None

FUNCTIONS = os.path.join(HERE, "..", "..", "ip27", "prom", "functions.txt")
HW, DEV = 0x9200000001600108, 0x9200000001600110


def i_(op, rs, rt, imm):
    return op << 26 | rs << 21 | rt << 16 | imm & 0xFFFF


def r_(rs, rt, rd, fn, sh=0):
    return rs << 21 | rt << 16 | rd << 11 | sh << 6 | fn


def li(rt, v):
    return i_(0x0D, 0, rt, v)                     # ori rt, zero, v


def lui(rt, v):
    return i_(0x0F, 0, rt, v)


JR_RA = r_(31, 0, 0, 8)
NOP = 0
SW, LW, SD, LD, SB, LL, SC, LB = [(lambda op: lambda b, rt, o: i_(op, b, rt, o))(op) for op in (0x2B, 0x23, 0x3F, 0x37, 0x28, 0x30, 0x38, 0x20)]
DSLL32 = lambda rd, rt, sh: r_(0, rt, rd, 0x3C, sh)
OR = lambda rd, rs, rt: r_(rs, rt, rd, 0x25)
ADDU = lambda rd, rs, rt: r_(rs, rt, rd, 0x21)
DADDIU = lambda rt, rs, v: i_(0x19, rs, rt, v)
BEQ = lambda rs, rt, off: i_(4, rs, rt, off)
BNEL = lambda rs, rt, off: i_(0x15, rs, rt, off)
JAL = lambda off: 3 << 26 | ((H.KSEG1 + off) & 0x0FFFFFFF) >> 2
MFC0 = lambda rt, rd, sel=0: 0x40000000 | rt << 16 | rd << 11 | sel
MTC0 = lambda rt, rd, sel=0: 0x40800000 | rt << 16 | rd << 11 | sel
CACHE = lambda op, base, off: i_(0x2F, base, op, off)
SYNC = 0x0F
MOVZ = lambda rd, rs, rt: r_(rs, rt, rd, 0x0A)


def image(*funcs):
    """A flash image with each (offset, [words]) placed."""
    img = bytearray(0x1000)
    for off, words in funcs:
        img[off:off + 4 * len(words)] = struct.pack(">%dI" % len(words), *words)
    return bytes(img)


def hw_base(rt, tmp=1):
    """rt = 0x9200000001600108 (a Hub register address, written the way the PROM builds one)."""
    return [lui(rt, 0x9200), DSLL32(rt, rt, 0), lui(tmp, 0x160), i_(0x0D, tmp, tmp, 0x108), OR(rt, rt, tmp)]


@unittest.skipIf(H is None, "needs unicorn")
class KnownDivergences(unittest.TestCase):
    def test_a_listed_scenario_that_diverges_is_known_and_does_not_fail(self):
        self.assertEqual(H.known_outcome("diverge", "a.b", {"a.b"}), ("known", False))

    def test_a_listed_scenario_that_now_passes_fails_so_the_list_shrinks(self):
        self.assertEqual(H.known_outcome("pass", "a.b", {"a.b"}), ("FIXED", True))

    def test_an_unlisted_divergence_fails(self):
        self.assertEqual(H.known_outcome("diverge", "c.d", {"a.b"}), ("DIVERGE", True))
        self.assertEqual(H.known_outcome("pass", "c.d", {"a.b"}), ("pass", False))

    def test_the_list_file_drops_comments_and_blank_lines(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
            f.write("# why\na.b  # note\n\nc.d\n")
            f.flush()
            self.assertEqual(H.read_known(f.name), {"a.b", "c.d"})


class WorkerTests(unittest.TestCase):
    """Scenarios and mutations run over worker processes and come out as they do one after the other."""

    class Fake:
        """A session whose check and mutations answer from the scenario's name, as the real ones do from its run."""

        fresh = {}
        load_stock = keep_stock = lambda *a: None
        uid = lambda self, scn: scn.name

        def check(self, scn):
            tr = H.Trace([], 0, {}, [], len(scn.name), None, folded=1)
            return H.Outcome(scn, "pass" if len(scn.name) % 2 else "identical", [scn.name], 0, tr, tr)

        def mutation_sites(self, scn):
            return list(range(4))

        def mutation(self, scn, at):
            return H.Outcome(scn, "diverge" if (scn.function + at) % 3 else "pass", at=at)
        mutation_report = H.Session.mutation_report if H else None

    SCENARIOS = [H.Scenario("s" * n, 0x100 * (n % 5)) for n in range(1, 40)] if H else []

    def test_workers_return_what_a_loop_would_in_the_same_order(self):
        self.assertEqual(H.pmap(lambda x: x * x, list(range(50)), 4), [x * x for x in range(50)])

    def test_an_error_in_a_worker_reaches_the_caller(self):
        def boom(x):
            if x == 7:
                raise H.HarnessError("scenario 7")
            return x
        with self.assertRaises(H.HarnessError):
            H.pmap(boom, list(range(20)), 3)

    def test_check_all_keeps_the_outcomes_and_cuts_the_traces_to_their_counts(self):
        fake = self.Fake()
        for jobs in (1, 3):
            got = H.check_all(fake, self.SCENARIOS, jobs)
            self.assertEqual([(o.scenario.name, o.status, o.detail) for o in got], [(s.name, fake.check(s).status, [s.name]) for s in self.SCENARIOS])
            self.assertEqual(got[2].stock, H.Counts(insns=3, folded=1))

    def test_the_mutation_report_is_the_same_over_workers(self):
        fake = self.Fake()
        self.assertEqual(fake.mutation_report(self.SCENARIOS), fake.mutation_report(self.SCENARIOS, only={0x100, 0x200}) | fake.mutation_report([s for s in self.SCENARIOS if s.function not in (0x100, 0x200)]))
        with unittest.mock.patch.dict(os.environ, {"IP27PROM_JOBS": "1"}):
            serial = fake.mutation_report(self.SCENARIOS)
        self.assertEqual(fake.mutation_report(self.SCENARIOS), serial)


@unittest.skipIf(H is None, "needs unicorn")
class EngineTests(unittest.TestCase):
    fns = {0x100: "callee", 0x200: "other", 0x0: "fn_0"}

    def run_fn(self, words, **kw):
        img = image((0x0, words), (0x100, [JR_RA, NOP]))
        scn = H.Scenario("t", 0, **kw)
        return H.run_one(img, scn, self.fns)

    def test_return_and_args(self):
        t = self.run_fn([ADDU(2, 4, 5), JR_RA, NOP], args=(3, 4))
        self.assertEqual((t.ret, t.error), (7, None))

    def test_device_accesses_in_order_with_widths(self):
        w = hw_base(8) + [LW(8, 9, 0), SD(8, 9, 8), li(10, 0x55), SB(8, 10, 0), LD(8, 11, 8), ADDU(2, 9, 11), JR_RA, NOP]
        t = self.run_fn(w, dev={HW: 0x12345678, HW + 8: [0x1111, 0x2222]})
        self.assertEqual(t.events, [("DR", HW, 4, 0x12345678), ("DW", HW + 8, 8, 0x12345678),
                                    ("DW", HW, 1, 0x55), ("DR", HW + 8, 8, 0x1111)])
        self.assertEqual(t.ret, 0x12345678 + 0x1111)

    def test_unscripted_device_read_returns_zero_and_a_script_repeats_its_last_value(self):
        w = hw_base(8) + [LW(8, 9, 0), LW(8, 9, 0), LW(8, 9, 0), JR_RA, NOP]
        t = self.run_fn(w, dev={HW: [1, 2]})
        self.assertEqual([e[3] for e in t.events], [1, 2, 2])

    def test_sign_extension_comes_from_the_instruction(self):
        t = self.run_fn(hw_base(8) + [LW(8, 2, 0), JR_RA, NOP], dev={HW: 0x80000000})
        self.assertEqual(t.ret, 0xFFFFFFFF80000000)
        t = self.run_fn(hw_base(8) + [LW(8, 2, 0), JR_RA, NOP], dev={HW: 0x80000000}, ret_bits=32)
        self.assertEqual(t.ret, 0x80000000)

    def test_ram_stores_are_logged_except_the_own_frame(self):
        w = [DADDIU(29, 29, -32), SD(29, 4, 8), lui(8, 0x8010), SW(8, 5, 0x40), DADDIU(29, 29, 32), JR_RA, NOP]
        scn = dict(args=(0xAA, 0xBB), ram=[(0xFFFFFFFF80100000, 0xFFFFFFFF80101000)], out=[(0xFFFFFFFF80100040, 4)])
        t = self.run_fn(w, **scn)
        self.assertEqual(t.events, [("W", 0xFFFFFFFF80100040, 4, 0xBB)])
        self.assertEqual(t.out, [struct.pack(">I", 0xBB)])

    def test_a_store_above_the_frame_window_is_logged(self):
        t = self.run_fn([SW(29, 4, 0x100), JR_RA, NOP], args=(9,))
        self.assertEqual([e[:3] for e in t.events], [("W", H.STACK_TOP - 0x1000 + 0x100, 4)])

    def frame_fn(self, frame, spills, data_reg=4, caller_reg=None):
        """A function with a `frame`-byte frame holding `spills` (offset, register) stores, one RAM data store of
        `data_reg`, and, with `caller_reg`, a store of it to the caller's frame (sp0 + 8)."""
        w = [DADDIU(29, 29, -frame)] + [SD(29, r, o) for o, r in spills] + [lui(8, 0x8010), SW(8, data_reg, 0x40)]
        w += [SW(29, caller_reg, frame + 8)] if caller_reg else []
        return w + [JR_RA, DADDIU(29, 29, frame)]

    def frame_diff(self, stock, ours):
        kw = dict(args=(0xAA, 0xBB), ram=[(0xFFFFFFFF80100000, 0xFFFFFFFF80101000)])
        a, b = (self.run_fn(w, **kw) for w in (stock, ours))
        return H.compare(a, b), a, b

    def test_frames_that_differ_in_size_and_layout_compare_identical_and_are_counted(self):
        d, a, b = self.frame_diff(self.frame_fn(32, [(24, 31)]), self.frame_fn(64, [(56, 31), (48, 16), (8, 5)]))
        self.assertEqual(d, [])
        self.assertEqual((a.folded, b.folded), (1, 3))
        self.assertEqual([e[:3] for e in a.events], [("W", 0xFFFFFFFF80100040, 4)])

    def test_a_data_store_outside_the_stack_that_differs_still_diverges(self):
        d, _, _ = self.frame_diff(self.frame_fn(32, [(24, 31)]), self.frame_fn(64, [(56, 31)], data_reg=5))
        self.assertEqual(len(d), 1)
        self.assertIn("event 0", d[0])

    def test_a_store_into_the_callers_frame_that_differs_still_diverges(self):
        d, _, _ = self.frame_diff(self.frame_fn(32, [(24, 31)], caller_reg=4), self.frame_fn(64, [(56, 31)], caller_reg=5))
        self.assertEqual(len(d), 1)
        self.assertIn("W %#x w4" % (H.STACK_TOP - 0x1000 + 8), d[0])

    def test_the_run_records_the_instructions_it_executed(self):
        t = self.run_fn([BEQ(4, 0, 2), NOP, li(2, 1), JR_RA, NOP], args=(0,))
        self.assertEqual(sorted(t.pcs), [0x0, 0x4, 0xC, 0x10])

    def test_stubbed_callee_logs_arguments_and_returns_its_value(self):
        w = [DADDIU(29, 29, -16), SD(29, 31, 0), JAL(0x100), NOP, ADDU(2, 2, 2), LD(29, 31, 0), JR_RA, DADDIU(29, 29, 16)]
        t = self.run_fn(w, args=(7, 8), stubs={0x100: H.Stub(ret=[5, 9], args=2, name="callee")})
        self.assertEqual(t.events, [("CALL", "callee", 7, 8)])
        self.assertEqual(t.ret, 10)

    def test_branch_likely_nullifies_a_store_in_its_delay_slot(self):
        # bnel a0, zero, +1 with the store in the delay slot: not taken when a0 is zero, so the store does not run
        w = hw_base(8) + [li(9, 7), BNEL(4, 0, 1), SW(8, 9, 0), JR_RA, NOP]
        self.assertEqual(self.run_fn(w, args=(0,)).events, [])
        self.assertEqual(self.run_fn(w, args=(1,)).events, [("DW", HW, 4, 7)])

    def test_cp0_cache_and_sync_are_logged_and_cp0_reads_are_scripted(self):
        w = [MFC0(8, 15), MTC0(8, 11), MFC0(9, 11), CACHE(0x14, 8, 0x10), SYNC, ADDU(2, 8, 9), JR_RA, NOP]
        t = self.run_fn(w, cp0={(15, 0): 0x0F000300})
        self.assertEqual(t.events, [("MF", 15, 0, 0x0F000300), ("MT", 11, 0, 0x0F000300), ("MF", 11, 0, 0x0F000300),
                                    ("C", 0x14, 0x0F000310), ("S",)])
        self.assertEqual(t.ret, 0x1E000600)

    def test_cp0_moves_with_a_nonzero_select_are_stepped_over(self):
        w = [li(8, 5), MTC0(8, 25, 6), MFC0(9, 25, 6), ADDU(2, 9, 8), JR_RA, NOP]
        t = self.run_fn(w, cp0={(25, 6): 0x30})
        self.assertEqual((t.events, t.ret, t.error), ([("MT", 25, 6, 5), ("MF", 25, 6, 5)], 10, None))

    def test_unwritten_ram_reads_seeded_words_that_a_store_replaces(self):
        base = 0xFFFFFFFF80100000
        w = [lui(8, 0x8010), LD(8, 2, 0x800), SD(8, 4, 0x800), LD(8, 9, 0x800), JR_RA, ADDU(2, 2, 9)]
        kw = dict(ram=[(base, base + 0x1000)], fill=7, args=(0x11,))
        a, b = self.run_fn(w, **kw), self.run_fn(w, **kw)
        self.assertEqual((a.ret, a.error), (b.ret, None))
        self.assertEqual(a.ret, (self.run_fn(w[:2] + [JR_RA, NOP], **kw).ret + 0x11) & (2**64 - 1))

    def test_a_run_can_start_inside_the_function_with_lo_and_hi_set(self):
        t = self.run_fn([li(2, 1), JR_RA, NOP, 0x00001012, JR_RA, NOP], entry=0xC, regs={"lo": 0x55})   # mflo v0
        self.assertEqual((t.ret, t.error), (0x55, None))

    def test_cp0_register_7_moves_are_stepped_over(self):
        w = [JR_RA, MFC0(2, 7)]
        t = self.run_fn(w, cp0={(7, 0): 0x1234})
        self.assertEqual((t.events, t.ret, t.error), ([("MF", 7, 0, 0x1234)], 0x1234, None))

    def test_a_cp0_write_does_not_touch_the_emulator_status_register(self):
        w = [li(8, 0), MTC0(8, 12)] + hw_base(9) + [LW(9, 2, 0), JR_RA, NOP]
        t = self.run_fn(w, dev={HW: 4})
        self.assertEqual((t.ret, t.error), (4, None))

    def test_load_linked_store_conditional(self):
        base = 0xFFFFFFFF80100000
        w = [lui(8, 0x8010), LL(8, 9, 0), i_(9, 9, 9, 1), SC(8, 9, 0), ADDU(2, 9, 0), JR_RA, NOP]
        t = self.run_fn(w, ram=[(base, base + 0x1000)], init=[(base, struct.pack(">I", 41))])
        self.assertEqual(t.ret, 1)
        self.assertEqual(t.events, [("W", base, 4, 42)])

    def test_conditional_move_runs(self):
        t = self.run_fn([li(2, 1), MOVZ(2, 4, 5), JR_RA, NOP], args=(9, 0))
        self.assertEqual(t.ret, 9)

    def test_a_jump_through_the_mapped_alias_lands_in_flash(self):
        w = [lui(8, 0xC000), DSLL32(8, 8, 0), lui(9, 0x1FC0), i_(0x0D, 9, 9, 0x300), OR(8, 8, 9), r_(8, 0, 0, 8), NOP]
        img = image((0, w), (0x300, [li(2, 0x77), JR_RA, NOP]))
        t = H.run_one(img, H.Scenario("t", 0), {0: "fn_0"})
        self.assertEqual((t.ret, t.error), (0x77, None))

    def test_a_finished_run_gives_its_emulator_back_at_once(self):
        import gc
        import unicorn
        gc.collect()
        gc.disable()        # the collector would hide the cycle Unicorn's callbacks make
        try:
            before = {id(o) for o in gc.get_objects() if isinstance(o, unicorn.Uc)}
            self.run_fn([li(2, 1), JR_RA, NOP])
            ours = [o for o in gc.get_objects() if isinstance(o, unicorn.Uc) and id(o) not in before]
            self.assertTrue(all(not o._Uc__finalizer.alive for o in ours))
        finally:
            gc.enable()

    def test_a_loop_that_never_ends_is_reported(self):
        t = self.run_fn([BEQ(0, 0, -1), NOP], budget=500)
        self.assertIn("did not return", t.error)

    def test_compare_names_the_first_differing_event(self):
        a = H.Trace([("DW", 1, 4, 5)], 0, {}, [], 1, None)
        b = H.Trace([("DW", 1, 4, 6)], 0, {}, [], 1, None)
        self.assertIn("event 0", H.compare(a, b)[0])
        b = H.Trace([("DW", 1, 4, 5), ("S",)], 1, {}, [], 1, None)
        self.assertEqual(len(H.compare(a, b)), 2)

    def test_check_flags_a_changed_constant_in_the_rebuilt_image(self):
        stock = image((0, hw_base(8) + [li(9, 7), SW(8, 9, 0), JR_RA, NOP]))
        ours = image((0, hw_base(8) + [li(9, 8), SW(8, 9, 0), JR_RA, NOP]))
        scn = H.Scenario("t", 0)
        out = H.check(scn, stock, ours, {0: "fn_0"}, {0: 0x40})
        self.assertEqual(out.status, "diverge")
        self.assertIn("0x7", out.detail[0])
        self.assertEqual(H.check(scn, stock, stock, {0: "fn_0"}, {0: 0x40}).status, "identical")

    def test_a_shorter_rebuild_diverges_only_when_the_count_must_match(self):
        stock = image((0, [NOP, NOP, JR_RA, NOP]))
        ours = image((0, [NOP, JR_RA, NOP]))
        fns, sizes = {0: "fn_0"}, {0: 0x10}
        self.assertEqual(H.check(H.Scenario("t", 0), stock, ours, fns, sizes).status, "pass")
        out = H.check(H.Scenario("t", 0, same_count=True), stock, ours, fns, sizes)
        self.assertEqual((out.status, out.detail), ("diverge", ["instructions retired: 4 stock, 3 rebuilt"]))


def image_le(*funcs):
    """The little-endian CPU's flash: the same instruction words, each stored byte-reversed."""
    return H.swap_words(image(*funcs))


# a 32-bit byte reversal in MIPS IV, as a little-endian rebuild's accessor does it (v0 = swap(a0), clobbers t0-t3)
BSWAP32 = [r_(0, 4, 8, 2, 24), r_(0, 4, 9, 2, 8), i_(0x0C, 9, 9, 0xFF00), r_(0, 4, 10, 0, 8), lui(11, 0xFF),
           r_(10, 11, 10, 0x24), r_(0, 4, 11, 0, 24), OR(2, 8, 9), OR(2, 2, 10), OR(2, 2, 11)]


def elf_le(sections, little=True):
    """A minimal ELF64 with the (name, address, bytes) sections, for the overlay tests; no SGI bytes."""
    e = "<" if little else ">"
    strtab, offs = b"\0", {}
    for name, _, _ in sections:
        offs[name] = len(strtab)
        strtab += name.encode() + b"\0"
    offs[".shstrtab"] = len(strtab)
    strtab += b".shstrtab\0"
    body, hdrs = b"", [bytes(64)]
    base = 64
    for name, addr, blob in sections:
        hdrs.append(struct.pack(e + "IIQQQQIIQQ", offs[name], 1, 6, addr, base + len(body), len(blob), 0, 0, 4, 0))
        body += blob
    hdrs.append(struct.pack(e + "IIQQQQIIQQ", offs[".shstrtab"], 3, 0, 0, base + len(body), len(strtab), 0, 0, 1, 0))
    body += strtab
    shoff = base + len(body)
    head = b"\x7fELF" + bytes([2, 1 if little else 2, 1]) + bytes(9) + struct.pack(e + "HHIQQQIHHHHHH", 2, 8, 1, 0, 0, shoff, 0, 64, 0, 0, 64, len(hdrs), len(hdrs) - 1)
    return head + body + b"".join(hdrs)


@unittest.skipIf(H is None, "needs unicorn")
class FreeLinkEngine(unittest.TestCase):
    """A free link keeps SGI's function numbers and moves the code: SGI's 0x0 runs at 0x300 and its callee 0x100 is at 0x400."""
    fns = {0x100: "callee", 0x0: "fn_0"}
    sizes = {0x0: 0x40, 0x100: 0x40}
    place = None

    def setUp(self):
        self.place = H.Placement({0x0: 0x300, 0x100: 0x400}, [(0x300, 0x340), (0x400, 0x408)], self.sizes, {0x0: 0x20, 0x100: 8})

    def test_addresses_go_through_the_placement(self):
        p, base = self.place, H.FLASH_ALIASES[2]
        self.assertEqual((p.ours(0x104), p.ours(0x200), p.ours(0x300)), (0x404, 0x200, 0x300))      # an address no function holds stays
        self.assertEqual((p.sgi_value(base + 0x304), p.sgi_value(base + 0x330), p.sgi_value(base + 0x340)), (base + 4, base + 0x330, base + 0x340))
        self.assertEqual((p.sgi_value(7), p.sgi_value("x"), p.sgi_value(base + 0x2FC)), (7, "x", base + 0x2FC))
        self.assertEqual(p.sgi_value(H.FLASH_PA + 0x304), H.FLASH_PA + 4)       # the 32-bit half a lui and daddiu leave in a scratch register
        p.labels = {0x320: 0x40}                                                # a label at the end of a function: no section range holds it
        self.assertEqual(p.sgi_value(base + 0x320), base + 0x40)
        self.assertTrue(p.covered(0x300, 0x308) and p.covered(0x3FC, 0x404) and not p.covered(0x340, 0x400))

    def test_a_moved_code_address_compares_as_sgis_and_a_value_that_agrees_is_left_alone(self):
        base = H.FLASH_ALIASES[2]
        t = lambda *ev, ret=0: H.Trace(list(ev), ret, {}, [], 0, None)
        stock = t(("CALL", "f", base + 0x4), ("MF", 30, base + 0x304), ret=base + 0x104)
        ours = t(("CALL", "f", base + 0x304), ("MF", 30, base + 0x304), ret=base + 0x404)
        got = self.place.align(stock, ours)
        self.assertEqual(got.events, [("CALL", "f", base + 0x4), ("MF", 30, base + 0x304)])      # the second agrees: its constant stays
        self.assertEqual(got.ret, base + 0x104)
        self.assertEqual(self.place.align(stock, t(("CALL", "f", base + 0x314), ("MF", 30, base + 0x304))).events[0], ("CALL", "f", base + 0x314))   # SGI's was 0x4, not 0x14

    def test_a_moved_code_address_inside_a_buffer_a_call_gets_compares_as_sgis(self):
        base = H.FLASH_ALIASES[2]
        q = lambda v: struct.pack(">Q", v)
        t = lambda b: H.Trace([("CALL", "f", b)], 0, {}, [], 0, None)
        stock = q(7) + q(base + 0x4) + q(base + 0x4)
        got = self.place.align(H.Trace([("CALL", "f", stock)], 0, {}, [], 0, None), t(q(7) + q(base + 0x304) + q(base + 0x314)))
        self.assertEqual(got.events[0][2], q(7) + q(base + 0x4) + q(base + 0x314))      # the second doubleword was SGI's 0x4; the third is not

    def test_a_code_address_inside_an_output_compares_as_sgis(self):
        base = H.FLASH_ALIASES[2]
        q = lambda v: struct.pack(">Q", v)
        t = lambda o: H.Trace([], 0, {}, [o], 0, None)
        self.assertEqual(self.place.align(t(q(base + 0x4)), t(q(base + 0x304))).out, [q(base + 0x4)])
        self.assertEqual(self.place.align(t(b"\0" * 4 + q(base + 0x4)), t(b"\0" * 4 + q(base + 0x304))).out, [b"\0" * 4 + q(base + 0x4)])

    def test_a_stub_that_returns_sgis_address_of_a_function_returns_ours(self):
        place = H.Placement({0x0: 0x300, 0x100: 0x400}, [(0x100, 0x140), (0x300, 0x340), (0x400, 0x408)], self.sizes, {0x0: 0x20, 0x100: 8})
        base = H.FLASH_ALIASES[2]
        body = [DADDIU(29, 29, -16), SD(29, 31, 8), JAL(0x400), NOP, LD(29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        scn = H.Scenario("t", 0, stubs={0x100: H.Stub(ret=base + 0x100)})
        t = H.run_one(image((0x300, body)), scn, self.fns, place=place)
        self.assertEqual(t.ret, base + 0x400)

    def test_a_patched_doubleword_that_is_sgis_address_of_a_function_becomes_ours(self):
        place = H.Placement({0x0: 0x300, 0x100: 0x400}, [(0x100, 0x140), (0x300, 0x340), (0x400, 0x408)], self.sizes, {0x0: 0x20, 0x100: 8})
        base = H.FLASH_ALIASES[2]
        scn = H.Scenario("t", 0, patch=[(0x800, struct.pack(">Q", base + 0x100)), (0x808, b"\x01\x02")])
        self.assertEqual(place.ours_scenario(scn).patch, [(0x800, struct.pack(">Q", base + 0x400)), (0x808, b"\x01\x02")])

    def test_a_device_word_that_is_sgis_address_of_a_function_or_its_complement_becomes_ours(self):
        base, m64 = H.FLASH_ALIASES[2], (1 << 64) - 1
        scn = H.Scenario("t", 0, dev={0x10: base + 0x100, 0x18: ~(base + 0x100) & m64, 0x20: [base + 0x100, 7], 0x28: 5})
        dev = self.place.ours_scenario(scn).dev
        self.assertEqual(dev, {0x10: base + 0x400, 0x18: ~(base + 0x400) & m64, 0x20: [base + 0x400, 7], 0x28: 5})

    def test_a_stub_at_an_address_inside_a_function_is_handed_over_where_it_runs(self):
        base = H.FLASH_ALIASES[2]
        scn = H.Scenario("t", 0, stubs={0x110: 0}, args=(base + 0x110, base + 0x120))
        self.assertEqual(self.place.ours_scenario(scn).args, (base + 0x410, base + 0x120))

    def test_align_maps_back_a_raw_offset_a_nested_tuple_a_hex_string_and_a_complement(self):
        p, base = self.place, H.FLASH_ALIASES[2]
        t = lambda *ev: H.Trace(list(ev), 0, {}, [], 0, None)
        m64 = (1 << 64) - 1
        stock = t(("CALL", "f", 0x4, (base + 0x4, 0, 2), "%016x" % (base + 0x4), m64 ^ (base + 0x4)))
        ours = t(("CALL", "f", 0x304, (base + 0x304, 0, 2), "%016x" % (base + 0x304), m64 ^ (base + 0x304)))
        self.assertEqual(p.align(stock, ours).events, stock.events)
        other = t(("CALL", "f", 0x314, (base + 0x314, 0, 2), "%016x" % (base + 0x314), m64 ^ (base + 0x314)))
        self.assertEqual(p.align(stock, other).events, other.events)        # SGI's value was 0x4, not 0x14

    def test_a_patch_inside_a_moved_function_goes_with_it(self):
        body = [DADDIU(29, 29, -16), SD(29, 31, 8), JAL(0x400), NOP, LD(29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        scn = H.Scenario("t", 0, patch=[(0x8, bytes(4))])           # the call's word, at SGI's offset
        t = H.run_one(image((0x300, body)), scn, self.fns, place=self.place)
        self.assertEqual((t.error, t.events), (None, []))

    def test_a_popped_callback_answers_with_ours_once(self):
        place = H.Placement({0x0: 0x300, 0x100: 0x400, 0x400: 0x500}, [(0x100, 0x140), (0x300, 0x340), (0x400, 0x408), (0x500, 0x508)], {**self.sizes, 0x400: 8}, {0x0: 0x20, 0x100: 8, 0x400: 8})
        base = H.FLASH_ALIASES[2]
        body = [DADDIU(29, 29, -16), SD(29, 31, 8), JAL(0x400), NOP, LD(29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        scn = H.Scenario("t", 0, stubs={0x100: H.Stub(ret=[base + 0x100, 5])})
        t = H.run_one(image((0x300, body)), scn, self.fns, place=place)
        self.assertEqual(t.ret, base + 0x400)      # ours for 0x100, not ours for 0x400 (which SGI also has a function at)

    def test_the_code_under_test_runs_where_the_link_put_it_and_its_callee_is_stubbed_there(self):
        body = [DADDIU(29, 29, -16), SD(29, 31, 8), JAL(0x400), NOP, LD(29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        img = image((0x300, body))
        t = H.run_one(img, H.Scenario("t", 0, args=(1, 2)), self.fns, place=self.place)
        self.assertEqual((t.error, [e[:2] for e in t.events]), (None, [("CALL", "callee")]))

    def test_a_pointer_to_the_callee_at_sgis_address_is_stubbed_too(self):
        body = [lui(8, 0xBFC0), i_(0x0D, 8, 8, 0x100), DADDIU(29, 29, -16), SD(29, 31, 8), r_(8, 0, 31, 9), NOP, LD(29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        t = H.run_one(image((0x300, body)), H.Scenario("t", 0), self.fns, place=self.place)
        self.assertEqual((t.error, [e[:2] for e in t.events]), (None, [("CALL", "callee")]))


    def test_a_callback_the_scenario_hands_over_at_sgis_address_runs_at_ours_when_another_section_holds_sgis(self):
        place = H.Placement({0x0: 0x300, 0x100: 0x400}, [(0x100, 0x140), (0x300, 0x340), (0x400, 0x408)], self.sizes, {0x0: 0x20, 0x100: 8})
        base = H.FLASH_ALIASES[2]
        self.assertEqual((place.ours_value(base + 0x100), place.ours_value(base + 0x104), place.ours_value(5)), (base + 0x400, base + 0x104, 5))
        body = [DADDIU(29, 29, -16), SD(29, 31, 8), r_(4, 0, 31, 9), NOP, LD(29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        t = H.run_one(image((0x300, body)), H.Scenario("t", 0, args=(base + 0x100,)), self.fns, place=place)
        self.assertEqual((t.error, [e[:2] for e in t.events]), (None, [("CALL", "callee")]))


@unittest.skipIf(H is None, "needs unicorn")
class LittleEndianEngine(unittest.TestCase):
    """A little-endian CPU on the same bytes as a big-endian one: memory by byte address, registers by value."""
    fns = {0x100: "callee", 0x0: "fn_0"}
    BASE = 0xFFFFFFFF80100000
    RAM = dict(ram=[(BASE, BASE + 0x1000)])

    def run_le(self, words, **kw):
        code = image_le((0x0, words), (0x100, [JR_RA, NOP]))
        return H.run_one(code, H.Scenario("t", 0, **kw), self.fns, True, image((0x0, words)))

    def run_be(self, words, **kw):
        return H.run_one(image((0x0, words), (0x100, [JR_RA, NOP])), H.Scenario("t", 0, **kw), self.fns)

    def test_arguments_results_and_calls_are_values_and_order_neutral_code_runs(self):
        w = [DADDIU(29, 29, -16), SD(29, 31, 0), JAL(0x100), NOP, ADDU(2, 2, 2), LD(29, 31, 0), JR_RA, DADDIU(29, 29, 16)]
        stub = {0x100: H.Stub(ret=[5, 9], args=2, name="callee")}
        a, b = self.run_be(w, args=(7, 8), stubs=stub), self.run_le(w, args=(7, 8), stubs=stub)
        self.assertEqual((b.events, b.ret, b.error), ([("CALL", "callee", 7, 8)], 10, None))
        self.assertEqual(H.compare(a, b), [])

    def test_a_little_endian_rebuild_is_not_held_to_sgis_instruction_count(self):
        # reversing a register costs instructions SGI's code does not retire, so the count cannot match
        words = [NOP, JR_RA, NOP]
        stock = image((0x0, [NOP, NOP, JR_RA, NOP]))
        scn = H.Scenario("t", 0, same_count=True)
        out = H.check(scn, stock, image_le((0x0, words)), {0: "fn_0"}, {0: 0x10}, ours_data=image((0x0, words)))
        self.assertEqual((out.status, out.detail), ("pass", []))

    def test_a_branch_likely_and_cp0_run_in_little_endian(self):
        w = hw_base(8) + [MFC0(9, 15), BNEL(4, 0, 1), SB(8, 9, 0), JR_RA, NOP]
        kw = dict(cp0={(15, 0): 0x0F0003A5})
        a, b = self.run_be(w, args=(1,), **kw), self.run_le(w, args=(1,), **kw)
        self.assertEqual(b.events, [("MF", 15, 0, 0x0F0003A5), ("DW", HW, 1, 0xA5)])
        self.assertEqual(H.compare(a, b), [])
        self.assertEqual(self.run_le(w, args=(0,), **kw).events, [("MF", 15, 0, 0x0F0003A5)])

    def test_a_load_reads_the_bytes_at_the_address_in_the_cpus_own_order(self):
        t = self.run_le(hw_base(8) + [LW(8, 2, 0), JR_RA, NOP], dev={HW: 0x12345678})
        self.assertEqual((t.events, t.ret), ([("DR", HW, 4, 0x12345678)], 0x78563412))
        t = self.run_le(hw_base(8) + [LW(8, 2, 0), JR_RA, NOP], dev={HW: 0x12345678}, ret_bits=32)
        self.assertEqual(t.ret, 0x78563412)

    def test_a_store_is_logged_as_the_bytes_in_address_order(self):
        t = self.run_le([lui(8, 0x8010), li(9, 0x1234), SW(8, 9, 0x40), JR_RA, NOP], **self.RAM, out=[(self.BASE + 0x40, 4)])
        self.assertEqual((t.events, t.out), ([("W", self.BASE + 0x40, 4, 0x34120000)], [bytes([0x34, 0x12, 0, 0])]))

    def test_bytes_need_no_reversal(self):
        a = self.run_be(hw_base(8) + [LB(8, 2, 0), JR_RA, NOP], dev={HW: 0x7F})
        b = self.run_le(hw_base(8) + [LB(8, 2, 0), JR_RA, NOP], dev={HW: 0x7F})
        self.assertEqual((b.ret, H.compare(a, b)), (0x7F, []))

    def get32(self, reverse):
        return hw_base(8) + [LW(8, 4, 0)] + (BSWAP32 if reverse else [ADDU(2, 4, 0)]) + [JR_RA, NOP]

    def test_a_reversing_load_matches_the_big_endian_one_and_an_unreversed_load_diverges(self):
        for v in (0x12345678, 0x80000001, 0):
            a = self.run_be(hw_base(8) + [LW(8, 2, 0), JR_RA, NOP], dev={HW: v})
            self.assertEqual(H.compare(a, self.run_le(self.get32(True), dev={HW: v})), [])
        a = self.run_be(hw_base(8) + [LW(8, 2, 0), JR_RA, NOP], dev={HW: 0x12345678})
        d = H.compare(a, self.run_le(self.get32(False), dev={HW: 0x12345678}))
        self.assertEqual(len(d), 1)
        self.assertIn("return: stock 0x12345678, rebuilt 0x78563412", d[0])

    def put32(self, reverse):
        return [lui(12, 0x8010)] + (BSWAP32 if reverse else [ADDU(2, 4, 0)]) + [SW(12, 2, 0x40), JR_RA, NOP]

    def test_a_reversing_store_matches_the_big_endian_one_and_an_unreversed_store_diverges(self):
        kw = dict(args=(0x12345678,), ret_bits=0, out=[(self.BASE + 0x40, 4)], **self.RAM)
        a = self.run_be([lui(12, 0x8010), SW(12, 4, 0x40), JR_RA, NOP], **kw)
        self.assertEqual(H.compare(a, self.run_le(self.put32(True), **kw)), [])
        d = H.compare(a, self.run_le(self.put32(False), **kw))
        self.assertEqual(len(d), 2)
        self.assertIn("event 0", d[0])
        self.assertIn("output 0 differs at byte 0: stock 12, rebuilt 78", d[1])

    def test_flash_data_reads_see_the_payload_bytes_not_the_reversed_instruction_words(self):
        w = [lui(8, 0xBFC0), LW(8, 2, 0x20), JR_RA, NOP]
        img = bytearray(image((0x0, w)))
        img[0x20:0x24] = bytes([1, 2, 3, 4])
        t = H.run_one(H.swap_words(img), H.Scenario("t", 0), {0: "fn_0"}, True, bytes(img))
        self.assertEqual((t.events, t.ret, t.error), ([], 0x04030201, None))

    def test_a_patch_over_one_of_sgis_words_reaches_the_word_the_cpu_fetches(self):
        # x01.pad_000b0 zeroes the checksum byte that ends the padding; unpatched, 0xf4 runs as `sdc1 $f0,0($zero)`
        w = [NOP, 0x000000F4, JR_RA, NOP]
        t = self.run_le(w, patch=[(0x7, b"\0")])
        self.assertEqual((t.events, t.error), ([], None))
        # in a free link the byte ends our own section, whose words the flash holds as the CPU fetches them
        own = image_le((0x0, [NOP, 0xF4000000, JR_RA, NOP]))
        t = H.run_one(own, H.Scenario("t", 0, patch=[(0x7, b"\0")]), self.fns, True, own)
        self.assertEqual((t.events, t.error), ([], None))

    def test_the_doublewords_loaded_through_gp_are_recorded(self):
        t = self.run_be([LD(28, 8, 0x40), LD(4, 9, 0), JR_RA, NOP], regs={"gp": self.BASE}, args=(self.BASE + 0x80,), **self.RAM)
        self.assertEqual(t.gp_slots, {self.BASE + 0x40})

    def test_a_gp_table_scenario_puts_in_ram_is_read_in_the_cpus_order_on_the_ip35_little_endian_run(self):
        w = [LD(28, 2, 0x40), JR_RA, NOP]
        kw = dict(regs={"gp": self.BASE}, init=[(self.BASE + 0x40, bytes(range(1, 9)))], ret_bits=64, **self.RAM)
        H.use_profile("ip35")
        self.addCleanup(H.use_profile, "ip27")
        img = (image_le((0x0, w), (0x100, [JR_RA, NOP])), image((0x0, w)))
        plain = H.run_one(img[0], H.Scenario("t", 0, **kw), self.fns, True, img[1])
        listed = H.run_one(img[0], H.Scenario("t", 0, **kw), self.fns, True, img[1], gp_slots=frozenset({self.BASE + 0x40}))
        self.assertEqual((plain.ret, listed.ret), (0x0807060504030201, 0x0102030405060708))

    def test_a_gp_slot_in_filled_ram_is_read_in_the_cpus_order_too(self):
        w = [LD(28, 2, 0x40), JR_RA, NOP]
        H.use_profile("ip35")
        self.addCleanup(H.use_profile, "ip27")
        code, data = image_le((0x0, w), (0x100, [JR_RA, NOP])), image((0x0, w))
        for fill in range(1, 40):
            kw = dict(regs={"gp": self.BASE}, fill=fill, ret_bits=64, **self.RAM)
            stock = H.run_one(image((0x0, w), (0x100, [JR_RA, NOP])), H.Scenario("t", 0, **kw), self.fns)
            if stock.ret not in (0, 1):
                break
        ours = H.run_one(code, H.Scenario("t", 0, **kw), self.fns, True, data, gp_slots=stock.gp_slots)
        self.assertEqual((ours.ret, ours.error), (stock.ret, None))
        plain = H.run_one(code, H.Scenario("t", 0, **kw), self.fns, True, data)
        self.assertNotEqual(plain.ret, stock.ret)     # without the list the slot reads reversed

    def test_byte_stores_land_at_their_addresses(self):
        t = self.run_le([lui(8, 0x8010), SB(8, 4, 3), SB(8, 5, 4), JR_RA, NOP], args=(0xAA, 0xBB), **self.RAM, out=[(self.BASE, 8)])
        self.assertEqual(t.out, [bytes([0, 0, 0, 0xAA, 0xBB, 0, 0, 0])])


def no_gp_table(case):
    """The synthetic ELFs have no gp table, so the ip27 profile's CPU-order window (which needs its data.txt beside functions.txt) is switched off."""
    ports = H._pack("freelink").PORTS
    case.enterContext(unittest.mock.patch.dict(ports["ip27"], gp_cpu_order=False))


@unittest.skipIf(H is None, "needs unicorn")
class LittleEndianSession(unittest.TestCase):
    """The ELF overlay of a little-endian rebuild, on a synthetic payload and ELF (no SGI bytes)."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="le-harness-")
        self.addCleanup(self.dir.cleanup)
        no_gp_table(self)

    def session(self, payload, sections, functions="00000000 20 fn_0\n00000100 20 other\n00000200 20 data_tab\n"):
        def path(name, content):
            p = os.path.join(self.dir.name, name)
            with open(p, "wb") as f:
                f.write(content if isinstance(content, bytes) else content.encode())
            return p
        return H.Session(path("p.bin", payload), path("e.elf", elf_le(sections)), path("f.txt", functions), os.path.join(self.dir.name, "h.bin"))

    GET32_BE = [lui(8, 0x8010), LW(8, 2, 0x40), JR_RA, NOP]

    def le_get32(self, reverse):
        w = [lui(8, 0x8010), LW(8, 4, 0x40)] + (BSWAP32 if reverse else [ADDU(2, 4, 0)]) + [JR_RA, NOP]
        return struct.pack("<%dI" % len(w), *w)

    def scn(self):
        base = 0xFFFFFFFF80100000
        return H.Scenario("t", 0, ram=[(base, base + 0x1000)], init=[(base + 0x40, bytes([0x12, 0x34, 0x56, 0x78]))], ret_bits=32)

    def test_a_reversing_function_larger_than_sgis_passes_and_an_unreversed_one_diverges(self):
        payload = image((0, self.GET32_BE), (0x100, [JR_RA, NOP]))
        good = self.session(payload, [(".text.fn_00000", H.KSEG1, self.le_get32(True))])
        self.assertTrue(good.little)
        self.assertEqual(good.ovf, {0: (0x1000, 0x1038)})      # 56 bytes against SGI's 32: it sits after the payload
        self.assertEqual(good.check(self.scn()).status, "pass")
        bad = self.session(payload, [(".text.fn_00000", H.KSEG1, self.le_get32(False))])
        o = bad.check(self.scn())
        self.assertEqual(o.status, "diverge")
        self.assertIn("return: stock 0x12345678, rebuilt 0x78563412", o.detail[0])

    def test_a_function_that_is_sgis_own_bytes_in_the_little_endian_elf_is_skipped(self):
        s = self.session(image((0, self.GET32_BE)), [(".text.fn_00100", H.KSEG1 + 0x100, struct.pack("<II", JR_RA, NOP))])
        self.assertEqual(s.check(self.scn()).status, "skip")

    def test_hand_assembled_order_neutral_code_is_identical(self):
        words = [ADDU(2, 4, 5), JR_RA, NOP]
        s = self.session(image((0, words)), [(".text.fn_00000", H.KSEG1, struct.pack("<3I", *words))])
        o = s.check(H.Scenario("t", 0, args=(3, 4)))
        self.assertEqual((o.status, o.detail), ("identical", []))

    def test_rodata_lands_in_the_data_view_and_a_big_endian_elf_is_not_accepted_as_little(self):
        sec = [(".text.fn_00000", H.KSEG1, struct.pack("<3I", ADDU(2, 4, 5), JR_RA, NOP)), (".rodata.at_00800", H.KSEG1 + 0x800, b"\xaa\xbb")]
        payload = image((0, [ADDU(2, 4, 5), JR_RA, NOP]))
        s = self.session(payload, sec)
        self.assertEqual(s.ours_data[0x800:0x802], b"\xaa\xbb")
        self.assertEqual(s.stock[0x800:0x802], b"\0\0")
        secs, little = H.elf_sections(elf_le(sec, little=False))
        self.assertFalse(little)
        self.assertEqual([n for n, _, _ in secs], [n for n, _, _ in sec])
        with self.assertRaises(H.HarnessError):
            H.hybrid_le(payload, elf_le(sec, little=False), {0: 0x20})

    def test_the_cpu_order_window_of_the_data_view_is_reversed_by_doubleword_and_the_instruction_view_is_not(self):
        words = [ADDU(2, 4, 5), JR_RA, NOP]
        payload = bytearray(image((0, words)))
        payload[0x800:0x818] = bytes(range(24))
        code, data, _ = H.hybrid_le(bytes(payload), elf_le([(".text.fn_00000", H.KSEG1, struct.pack("<3I", *words))]), {0: 0x20}, (0x800, 0x810))
        self.assertEqual(data[0x800:0x818], bytes(range(7, -1, -1)) + bytes(range(15, 7, -1)) + bytes(range(16, 24)))
        self.assertEqual(code[0x800:0x818], H.swap_words(bytes(payload))[0x800:0x818])

    def test_a_section_the_little_endian_overlay_does_not_place_is_refused(self):
        with self.assertRaises(H.HarnessError):
            self.session(image((0, [JR_RA, NOP])), [(".data.x", H.KSEG1 + 0x10, b"\0\0\0\0")])


@unittest.skipIf(H is None, "needs unicorn")
class Io6Profile(unittest.TestCase):
    """The base I/O PROM's image is a program in RAM at 0xc000000011c00000: loads read it, stores change it and are RAM stores."""

    def setUp(self):
        H.use_profile("io6")
        self.addCleanup(H.use_profile, "ip27")

    def alias(self, rt, off):
        return [lui(rt, 0xC000), DSLL32(rt, rt, 0), lui(9, 0x11C0), OR(rt, rt, 9), i_(0x0D, rt, rt, off)]

    def test_a_store_into_the_image_is_logged_as_ram_and_read_back(self):
        w = self.alias(8, 0x800) + [LD(8, 10, 0), li(11, 0x55), SD(8, 11, 0), LD(8, 12, 0), ADDU(2, 10, 12), JR_RA, NOP]
        img = bytearray(image((0, w)))
        img[0x800:0x808] = struct.pack(">Q", 0x100)
        t = H.run_one(bytes(img), H.Scenario("t", 0), {0: "fn_0"})
        self.assertEqual((t.events, t.ret, t.error), ([("W", 0xC000000011C00800, 8, 0x55)], 0x155, None))

    def test_a_call_inside_the_image_keeps_the_address_bits_the_jump_takes_from_its_own(self):
        w = [DADDIU(29, 29, -16), SD(29, 31, 0), JAL(0x100), NOP, LD(29, 31, 0), JR_RA, DADDIU(29, 29, 16)]
        img = image((0, w), (0x100, [li(2, 9), JR_RA, NOP]))
        t = H.run_one(img, H.Scenario("t", 0, stubs={0x100: H.Stub(ret=7, args=0, name="callee")}), {0: "fn_0", 0x100: "callee"})
        self.assertEqual((t.events, t.ret, t.error), ([("CALL", "callee")], 7, None))

    def test_the_image_ends_where_the_profile_says(self):
        self.assertEqual((hex(H.KSEG1), hex(H.FLASH_PA), H.FLASH, H.IMAGE_RAM), ("0xffffffffa1c00000", "0x1c00000", 0x400000, True))


@unittest.skipIf(H is None, "needs unicorn")
class ShipInsertTests(unittest.TestCase):
    """A ship build makes calls SGI's PROM does not: the declared ones, in the declared number, are set aside and nothing else is."""
    INSERT = ("CALL early()", 2)
    EARLY = ("CALL", "early")

    def trace(self, *events):
        return H.Trace(list(events), 0, {}, [], 0, None)

    def test_the_declared_insertion_is_taken_out_where_the_runs_part(self):
        stock = self.trace(("MT", 1, 0, 1), ("MT", 1, 0, 2))
        ours = self.trace(("MT", 1, 0, 1), self.EARLY, self.EARLY, ("MT", 1, 0, 2))
        self.assertEqual(H.without_inserts(ours, stock, self.INSERT).events, stock.events)
        self.assertEqual(H.without_inserts(self.trace(("MT", 1, 0, 1), ("MT", 1, 0, 2), self.EARLY, self.EARLY), stock, self.INSERT).events, stock.events)

    def test_another_number_of_calls_or_another_event_is_left_in(self):
        stock = self.trace(("MT", 1, 0, 1), ("MT", 1, 0, 2))
        for ours in (self.trace(("MT", 1, 0, 1), self.EARLY, ("MT", 1, 0, 2)), self.trace(("MT", 1, 0, 1), self.EARLY, self.EARLY, self.EARLY, ("MT", 1, 0, 2)),
                     self.trace(("MT", 1, 0, 1), ("MT", 1, 0, 9), ("MT", 1, 0, 2))):
            with self.subTest(ours=ours.events):
                self.assertEqual(H.without_inserts(ours, stock, self.INSERT).events, ours.events)

    def test_an_insertion_given_as_patterns_matches_each_event_of_the_run_whatever_its_address(self):
        look = [("DR", 0x9600000600002048, 8, 0), ("DR", 0x9600000600000014, 4, 0), ("CALL", "fn_6b5d0")]
        other = [("DR", 0x960000fe00002048, 8, 0), ("DR", 0x960000fe00000014, 4, 0), ("CALL", "fn_6b5d0")]
        stock = self.trace(("CALL", "fn_6b5d0"), ("CALL", "fn_30158"))
        ship = H.SHIP_INSERTS["ip35"]
        ours = self.trace(stock.events[0], *(look + other + look + other), stock.events[1])
        self.assertEqual(H.without_inserts(ours, stock, ship).events, stock.events)
        for bad in (look * 3, look * 4 + look, [("DR", 0x9600000600002048, 8, 1)] + look * 3 + look[1:]):
            with self.subTest(bad=len(bad)):
                ours = self.trace(stock.events[0], *bad, stock.events[1])
                self.assertEqual(H.without_inserts(ours, stock, ship).events, ours.events)

    def test_a_ship_build_passes_with_its_insertion_and_a_plain_build_diverges_on_it(self):
        words = [li(2, 5), JR_RA, NOP]
        ours = H.Scenario("t", 0)
        stock_trace = H.run_one(image((0, words)), ours, {0: "fn_0"})
        extra = H.Trace([("CALL", "early"), ("CALL", "early")] + stock_trace.events, stock_trace.ret, stock_trace.saved, stock_trace.out, 0, None)
        with unittest.mock.patch.object(H, "run_one", lambda *a, **k: extra):
            ship = H.check(ours, image((0, words)), image((0, words)), {0: "fn_0"}, {0: 12}, stock=stock_trace, insert=("CALL early()", 2))
            plain = H.check(ours, image((0, words)), image((0, words)), {0: "fn_0"}, {0: 12}, stock=stock_trace)
        self.assertEqual((ship.status, plain.status), ("identical", "diverge"))

    def test_only_the_ship_build_is_taken_for_one(self):
        self.assertTrue(H.is_ship(b"..8ip27prom6ostype6CREDIT.."))
        self.assertFalse(H.is_ship(b"..8ip27prom4boot.."))


@unittest.skipIf(H is None, "needs unicorn")
class ModelReadTests(unittest.TestCase):
    """Model.read takes whole runs of bytes when it can; it must agree with reading one byte at a time, at every edge."""

    @staticmethod
    def one_at_a_time(m, ea, n):
        out = bytearray()
        for i in range(n):
            a = ea + i
            off = H.flash_offset(a)
            if off is not None and not (H.IMAGE_RAM and (a >> 12) in m.pages):
                out.append(m.flash[off] if off < len(m.flash) else 0 if H.IMAGE_RAM else 0xFF)
            else:
                out.append(m.page(a >> 12)[a & 0xFFF])
        return bytes(out)

    def edges(self):
        for base in H.FLASH_ALIASES[:3]:
            for at in (0, 1, 0xFF8, 0xFFF, 0x1000, H.FLASH - 0x10, H.FLASH - 1, H.FLASH, H.FLASH + 0xFFF):
                yield base + at - 4
        yield 0xFFFFFFFF80000FF8
        yield 0xFFFFFFFF80001000

    def test_read_matches_the_byte_loop_on_flash_ram_and_the_edges_between(self):
        for profile in ("ip27", "io6"):
            H.use_profile(profile)
            self.addCleanup(H.use_profile, "ip27")
            flash = bytes((i * 7 + 3) & 0xFF for i in range(0x3000))        # shorter than the window: reads past its end are erased flash, or zero in RAM
            for fill in (0, 5):
                for written in (False, True):
                    m = H.Model(H.Scenario("t", 0, fill=fill, ram=[(0xFFFFFFFF80000000, 0xFFFFFFFF80002000)]), flash)
                    if written:
                        m.write(H.KSEG1 + 0x1008, b"\xaa\xbb\xcc")
                        m.write(0xFFFFFFFF80000FFE, b"\x11\x22\x33\x44")
                    for ea in self.edges():
                        for n in (1, 2, 4, 8, 16, 0x20):
                            self.assertEqual(m.read(ea, n), self.one_at_a_time(m, ea, n), (profile, fill, written, hex(ea), n))


@unittest.skipIf(H is None, "needs unicorn")
class StockCacheTests(unittest.TestCase):
    """SGI's side of a scenario is run once and kept: the cache gives back what a run gives, and a different image, scenario or code is a different entry."""
    FUNCTIONS = "00000000 20 fn_0\n00000100 20 other\n00000200 20 data_tab\n"
    WORDS = [ADDU(2, 4, 5), JR_RA, NOP]

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="stock-cache-")
        self.addCleanup(self.dir.cleanup)
        no_gp_table(self)
        self.cache = os.path.join(self.dir.name, "cache")
        os.makedirs(self.cache)
        env = unittest.mock.patch.dict(os.environ, {"SHOJI_CACHE": self.cache, "IP27PROM_JOBS": "1"})
        env.start()
        self.addCleanup(env.stop)

    def session(self, payload=None, words=None):
        def path(name, content):
            p = os.path.join(self.dir.name, name)
            with open(p, "wb") as f:
                f.write(content if isinstance(content, bytes) else content.encode())
            return p
        words = words or self.WORDS
        sections = [(".text.fn_00000", H.KSEG1, struct.pack("<%dI" % len(words), *words))]
        return H.Session(path("p.bin", payload or image((0, self.WORDS))), path("e.elf", elf_le(sections)), path("f.txt", self.FUNCTIONS),
                         os.path.join(self.dir.name, "h.bin"))

    def scenarios(self, n=3):
        return [H.Scenario("s%d" % i, 0, args=(i, 4)) for i in range(n)]

    def stock_runs(self, session):
        """The scenario names run on SGI's image, and the patch that records them."""
        calls = []
        real = H.run_one

        def counting(img, scn, *a, **kw):
            if img is session.stock:
                calls.append(scn.name)
            return real(img, scn, *a, **kw)
        return calls, unittest.mock.patch.object(H, "run_one", counting)

    def test_a_second_run_takes_SGIs_traces_from_the_cache_and_comes_out_the_same(self):
        scns = self.scenarios()
        first = self.session()
        calls, patch = self.stock_runs(first)
        with patch:
            a = H.check_all(first, scns)
        self.assertEqual(calls, ["s0", "s1", "s2"])
        second = self.session()
        calls, patch = self.stock_runs(second)
        with patch:
            b = H.check_all(second, scns)
        self.assertEqual(calls, [])
        self.assertEqual([(o.status, o.detail, o.stock, o.ours) for o in a], [(o.status, o.detail, o.stock, o.ours) for o in b])
        self.assertEqual([o.status for o in b], ["identical"] * 3)

    def test_a_cache_directory_that_cannot_be_written_is_a_miss_not_a_failure(self):
        with unittest.mock.patch.dict(os.environ, {"SHOJI_CACHE": "/proc/no-such-cache"}):
            got = H.check_all(self.session(), self.scenarios())
        self.assertEqual([o.status for o in got], ["identical"] * 3)

    def test_a_worker_keeps_no_trace_it_has_handed_back(self):
        scns, session, held = self.scenarios(), self.session(), []

        def serial(fn, items, jobs=None, chunk=None):
            out = []
            for x in items:
                out.append(fn(x))
                held.append(len(session.stock_traces))
            return out
        with unittest.mock.patch.object(H, "pmap", serial):
            H.check_all(session, scns)
        self.assertEqual(held, [0, 0, 0])
        self.assertEqual(len(session.stock_traces), 3)      # the parent has them all once the workers are done

    def test_scenarios_that_share_a_name_keep_a_trace_each(self):
        scns = [H.Scenario("dup", 0, args=(1, 2)), H.Scenario("dup", 0, args=(5, 6)), H.Scenario("other", 0, args=(1, 1))]
        H.check_all(self.session(), scns)
        second = self.session()
        calls, patch = self.stock_runs(second)
        with patch:
            got = H.check_all(second, scns)
        self.assertEqual((calls, [o.stock.insns for o in got], [o.status for o in got]), ([], [3, 3, 3], ["identical"] * 3))
        self.assertEqual([second.stock_trace(s).ret for s in scns], [3, 11, 2])

    def test_a_different_image_or_scenario_set_is_a_different_entry(self):
        scns = self.scenarios()
        H.check_all(self.session(), scns)
        for what, session, others in (("image", self.session(payload=image((0, self.WORDS), (0x300, [1]))), scns), ("scenarios", self.session(), scns[:2])):
            calls, patch = self.stock_runs(session)
            with patch:
                H.check_all(session, others)
            self.assertEqual(len(calls), len(others), what)

    def test_the_rebuilds_side_is_never_cached_so_changed_code_over_cached_traces_still_diverges(self):
        scns = self.scenarios()
        H.check_all(self.session(), scns)
        bad = self.session(words=[ADDU(2, 4, 4), JR_RA, NOP])
        calls, patch = self.stock_runs(bad)
        with patch:
            got = H.check_all(bad, scns)
        self.assertEqual(calls, [])
        self.assertEqual([o.status for o in got], ["diverge"] * 3)

    def test_the_key_names_the_image_the_scenarios_the_functions_and_the_code_that_runs_them(self):
        fn = os.path.join(self.dir.name, "f.txt")
        with open(fn, "w") as f:
            f.write(self.FUNCTIONS)
        code = os.path.join(self.dir.name, "code")
        os.makedirs(code)
        with open(os.path.join(code, "scenarios_x.py"), "w") as f:
            f.write("A = 1\n")
        fake = types.SimpleNamespace(__file__=os.path.join(code, "scenarios_x.py"))

        def key(payload=b"p", names=("a",), functions=None, **env):
            with unittest.mock.patch.dict(sys.modules, {"scenarios_x": fake}), unittest.mock.patch.dict(os.environ, env):
                return H.stock_cache_key("ip35", payload, functions or fn, list(names), here=code)
        base = key()
        self.assertEqual(base, key())
        self.assertNotEqual(base, key(payload=b"q"))
        self.assertNotEqual(base, key(names=("a", "b")))
        self.assertNotEqual(base, key(IP24_SEED_POOL="3"))
        other = os.path.join(self.dir.name, "g.txt")
        with open(other, "w") as f:
            f.write(self.FUNCTIONS + "00000300 20 more\n")
        self.assertNotEqual(base, key(functions=other))
        with open(os.path.join(code, "scenarios_x.py"), "w") as f:
            f.write("A = 2\n")
        self.assertNotEqual(base, key())

    def test_a_run_with_the_cache_off_or_missing_keeps_nothing_and_still_runs(self):
        scns = self.scenarios(2)
        for env in ({"IP27PROM_STOCK_CACHE": "off"}, {"SHOJI_CACHE": "off"}):
            with unittest.mock.patch.dict(os.environ, env):
                s = self.session()
                calls, patch = self.stock_runs(s)
                with patch:
                    got = H.check_all(s, scns)
                self.assertEqual((calls, len(got)), (["s0", "s1"], 2))
        self.assertEqual(os.listdir(self.cache), [])

    def test_a_torn_entry_is_a_miss(self):
        scns = self.scenarios(2)
        H.check_all(self.session(), scns)
        torn = [os.path.join(root, f) for root, _, files in os.walk(self.cache) for f in files if f == "stock.pkl"]
        self.assertEqual(len(torn), 1)
        with open(torn[0], "wb") as w:
            w.write(b"torn")
        s = self.session()
        calls, patch = self.stock_runs(s)
        with patch:
            H.check_all(s, scns)
        self.assertEqual(calls, ["s0", "s1"])

    def test_each_mutation_of_a_scenario_reuses_its_one_stock_run(self):
        s = self.session(words=[i_(0x09, 4, 2, 5), JR_RA, NOP])        # addiu v0, a0, 5: one immediate to change
        scn = H.Scenario("m", 0, args=(1, 2))
        calls, patch = self.stock_runs(s)
        with patch:
            self.assertEqual(len(s.mutations(scn)), 1)
            self.assertEqual(len(s.mutations(scn)), 1)
        self.assertEqual(calls, ["m"])

    def test_the_mutation_report_counts_every_immediate_of_a_scenario_whatever_the_number_of_workers(self):
        words = [i_(0x09, 4, 2, 5), i_(0x0D, 2, 2, 3), i_(0x0F, 0, 3, 7), i_(0x0C, 2, 2, 0xFF), i_(0x0A, 2, 3, 9), i_(0x09, 29, 29, -16), JR_RA, NOP]
        scns = [H.Scenario("a", 0, args=(1, 2)), H.Scenario("b", 0, args=(3, 4))]
        reports = []
        for jobs in ("1", "4"):
            with unittest.mock.patch.dict(os.environ, {"IP27PROM_JOBS": jobs}):
                s = self.session(words=words)
                reports.append(s.mutation_report(scns))
        self.assertEqual(reports[0], reports[1])
        # five immediates change (the stack pointer's adjustment stays), and the one-at-a-time list agrees
        s = self.session(words=words)
        self.assertEqual(len(s.mutation_sites(scns[0])), 5)
        self.assertEqual(reports[0], {0: (5, sum(o.status == "diverge" for o in s.mutations(scns[0])))})

    def test_two_scenarios_of_the_same_name_in_one_session_do_not_share_a_trace(self):
        s = self.session()
        a, b = H.Scenario("same", 0, args=(1, 2)), H.Scenario("same", 0, args=(5, 6))
        self.assertEqual((s.stock_trace(a).ret, s.stock_trace(b).ret), (3, 11))


class PayloadTests(unittest.TestCase):
    """The scenarios against the user's payload and the rebuilt ELF."""

    @classmethod
    def setUpClass(cls):
        cls.payload = os.environ.get("IP27PROM_PAYLOAD")
        cls.elf = os.environ.get("IP27PROM_ELF")
        if H is None or not (cls.payload and cls.elf and os.path.exists(cls.payload) and os.path.exists(cls.elf)):
            raise unittest.SkipTest("needs IP27PROM_PAYLOAD (promkit's segments/ip27prom.bin) and IP27PROM_ELF (ip27/prom/build.sh)")
        import scenarios
        cls.scn = scenarios
        cls.work = tempfile.TemporaryDirectory(prefix="promdiff-")
        cls.addClassCleanup(cls.work.cleanup)
        # the ELF is the free layout's (build.sh's default) unless IP27PROM_LAYOUT=sgi says it is the reference one
        cls.session = H.Session(cls.payload, cls.elf, FUNCTIONS, os.path.join(cls.work.name, "hybrid.bin"), os.environ.get("IP27PROM_LAYOUT", "free") == "free")

    def test_every_scenario_passes_or_is_a_documented_divergence(self):
        bad = []
        ran = 0
        for s, o in zip(self.scn.ALL, H.check_all(self.session, self.scn.ALL)):
            ran += o.status != "skip"
            if o.status in ("diverge", "stale", "unreached"):
                bad.append("%s: %s %s" % (s.name, o.status, "; ".join(o.detail)))
        self.assertEqual(bad, [])
        self.assertGreater(ran, 0)

    def test_a_changed_constant_in_a_rebuilt_function_is_caught(self):
        # IP27PROM_MUTATION=skip or a comma list of offsets scopes a package build; CI runs all.
        only = os.environ.get("IP27PROM_MUTATION", "")
        if only == "skip":
            self.skipTest("IP27PROM_MUTATION=skip")
        want = set(self.scn.MUTATION_FUNCTIONS) & self.session.rebuilt
        if only:
            want &= {int(x, 16) for x in only.split(",")}
        report = self.session.mutation_report(self.scn.MUTATION_SCENARIOS, only=want)
        self.assertEqual(set(report), want)
        self.assertEqual([hex(f) for f, (tried, caught) in report.items() if not caught], [])


class LittleEndianPayloadTests(unittest.TestCase):
    """The scenarios of the functions a little-endian build has made byte-order clean, against SGI's payload."""

    @classmethod
    def setUpClass(cls):
        cls.payload = os.environ.get("IP27PROM_PAYLOAD")
        cls.elf = os.environ.get("IP27PROM_LE_ELF")
        cls.only = {int(x, 16) for x in os.environ.get("IP27PROM_LE_FUNCTIONS", "").split(",") if x}
        if H is None or not (cls.payload and cls.elf and cls.only and os.path.exists(cls.payload) and os.path.exists(cls.elf)):
            raise unittest.SkipTest("needs IP27PROM_PAYLOAD, IP27PROM_LE_ELF (a little-endian ip27prom.elf) and IP27PROM_LE_FUNCTIONS (hex offsets, comma separated)")
        import scenarios
        cls.scn = scenarios
        cls.work = tempfile.TemporaryDirectory(prefix="promdiff-")
        cls.addClassCleanup(cls.work.cleanup)
        cls.session = H.Session(cls.payload, cls.elf, FUNCTIONS, os.path.join(cls.work.name, "hybrid.bin"))

    def test_the_named_functions_pass_in_little_endian_mode(self):
        self.assertTrue(self.session.little)
        mine = [s for s in self.scn.ALL if s.function in self.only]
        self.assertTrue(mine)
        bad = []
        for s in mine:
            o = self.session.check(s)
            if o.status not in ("pass", "identical"):
                bad.append("%s: %s %s" % (s.name, o.status, "; ".join(o.detail)))
        self.assertEqual(bad, [])


@unittest.skipIf(H is None, "needs unicorn")
class Ip35GpTableLittleEndian(unittest.TestCase):
    """The little-endian IP35 PROM in the free layout, on SGI's payload: it needs IP35PROM_PAYLOAD and IP35PROM_LE_ELF (build.sh --order le --layout free)."""
    LOCK = 0x9200000001790010      # where the pointer in gp slot -31736 leads: the console and L1 lock word

    @classmethod
    def setUpClass(cls):
        payload, elf = os.environ.get("IP35PROM_PAYLOAD"), os.environ.get("IP35PROM_LE_ELF")
        if not (payload and elf and os.path.exists(payload) and os.path.exists(elf)):
            raise unittest.SkipTest("needs IP35PROM_PAYLOAD and IP35PROM_LE_ELF (a little-endian ip35prom.elf)")
        H.use_profile("ip35")
        cls.addClassCleanup(H.use_profile, "ip27")
        cls.work = tempfile.TemporaryDirectory(prefix="promdiff-")
        cls.addClassCleanup(cls.work.cleanup)
        cls.session = H.Session(payload, elf, os.path.join(HERE, "..", "..", "ip35", "prom", "functions.txt"), os.path.join(cls.work.name, "hybrid.bin"), True)

    def test_clear_flag_bit_finds_the_lock_through_the_gp_table_and_clears_only_its_bit(self):
        self.assertTrue(self.session.little)
        scn = H.Scenario("t", 0x5FD98, args=(16,), ret_bits=0, regs={"gp": 0xC00000001FD6F740}, dev={self.LOCK: 0xFFFFFFFFFFFFFFFF}, budget=1000)
        t = H.run_one(self.session.ours, scn, self.session.functions, True, self.session.ours_data, self.session.place)
        self.assertIsNone(t.error)
        locks = [e for e in t.events if e[0] in ("DR", "DW")]
        self.assertEqual([e[:3] for e in locks], [("DR", self.LOCK, 8), ("DW", self.LOCK, 8)])
        # events hold the big-endian value of the bytes at the address: memory keeps SGI's layout, so SGI's bit 16 is the one cleared
        self.assertEqual(locks[1][3], 0xFFFFFFFFFFFEFFFF)


if __name__ == "__main__":
    unittest.main()
