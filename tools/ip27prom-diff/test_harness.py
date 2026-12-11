"""Harness self-tests on hand-encoded code (no SGI bytes), then the scenarios against the user's payload.

    python3 -m unittest test_harness        (in the toolchain image, which has unicorn)

The payload tests skip without IP27PROM_PAYLOAD (promkit's segments/ip27prom.bin) and IP27PROM_ELF (the rebuild's
ip27prom.elf, from ip27/prom/build.sh; IP27PROM_LAYOUT=sgi if it is from --layout sgi).
"""
import os
import struct
import sys
import tempfile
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
class WorkerTests(unittest.TestCase):
    """Scenarios and mutations run over worker processes and come out as they do one after the other."""

    class Fake:
        """A session whose check and mutations answer from the scenario's name, as the real ones do from its run."""

        def check(self, scn):
            tr = H.Trace([], 0, {}, [], len(scn.name), None, folded=1)
            return H.Outcome(scn, "pass" if len(scn.name) % 2 else "identical", [scn.name], 0, tr, tr)

        def mutations(self, scn):
            return [H.Outcome(scn, "diverge" if (scn.function + at) % 3 else "pass", at=at) for at in range(4)]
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

    def test_byte_stores_land_at_their_addresses(self):
        t = self.run_le([lui(8, 0x8010), SB(8, 4, 3), SB(8, 5, 4), JR_RA, NOP], args=(0xAA, 0xBB), **self.RAM, out=[(self.BASE, 8)])
        self.assertEqual(t.out, [bytes([0, 0, 0, 0xAA, 0xBB, 0, 0, 0])])


@unittest.skipIf(H is None, "needs unicorn")
class LittleEndianSession(unittest.TestCase):
    """The ELF overlay of a little-endian rebuild, on a synthetic payload and ELF (no SGI bytes)."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="le-harness-")
        self.addCleanup(self.dir.cleanup)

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
        cls.work = tempfile.TemporaryDirectory(prefix="ip27prom-diff-")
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
        cls.work = tempfile.TemporaryDirectory(prefix="ip27prom-diff-")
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


if __name__ == "__main__":
    unittest.main()
