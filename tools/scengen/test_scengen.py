"""Tests of the scenario generator on hand-encoded routines, then, with SHOJI_BENCH, on SGI's own.

    python3 -m unittest test_scengen        (in the toolchain image, which has unicorn)

Optional: SCENGEN_WORK turns on the lifted-build positive control (builds in the toolchain container); the angr test needs angr.
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
try:
    import fuzz
    import gen
    import image as imagemod
    import inputs
    import machine
    import mips
    import scenario
    import store
    from rng import Rng
except ImportError:            # no unicorn outside the toolchain image
    machine = None

BASE = 0x81000000


def i_(op, rs, rt, imm):
    return op << 26 | rs << 21 | rt << 16 | imm & 0xFFFF


def r_(rs, rt, rd, fn, sh=0):
    return rs << 21 | rt << 16 | rd << 11 | sh << 6 | fn


V0, V1, A0, A1, A2, A3, T0, T1, T2, RA = 2, 3, 4, 5, 6, 7, 8, 9, 10, 31
NOP = 0
JR_RA = r_(RA, 0, 0, 8)
OR = lambda rd, rs, rt: r_(rs, rt, rd, 37)
ADDU = lambda rd, rs, rt: r_(rs, rt, rd, 33)
ADDIU = lambda rt, rs, v: i_(9, rs, rt, v)
LUI = lambda rt, v: i_(15, 0, rt, v)
ORI = lambda rt, rs, v: i_(13, rs, rt, v)
LW = lambda rt, rs, off: i_(35, rs, rt, off)
LBU = lambda rt, rs, off: i_(36, rs, rt, off)
SW = lambda rt, rs, off: i_(43, rs, rt, off)
SB = lambda rt, rs, off: i_(40, rs, rt, off)
BEQ = lambda rs, rt, off: i_(4, rs, rt, off)
BNE = lambda rs, rt, off: i_(5, rs, rt, off)
BNEL = lambda rs, rt, off: i_(21, rs, rt, off)
JAL = lambda target: 3 << 26 | (target >> 2) & 0x3FFFFFF


def make_image(routines):
    """An Image whose code is `routines`: {name: [words]}, laid out 0x100 apart from BASE. Returns (image, {name: address})."""
    ram = bytearray(0x100000)
    funcs, at = [], {}
    for k, (name, words) in enumerate(routines.items()):
        a = BASE + 0x100 * k
        at[name] = a
        for j, w in enumerate(words):
            ram[a - BASE + 4 * j:a - BASE + 4 * j + 4] = w.to_bytes(4, "big")
        funcs.append((a, 4 * len(words), name, 90, "test"))
    return imagemod.Image("test", BASE, 0x100000, (), BASE + 0x1000, ram, funcs, {"sha256": "0", "chips": "none"}, devices=((0x10000000, 0x20000000),)), at


# classify(a0): the byte at a0 is 0x41 -> 2, nul -> 0, anything else -> 1
STRLEN0 = [LBU(T0, A0, 0), ADDIU(T1, 0, 0x41), BEQ(T0, T1, 9), NOP, BEQ(T0, 0, 4), NOP, ADDIU(V0, 0, 1), JR_RA, NOP,
           ADDIU(V0, 0, 0), JR_RA, NOP, ADDIU(V0, 0, 2), JR_RA, NOP]
# compare(a0): returns 1 when a0 == 0x12345678, else 0
MAGIC = [LUI(T0, 0x1234), ORI(T0, T0, 0x5678), BNE(A0, T0, 4), NOP, ADDIU(V0, 0, 1), JR_RA, NOP, JR_RA, ADDIU(V0, 0, 0)]
# store(a0, a1): *a0 = a1; returns *(a0 + 4)
STORE = [SW(A1, A0, 0), LW(V0, A0, 4), JR_RA, NOP]
# dev(): reads the word at 0xBF280064 until its low bit is clear, writes 7 to 0xBF280068, returns the last word read
DEV = [LUI(T0, 0xBF28), LW(V0, T0, 0x64), i_(12, V0, T1, 1), BNE(T1, 0, -3 & 0xFFFF), NOP, ADDIU(T2, 0, 7), SW(T2, T0, 0x68), JR_RA, NOP]
# caller(a0, a1): v0 = callee(a0 + 1, a1, a0) + 5, the callee being the routine `leaf`
LEAF = [ADDU(V0, A0, A1), JR_RA, NOP]
MTC1 = lambda rt, fs: 17 << 26 | 4 << 21 | rt << 16 | fs << 11
ADD_D = lambda fd, fs, ft: 17 << 26 | 17 << 21 | ft << 16 | fs << 11 | fd << 6
# fp(a0, a1): f4/f5 = the double a1:a0, f6 = f4 + f4, v1 = 5
FPW = [MTC1(A0, 4), MTC1(A1, 5), ADD_D(6, 4, 4), ADDIU(V1, 0, 5), JR_RA, NOP]
# a load that faults in the delay slot of a taken branch
FAULTY = [BEQ(0, 0, 3), LW(V0, A0, 0), NOP, NOP, JR_RA, NOP]


@unittest.skipIf(machine is None, "needs unicorn")
class Decode(unittest.TestCase):
    def test_known_words(self):
        self.assertEqual(mips.decode(0, 0x03E00008).name, "jr")
        self.assertEqual(mips.decode(0, 0x27BDFFF8).name, "addiu")
        self.assertEqual(mips.decode(0, 0x27BDFFF8).imm, -8)
        self.assertEqual(mips.decode(0, 0).name, "nop")

    def test_arity_counts_registers_read_before_written(self):
        img, at = make_image({"leaf": LEAF})
        n, used = mips.arity(img.fetch, at["leaf"], 12)
        self.assertEqual(n, 2)

    def test_a_move_to_a_floating_point_register_reads_the_general_register_in_rt_not_rs(self):
        # dmtc1 a0, f1: the rs field holds the sub-operation (5), which is not register a1
        img, at = make_image({"f": [0x44A40800, JR_RA, NOP]})
        self.assertEqual(mips.arity(img.fetch, at["f"], 12)[0], 1)

    def test_pointer_arguments_are_the_bases_of_accesses(self):
        img, at = make_image({"store": STORE})
        cfg = mips.build_cfg(img.fetch, at["store"], 16)
        self.assertEqual(mips.pointer_args(cfg), {0})

    def test_branches_and_leaders(self):
        img, at = make_image({"magic": MAGIC})
        cfg = mips.build_cfg(img.fetch, at["magic"], 4 * len(MAGIC))
        self.assertEqual(cfg.branches, [at["magic"] + 8])
        self.assertIn(at["magic"] + 28, cfg.leaders)

    def test_globals_follow_a_built_constant(self):
        words = [LUI(T0, 0x8106), ADDIU(T0, T0, 0x20), LW(V0, T0, 4), JR_RA, NOP]
        img, at = make_image({"g": words})
        cfg = mips.build_cfg(img.fetch, at["g"], 20)
        refs = mips.global_refs(cfg, lambda ea: ea >= 0x81060000)
        self.assertEqual([r[0] for r in refs], [0x81060024])


BASE64 = 0xC00000001FC00000
DADDU = lambda rd, rs, rt: r_(rs, rt, rd, 45)
SD = lambda rt, rs, off: i_(63, rs, rt, off)
LD = lambda rt, rs, off: i_(55, rs, rt, off)


def make_image64(routines):
    """The same for an n64 image (a0-a7, 64-bit registers) linked in xkseg, which the harness reaches through a TLB entry."""
    img, at = make_image(routines)
    ram = img.ram
    funcs = [(BASE64 + a - BASE, s, n, c, g) for a, s, n, c, g in img.functions]
    return imagemod.Image("test64", BASE64, 0x100000, (), BASE64 + 0x1000, ram, funcs, img.source, abi="n64", family="ip27",
                          devices=((0x10000000, 0x40000000),), tlb_pa=imagemod.TLB_PA + (BASE64 & 0x1FFFFFF)), {n: BASE64 + a - BASE for n, a in at.items()}


def _prog(*names):
    table = {"strlen0": STRLEN0, "magic": MAGIC, "store": STORE, "dev": DEV, "leaf": LEAF, "faulty": FAULTY, "clean": [ADDIU(V0, 0, 9), ADDIU(T0, 0, 1), JR_RA, NOP],
             "caller": [ADDIU(29, 29, -8), SW(RA, 29, 4), JAL(BASE + 0x100 * 4), ADDIU(A0, A0, 1), ADDIU(V0, V0, 5), LW(RA, 29, 4), JR_RA, ADDIU(29, 29, 8)]}
    order = ("strlen0", "magic", "store", "dev", "leaf", "caller", "faulty", "clean")    # fixed: "caller" calls the routine at slot 4
    return make_image({n: table[n] for n in order if n in names or n == "leaf"})


@unittest.skipIf(machine is None, "needs unicorn")
class Engine(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.img, cls.at = _prog("strlen0", "magic", "store", "dev", "caller", "faulty", "clean")
        cls.m = machine.Machine(cls.img)

    def go(self, name, inp, budget=20000):
        ctx = fuzz.make_ctx(self.img, self.at[name], {})
        return fuzz.execute(self.m, ctx, inp, budget)

    def test_return_value_follows_the_path(self):
        for byte, want in ((0, 0), (0x78, 1), (0x41, 2)):
            inp = inputs.Input(args=[0x80200100, 0, 0, 0])
            inp.arena[0x100] = byte
            res, cov = self.go("strlen0", inp)
            self.assertEqual((res.end, res.v0, res.events), ("return", want, []))

    def test_stores_are_events_and_loads_see_the_arena(self):
        inp = inputs.Input(args=[0x80200200, 0x01020304, 0, 0])
        inp.arena[0x204:0x208] = b"\x0a\x0b\x0c\x0d"
        res, cov = self.go("store", inp)
        self.assertEqual(res.events, [("M", 0x80200200, b"\x01\x02\x03\x04")])
        self.assertEqual(res.v0, 0x0A0B0C0D)

    def test_device_reads_are_scripted_and_both_directions_logged(self):
        res, cov = self.go("dev", inputs.Input(dev=[0x3, 0x1, 0x0]))
        self.assertEqual(res.end, "return")
        self.assertEqual([int.from_bytes(e[2], "big") for e in res.events if e[0] == "R"], [3, 1, 0])
        self.assertEqual([e for e in res.events if e[0] == "W"], [("W", 0x1F280068, (7).to_bytes(4, "big"))])
        self.assertEqual(res.v0, 0)

    def test_a_device_read_can_depend_on_the_writes_before_it(self):
        # status, command, status: the second status read, on the same register, follows a write to a different one
        status = 0x1F280064
        img, at = make_image({"cmd": [LUI(T0, 0xBF28), LW(V0, T0, 0x64), ADDIU(T2, 0, 7), SW(T2, T0, 0x68), LW(V1, T0, 0x64), ADDU(V0, V0, V1), JR_RA, NOP]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["cmd"], {}), inputs.Input(devat={status: {0: [1], 1: [0x20]}}))
        self.assertEqual((res.end, res.v0), ("return", 0x21))
        self.assertEqual([e[0] for e in res.events], ["R", "W", "R"])
        self.assertEqual(fuzz.devlog(res.events), ((status, 0, 0), (status, 1, 0)))

    def test_call_is_stubbed_and_logs_only_the_arguments_the_callee_reads(self):
        inp = inputs.Input(args=[10, 20, 30, 40], calls={self.at["leaf"]: [(100, 0)]})
        res, cov = self.go("caller", inp)
        self.assertEqual(res.events, [("C", self.at["leaf"], 11, 20, None, None)])
        self.assertEqual(res.v0, 105)

    def test_a_call_through_a_table_is_stubbed_like_a_jal(self):
        # t9 is loaded from a word in the image's data: no jal names the callee, so only the call's target address says what it is
        table = 0x7000
        img, at = make_image({"leaf": LEAF, "via": [ADDIU(29, 29, -8), SW(RA, 29, 4), LUI(T0, 0x8100), LW(25, T0, table), r_(25, 0, RA, 9), ADDIU(A0, A0, 1),
                                                    LW(RA, 29, 4), JR_RA, ADDIU(29, 29, 8)]})
        img.ram[table:table + 4] = at["leaf"].to_bytes(4, "big")
        inp = inputs.Input(args=[10, 20, 0, 0], calls={at["leaf"]: [(100, 0)]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["via"], {}), inp)
        self.assertEqual((res.end, res.v0), ("return", 100))
        self.assertEqual(res.events, [("C", at["leaf"], 11, 20, None, None)])

    def test_a_call_through_a_table_to_code_nothing_lists_is_stubbed_too(self):
        # the table names an address the function list does not know (no entry, no jal reaches it): it must still be a call, not an escape
        table, ghost = 0x7000, 0x700
        img, at = make_image({"via": [ADDIU(29, 29, -8), SW(RA, 29, 4), LUI(T0, 0x8100), LW(25, T0, table), r_(25, 0, RA, 9), ADDIU(A0, A0, 1),
                                      LW(RA, 29, 4), JR_RA, ADDIU(29, 29, 8)]})
        img.ram[table:table + 4] = (BASE + ghost).to_bytes(4, "big")
        img.ram[ghost:ghost + 12] = b"".join(w.to_bytes(4, "big") for w in (ADDIU(V0, 0, 7), JR_RA, NOP))
        inp = inputs.Input(args=[10, 20, 0, 0], calls={BASE + ghost: [(100, 0)]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["via"], {}), inp)
        self.assertEqual((res.end, res.v0), ("return", 100))
        self.assertEqual(res.events[0][:2], ("C", BASE + ghost))

    def test_what_a_routine_leaves_behind_a_pointer_it_passes_is_compared(self):
        # a1 goes into the frame and the frame's address to the callee: the stub reads nothing, so only the bytes at the pointer show it
        img, at = make_image({"leaf": [ADDIU(V0, A0, 0), JR_RA, NOP], "fill": [ADDIU(29, 29, -32), SW(RA, 29, 28), SW(A1, 29, 16), JAL(BASE), ADDIU(A0, 29, 16), LW(RA, 29, 28),
                                                     JR_RA, ADDIU(29, 29, 32)]})
        m = machine.Machine(img)
        ctx = fuzz.make_ctx(img, at["fill"], {})
        a = fuzz.execute(m, ctx, inputs.Input(args=[0, 0x11, 0, 0]))[0].events
        b = fuzz.execute(m, ctx, inputs.Input(args=[0, 0x22, 0, 0]))[0].events
        self.assertEqual([e[:3] for e in a], [("C", BASE, machine.SP0 - 16), ("P", BASE, 0)])
        self.assertEqual((a[1][3][:4], b[1][3][:4]), (b"\0\0\0\x11", b"\0\0\0\x22"))
        m.ptr_bytes = 0
        self.assertEqual(fuzz.execute(m, ctx, inputs.Input(args=[0, 0x11, 0, 0]))[0].events, fuzz.execute(m, ctx, inputs.Input(args=[0, 0x22, 0, 0]))[0].events)

    def test_the_registers_a_prologue_spills_are_not_part_of_what_a_callee_sees(self):
        # ra and the callee-saved registers go into the frame by every compiler; a rebuild keeps them in its own state, so those words are blanked
        img, at = make_image({"leaf": [ADDIU(V0, A0, 0), JR_RA, NOP], "spill": [ADDIU(29, 29, -32), SW(RA, 29, 28), SW(16, 29, 16), SW(A1, 29, 20), JAL(BASE),
                                                                              ADDIU(A0, 29, 16), LW(RA, 29, 28), JR_RA, ADDIU(29, 29, 32)]})
        ev = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["spill"], {}), inputs.Input(args=[0, 0x1234, 0, 0]))[0].events
        self.assertEqual(ev[1][3][:16], bytes(4) + (0x1234).to_bytes(4, "big") + bytes(8))

    def test_spilled_words_are_found_where_memory_aligns_them_not_where_the_pointer_starts(self):
        # the pointer is 4 bytes past the first spill, on the 8-byte n64 words: ra is at offset 4 of what the callee is shown
        img, at = make_image64({"leaf": [ADDIU(V0, A0, 0), JR_RA, NOP], "spill": [ADDIU(29, 29, -32), SD(RA, 29, 24), SD(A1, 29, 16), JAL(BASE64),
                                                                                 ADDIU(A0, 29, 20), LD(RA, 29, 24), JR_RA, ADDIU(29, 29, 32)]})
        ev = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["spill"], {}), inputs.Input(args=[0, 0x1234, 0, 0]))[0].events
        self.assertEqual(ev[1][3][:12], (0x1234).to_bytes(4, "big") + bytes(8))

    def test_a_spill_cut_by_the_end_of_what_a_callee_is_shown_is_blanked_too(self):
        # the pointer is 4 bytes below the frame: the 32 bytes shown end halfway through the doubleword that holds ra
        img, at = make_image64({"leaf": [ADDIU(V0, A0, 0), JR_RA, NOP], "spill": [ADDIU(29, 29, -32), SD(RA, 29, 24), JAL(BASE64), ADDIU(A0, 29, -4),
                                                                                 LD(RA, 29, 24), JR_RA, ADDIU(29, 29, 32)]})
        ev = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["spill"], {}), inputs.Input(args=[0, 0, 0, 0]))[0].events
        self.assertEqual(ev[1][3], bytes(32))

    def test_a_run_that_divides_by_zero_and_returns_is_not_kept(self):
        # HI and LO are unpredictable there: what Unicorn leaves is nothing a rebuild should have to copy
        img, at = make_image({"quot": [r_(A0, A1, 0, 26), r_(0, 0, V0, 18), JR_RA, NOP]})
        m, ctx = machine.Machine(img), fuzz.make_ctx(img, at["quot"], {})
        self.assertEqual(fuzz.execute(m, ctx, inputs.Input(args=[7, 2, 0, 0]))[0].end, "return")
        self.assertEqual(fuzz.execute(m, ctx, inputs.Input(args=[7, 0, 0, 0]))[0].end, "div0")

    def test_a_divide_by_zero_trap_after_the_quotient_was_used_is_not_kept_either(self):
        # divu a0, a1; mflo v0; sw v0, 0(a2); bnez a1, +2; nop; break 7; jr ra
        img, at = make_image({"chk": [r_(A0, A1, 0, 27), r_(0, 0, V0, 18), SW(V0, A2, 0), BNE(A1, 0, 2), NOP, 7 << 6 | 13, JR_RA, NOP]})
        m, ctx = machine.Machine(img), fuzz.make_ctx(img, at["chk"], {})
        self.assertEqual(fuzz.execute(m, ctx, inputs.Input(args=[7, 2, 0x80200100, 0]))[0].end, "return")
        self.assertEqual(fuzz.execute(m, ctx, inputs.Input(args=[7, 0, 0x80200100, 0]))[0].end, "div0")

    def test_a_delay_slot_in_the_next_routine_is_not_a_call_of_it_even_when_something_calls_that_routine(self):
        # a ends in `jr ra` whose delay slot is b's first word; c calls b
        img, at = make_image({"a": [ADDIU(V0, 0, 1)] + [NOP] * 62 + [JR_RA], "b": [ADDIU(V0, 0, 7), JR_RA, NOP], "c": [JAL(BASE + 0x100), NOP, JR_RA, NOP]})
        res = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["a"], {}), inputs.Input(args=[0, 0, 0, 0]))[0]
        self.assertEqual((res.end, res.v0, res.events), ("return", 7, []))

    def test_a_jump_into_a_routine_nothing_calls_runs_it_as_part_of_this_one(self):
        # recomp inlines the target of a jump when no jal calls it, and makes it a tail call when one does: the run must do the same
        J = lambda t: 2 << 26 | (t >> 2) & 0x3FFFFFF
        img, at = make_image({"piece": [ADDIU(V0, 0, 5), JR_RA, NOP], "shared": [ADDIU(V0, 0, 6), JR_RA, NOP], "a": [J(BASE), NOP], "b": [J(BASE + 0x100), NOP],
                              "caller": [ADDIU(29, 29, -8), SW(RA, 29, 4), JAL(BASE + 0x100), NOP, LW(RA, 29, 4), JR_RA, ADDIU(29, 29, 8)]})
        m = machine.Machine(img)
        res, _ = fuzz.execute(m, fuzz.make_ctx(img, at["a"], {}), inputs.Input())
        self.assertEqual((res.end, res.v0, res.events), ("return", 5, []))
        res, _ = fuzz.execute(m, fuzz.make_ctx(img, at["b"], {}), inputs.Input())
        self.assertEqual((res.end, [e[:2] for e in res.events]), ("return", [("C", at["shared"])]))

    def test_a_patch_of_the_image_that_runs_off_mapped_memory_is_not_an_error(self):
        # a built constant that looks like an address, 4 bytes below the end of low memory, with a doubleword to put there
        img, at = make_image({"clean": [ADDIU(V0, 0, 9), JR_RA, NOP]})
        inp = inputs.Input(fw={0x8000FFFC: bytes(8)})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["clean"], {}), inp)
        self.assertEqual((res.end, res.v0), ("return", 9))

    def test_coprocessor_state_one_run_leaves_is_not_there_for_the_next(self):
        # TagLo (cp0 register 28) holds what the last mtc0 wrote: a routine that reads it must see the reset value, not the previous run's
        img, at = make_image({"set": [0x40800000 | A0 << 16 | 28 << 11, JR_RA, NOP], "get": [0x40000000 | V0 << 16 | 28 << 11, JR_RA, NOP]})
        m = machine.Machine(img)
        fuzz.execute(m, fuzz.make_ctx(img, at["set"], {}), inputs.Input(args=[0x1234, 0, 0, 0]))
        res, _ = fuzz.execute(m, fuzz.make_ctx(img, at["get"], {}), inputs.Input())
        self.assertEqual(res.v0, 0)

    def test_floating_point_registers_one_run_leaves_are_not_there_for_the_next(self):
        # dmtc1 a0,$f1 then dmfc1 v0,$f1: the register file is core state too
        img, at = make_image({"set": [0x44A00000 | A0 << 16 | 1 << 11, JR_RA, NOP], "get": [0x44200000 | V0 << 16 | 1 << 11, JR_RA, NOP]})
        m = machine.Machine(img)
        fuzz.execute(m, fuzz.make_ctx(img, at["set"], {}), inputs.Input(args=[0x1234, 0, 0, 0]))
        res, _ = fuzz.execute(m, fuzz.make_ctx(img, at["get"], {}), inputs.Input())
        self.assertEqual(res.v0, 0)

    def test_an_o32_routine_sees_the_paired_floating_point_registers(self):
        # dmtc1 a0,$f0 then mfc1 v0,$f1: with Status.FR clear (o32 code) $f1 is the upper half of the double in $f0
        img, at = make_image({"pair": [0x44A00000 | A0 << 16, 0x44000000 | V0 << 16 | 1 << 11, JR_RA, NOP]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["pair"], {}), inputs.Input(args=[0x80000000, 0, 0, 0]))
        self.assertEqual(res.v0, 0xFFFFFFFF)

    def test_a_routine_may_read_its_callers_stack_well_above_sp(self):
        # an n64 routine with many arguments reads them at sp+0x1C8 and beyond; that is mapped and zero, not a fault
        img, at = make_image({"deep": [LW(V0, 29, 0x400), JR_RA, NOP]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["deep"], {}), inputs.Input())
        self.assertEqual((res.end, res.v0), ("return", 0))

    def test_a_trap_is_a_recorded_end_not_a_failed_run(self):
        # teq a0,zero traps when a0 is 0; SGI's routine then ends in the trap, and a rebuild must trap there too
        img, at = make_image({"teq": [0x00000034 | A0 << 21, ADDIU(V0, 0, 7), JR_RA, NOP]})
        m, ctx = machine.Machine(img), fuzz.make_ctx(img, at["teq"], {})
        res, _ = fuzz.execute(m, ctx, inputs.Input(args=[0, 0, 0, 0]))
        self.assertEqual((res.end, res.clean, res.events[-1]), ("trap", True, ("X", "trap")))
        res, _ = fuzz.execute(m, ctx, inputs.Input(args=[1, 0, 0, 0]))
        self.assertEqual((res.end, res.v0), ("return", 7))

    def test_a_scenario_that_ends_in_a_trap_compares_the_events_up_to_it(self):
        exp = {"end": "trap", "v0": None, "saved": {16: 1}, "events": [("X", "trap")]}
        trapped = machine.Result("trap", 5, 0, {16: 99}, [("X", "trap")])      # a rebuild's registers at a trap are its own locals
        self.assertEqual(scenario.differences(exp, trapped), [])
        self.assertEqual(scenario.differences(exp, machine.Result("return", 0, 0, {16: 1}, [])), ["end", "events"])
        self.assertEqual(scenario.classify(exp, trapped), [])

    def test_the_core_a_coprocessor_routine_used_is_not_handed_to_the_next_routine(self):
        # its last run's TLB entries and registers would otherwise decide what an ordinary routine's wild pointer reads
        img, at = make_image({"set": [0x40800000 | A0 << 16 | 28 << 11, JR_RA, NOP]})
        m = machine.Machine(img)
        used = m.mu
        fuzz.execute(m, fuzz.make_ctx(img, at["set"], {}), inputs.Input(args=[0x1234, 0, 0, 0]))
        self.assertIsNot(m.mu, used)

    def test_an_argument_the_routine_never_set_is_not_recorded(self):
        # leaf reads a0 and a1; a routine that sets a0 only passes a leftover a1, which a rebuild need not reproduce
        img, at = make_image({"leaf": LEAF, "half": [ADDIU(29, 29, -8), SW(RA, 29, 4), ADDIU(T0, 0, 3), ADDU(V0, V0, V0), JAL(BASE), ADDIU(5, 0, 4),
                                                     LW(RA, 29, 4), JR_RA, ADDIU(29, 29, 8)]})
        m = machine.Machine(img)
        ctx = fuzz.make_ctx(img, at["half"], {})
        # a1 is set in the delay slot, a0 comes in as an argument: both defined; then a call that sets only a0
        res, _ = fuzz.execute(m, ctx, inputs.Input(args=[7, 8, 0, 0]))
        self.assertEqual(res.events, [("C", BASE, 7, 4, None, None)])
        img2, at2 = make_image({"leaf": LEAF, "calls_twice": [ADDIU(29, 29, -8), SW(RA, 29, 4), JAL(BASE), NOP, JAL(BASE), ADDIU(4, 0, 1), LW(RA, 29, 4),
                                                              JR_RA, ADDIU(29, 29, 8)]})
        res, _ = fuzz.execute(machine.Machine(img2), fuzz.make_ctx(img2, at2["calls_twice"], {}), inputs.Input(args=[7, 8, 0, 0]))
        # after the first call a1 is unspecified, so the second call records only the a0 it set
        self.assertEqual(res.events, [("C", BASE, 7, 8, None, None), ("C", BASE, 1, None, None, None)])

    def test_v0_is_recorded_only_when_the_routine_set_it(self):
        img, at = make_image({"nothing": [JR_RA, NOP], "sets": [JR_RA, ADDIU(V0, 0, 5)]})
        m = machine.Machine(img)
        r1, _ = fuzz.execute(m, fuzz.make_ctx(img, at["nothing"], {}), inputs.Input())
        r2, _ = fuzz.execute(m, fuzz.make_ctx(img, at["sets"], {}), inputs.Input())
        self.assertEqual((r1.v0_set, r2.v0_set, r2.v0), (False, True, 5))
        self.assertIsNone(scenario.expect_json(r1, machine.entry_saved(img))["v0"])

    def test_a_fault_ends_the_run_and_is_an_event(self):
        res, cov = self.go("store", inputs.Input(args=[0x10, 1, 0, 0]))
        self.assertTrue(res.end.startswith("fault"))
        self.assertEqual(res.events[-1][0], "X")

    def test_a_fault_in_a_delay_slot_does_not_poison_the_next_run(self):
        # the core keeps the pending branch of a run that stopped in a delay slot; the next run's first instruction would be taken as the slot
        bad = inputs.Input(args=[0x10, 0, 0, 0])
        clean = inputs.Input(args=[0x80200100, 0, 0, 0])
        a, _ = self.go("faulty", bad)
        self.assertTrue(a.end.startswith("fault"))
        for _ in range(3):
            b, _ = self.go("clean", clean)
            self.assertEqual((b.end, b.v0, b.insns), ("return", 9, 4))
            self.assertEqual(self.go("faulty", bad)[0].end, a.end)

    def test_without_unsticking_the_poison_is_there(self):
        # the positive control of the test above
        bad = inputs.Input(args=[0x10, 0, 0, 0])
        clean = inputs.Input(args=[0x80200100, 0, 0, 0])
        saved = machine.Machine._unstick
        machine.Machine._unstick = lambda self: None
        try:
            self.go("faulty", bad)
            b, _ = self.go("clean", clean)
        finally:
            machine.Machine._unstick = saved
            self.m._unstick()
        self.assertNotEqual((b.end, b.insns), ("return", 4))

    def test_budget_ends_a_loop(self):
        img, at = make_image({"spin": [BEQ(0, 0, -1 & 0xFFFF), NOP, JR_RA, NOP]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["spin"], {}), inputs.Input(), 200)
        self.assertEqual(res.end, "budget")


@unittest.skipIf(machine is None, "needs unicorn")
class Compare(unittest.TestCase):
    def test_a_pointer_the_recorded_call_never_set_is_not_followed(self):
        # the rebuild's registers hold leftovers the SGI run left undefined (None): a leftover that happens to point at the frame adds a P event
        exp = [("C", 8, 5, None, None, None)]
        got = [("C", 8, 5, 0x7FFF0000, None, None), ("P", 8, 1, bytes(32))]
        self.assertTrue(scenario.same_events(exp, got))
        self.assertEqual(scenario.classify({"end": "return", "v0": None, "saved": {}, "events": exp}, type("R", (), dict(end="return", v0=0, saved={}, events=got))), [])

    def test_a_pointer_the_recorded_call_set_is_followed(self):
        exp = [("C", 8, 5, 0x7FFF0000, None, None), ("P", 8, 1, bytes(32))]
        got = [("C", 8, 5, 0x7FFF0000, None, None), ("P", 8, 1, b"\1" + bytes(31))]
        self.assertFalse(scenario.same_events(exp, got))


@unittest.skipIf(machine is None, "needs unicorn")
class N64(unittest.TestCase):
    A = 0xFFFFFFFF80200100

    def test_registers_are_64_bits_and_a4_to_a7_are_arguments(self):
        # v0 = a0 + a7; *a1 = a4
        img, at = make_image64({"wide": [DADDU(V0, A0, 11), SD(8, A1, 0), JR_RA, NOP]})
        inp = inputs.Input(args=[0x1FFFFFFFF, self.A, 0, 0, 0x1122334455667788, 0, 0, 0x100000001])
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["wide"], {}), inp)
        self.assertEqual((res.end, res.v0), ("return", 0x3_0000_0000))
        self.assertEqual(res.events, [("M", self.A, bytes.fromhex("1122334455667788"))])

    def test_a_call_logs_the_arguments_the_callee_reads_from_a4_up(self):
        img, at = make_image64({"leaf": [DADDU(V0, 8, 11), JR_RA, NOP],
                                "caller": [ADDIU(29, 29, -16), SD(RA, 29, 8), JAL(BASE64), NOP, LD(RA, 29, 8), JR_RA, ADDIU(29, 29, 16)]})
        inp = inputs.Input(args=[0, 0, 0, 0, 5, 6, 7, 9], calls={BASE64: [(100, 0)]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["caller"], {}), inp)
        self.assertEqual((res.end, res.v0), ("return", 100))
        self.assertEqual(res.events, [("C", BASE64, 0, 0, 0, 0, 5, 6, 7, 9)])


class FakeBuild(machine.Lifted if machine else object):
    """A stand-in for a lifted ELF: its sections and entry symbols, with no ELF file."""

    def __init__(self, sections, sym, order="be"):
        self.sections, self.sym, self.order, self.path = sections, sym, order, ""


@unittest.skipIf(machine is None, "needs unicorn")
class LiftedN64(unittest.TestCase):
    def test_a_lifted_build_reaches_its_own_data_by_the_zero_extended_address_the_compiler_uses(self):
        # an n64 build is linked below 2 GiB, so its code spells its statics as 0x0000_0000_82xx_xxxx: xuseg, which only a TLB entry maps
        img, at = make_image64({"leaf": [JR_RA, NOP]})
        words = machine.li64(V0, 0x82001000) + [ORI(T0, 0, 0x55), SD(T0, V0, 0), JR_RA, NOP]
        code = b"".join(w.to_bytes(4, "big") for w in words)
        build = FakeBuild([(0x82000000, code, False), (0x82001000, bytes(0x100), True)], {"e_%016x" % at["leaf"]: 0x82000000})
        m = machine.Machine(img, build)
        res = m.run_lifted(inputs.Input(), at["leaf"], {})
        self.assertEqual(res.end, "return")
        self.assertEqual(bytes(m.mu.mem_read(machine.phys(0x82001000), 8)), (0x55).to_bytes(8, "big"))


    def test_a_lifted_routine_starts_with_the_return_address_sgi_s_does(self):
        # a routine that spills ra into its frame shows the spill to a callee that is handed a pointer to it: both sides must hold the same word
        img, at = make_image64({"leaf": [JR_RA, NOP]})
        words = machine.li64(V0, 0x82001000) + [LD(T0, A0, 31 * 8), SD(T0, V0, 0), JR_RA, NOP]
        build = FakeBuild([(0x82000000, b"".join(w.to_bytes(4, "big") for w in words), False), (0x82001000, bytes(0x100), True)],
                          {"e_%016x" % at["leaf"]: 0x82000000})
        m = machine.Machine(img, build)
        self.assertEqual(m.run_lifted(inputs.Input(), at["leaf"], {}).end, "return")
        self.assertEqual(int.from_bytes(m.mu.mem_read(machine.phys(0x82001000), 8), "big"), m.kva(machine.SENTINEL))


@unittest.skipIf(machine is None, "needs unicorn")
class Recursion(unittest.TestCase):
    def test_a_routine_that_calls_itself_is_not_given_a_stub_for_itself(self):
        # sum_down(a0): a0 == 0 ? 0 : a0 + sum_down(a0 - 1)
        words = [ADDIU(29, 29, -24), SW(RA, 29, 20), SW(16, 29, 16), BEQ(A0, 0, 6), ADDU(V0, 0, 0), ADDU(16, A0, 0), JAL(BASE), ADDIU(A0, A0, -1 & 0xFFFF),
                 ADDU(V0, V0, 16), LW(16, 29, 16), LW(RA, 29, 20), JR_RA, ADDIU(29, 29, 24)]
        img, at = make_image({"sum_down": words})
        ctx = fuzz.make_ctx(img, at["sum_down"], {})
        self.assertNotIn(at["sum_down"], ctx.stubs)
        res, _ = fuzz.execute(machine.Machine(img), ctx, inputs.Input(args=[4, 0, 0, 0]))
        self.assertEqual((res.end, res.v0, [e for e in res.events if e[0] == "C"]), ("return", 10, []))


@unittest.skipIf(machine is None, "needs unicorn")
class HubSpace(unittest.TestCase):
    """An n64 image's hub registers sit at physical addresses of 2^56 and up, which stock Unicorn cannot address."""
    HUB = 0x9200000001000020

    def image(self):
        img, at = make_image64({"hubread": [LD(V0, A0, 0), JR_RA, NOP]})
        img.devices = ((0x10000000, 0x20000000), imagemod.UNCACHED_SPACES)
        return img, at

    @unittest.skipIf(os.environ.get("LIBUNICORN_PATH"), "a patched Unicorn is in use")
    def test_stock_unicorn_is_refused_for_an_image_that_needs_the_hubs(self):
        machine._PATCHED.clear()
        with self.assertRaises(SystemExit):
            machine.Machine(self.image()[0])

    @unittest.skipUnless(os.environ.get("LIBUNICORN_PATH"), "needs the patched Unicorn (tools/scengen/unicorn)")
    def test_a_hub_register_read_is_a_scripted_device_read(self):
        img, at = self.image()
        m = machine.Machine(img)
        res = m.run_sgi(inputs.Input(args=[self.HUB] + [0] * 7, dev=[0x11111111, 0x22222222]), at["hubread"], 16, {}, 100)
        self.assertEqual((res.end, res.v0), ("return", 0x1111111122222222))      # Unicorn serves an 8-byte load as two 4-byte device reads
        self.assertEqual([e[:2] for e in res.events], [("R", 0x0200000001000020), ("R", 0x0200000001000024)])


@unittest.skipIf(machine is None, "needs unicorn")
class LiftedNeverRunsSgiBytes(unittest.TestCase):
    JALR_AT_1 = 0x0020F809

    def build(self, img, at, enter):
        """A build whose routine is `enter` (words), with the call-out trampoline's jalr at a symbol of its own."""
        words = [0x03E04025] + enter + [0x01000008, 0]       # or t0, ra, zero ... jr t0
        return FakeBuild([(0x82000000, b"".join(w.to_bytes(4, "big") for w in words), False)],
                         {"e_%016x" % at["leaf"]: 0x82000000, "guest_call_raw": 0x82000004})

    def test_a_call_into_the_image_through_the_trampoline_is_a_stubbed_call(self):
        img, at = make_image64({"leaf": [JR_RA, NOP], "other": [JR_RA, NOP]})
        m = machine.Machine(img, self.build(img, at, machine.li64(1, at["other"]) + [self.JALR_AT_1, 0]))
        res = m.run_lifted(inputs.Input(), at["leaf"], {at["other"]: machine.StubSpec(0)})
        self.assertEqual(res.end, "return")
        self.assertEqual([e[:2] for e in res.events], [("C", at["other"])])

    def test_a_jump_into_the_image_that_is_not_that_call_is_sgi_code_running(self):
        img, at = make_image64({"leaf": [JR_RA, NOP], "other": [JR_RA, NOP]})
        m = machine.Machine(img, self.build(img, at, machine.li64(1, at["other"]) + [0x00200008, 0]))      # jr at
        res = m.run_lifted(inputs.Input(), at["leaf"], {at["other"]: machine.StubSpec(0)})
        self.assertEqual(res.end, "sgi-fetch")
        self.assertIn("sgi fetch", scenario.classify({"end": "return", "v0": None, "saved": {}, "events": []}, res))


@unittest.skipIf(machine is None, "needs unicorn")
class Coverage(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.img, cls.at = _prog("strlen0", "magic", "store", "dev")
        cls.m = machine.Machine(cls.img)

    def ctx(self, name):
        return fuzz.make_ctx(self.img, self.at[name], {})

    def test_branch_outcomes_are_recorded_both_ways(self):
        ctx = self.ctx("magic")
        _, cov = fuzz.execute(self.m, ctx, inputs.Input(args=[1, 0, 0, 0]))
        self.assertEqual({t for _, t in cov.branches}, {True})
        _, cov = fuzz.execute(self.m, ctx, inputs.Input(args=[0x12345678, 0, 0, 0]))
        self.assertEqual({t for _, t in cov.branches}, {False})

    def test_compare_operands_are_recorded(self):
        _, cov = fuzz.execute(self.m, self.ctx("magic"), inputs.Input(args=[1, 0, 0, 0]))
        self.assertIn((1, 0x12345678), cov.cmps)

    def test_fuzzing_reaches_the_constant_branch(self):
        ctx = self.ctx("magic")
        ents, n = fuzz.campaign(self.m, ctx, 1, 300, 200)
        self.assertEqual({e.result.v0 for e in ents if e.clean}, {0, 1})

    def test_a_pointer_argument_reaches_every_path(self):
        ctx = self.ctx("strlen0")
        ents, n = fuzz.campaign(self.m, ctx, 3, 400, 250)
        chosen = fuzz.select(ents)
        self.assertEqual(set().union(*[e.feats for e in chosen]), set(ctx.cfg.insns) | {("b", a, t) for a in ctx.cfg.branches for t in (False, True)})
        self.assertEqual({e.result.v0 for e in chosen}, {0, 1, 2})

    def test_a_device_poll_ends_when_the_script_clears_the_bit(self):
        ents, n = fuzz.campaign(self.m, self.ctx("dev"), 1, 200, 150)
        self.assertTrue(any(e.clean and len([x for x in e.result.events if x[0] == "R"]) > 1 for e in ents))

    def test_selection_keeps_clean_runs_only_and_few(self):
        ents, n = fuzz.campaign(self.m, self.ctx("strlen0"), 3, 400, 250)
        chosen = fuzz.select(ents)
        self.assertTrue(chosen and all(e.clean for e in chosen))
        self.assertLessEqual(len(chosen), 6)

    def test_minimized_input_keeps_the_outcome_and_drops_unread_arena(self):
        ctx = self.ctx("strlen0")
        inp = inputs.Input(args=[0x80200100, 0, 0, 0])
        inp.arena[0x100] = 0x41
        inp.arena[0x1000:0x1100] = bytes(range(256))
        res, cov = fuzz.execute(self.m, ctx, inp)
        e = fuzz.Entry(inp, res, cov, fuzz.features(cov), True, frozenset(cov.reads))
        small, mem, res2 = fuzz.minimize(self.m, ctx, e)
        self.assertEqual((res2.v0, res2.events), (res.v0, res.events))
        self.assertEqual(sum(len(b) for _, b in mem), 8)
        self.assertEqual(bytes(small.arena[0x1000:0x1100]), bytes(0x100))


@unittest.skipIf(machine is None or not __import__("symbolic").available(), "needs unicorn and angr")
class Symbolic(unittest.TestCase):
    def test_a_path_search_solves_for_the_magic_constant(self):
        import symbolic
        img, at = _prog("magic")
        ctx = fuzz.make_ctx(img, at["magic"], {})
        m = machine.Machine(img)
        res, cov = fuzz.execute(m, ctx, inputs.Input(args=[1, 0, 0, 0]))
        e = fuzz.Entry(inputs.Input(args=[1, 0, 0, 0]), res, cov, fuzz.features(cov), True, frozenset(cov.reads))
        found = symbolic.paths(img, ctx, [e], 20)
        self.assertIn(0x12345678, {i.args[0] for i in found})


@unittest.skipIf(machine is None, "needs unicorn")
class Files(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.img, cls.at = _prog("strlen0", "magic", "store", "dev", "caller")
        gen._G.update(image=cls.img, machine=machine.Machine(cls.img), arity={})

    def file(self, name):
        return gen.generate_routine(self.at[name], max_execs=250, patience=150)

    def test_a_file_replays_to_its_recorded_outcomes_and_survives_json(self):
        for name in ("strlen0", "magic", "store", "dev", "caller"):
            f = json.loads(json.dumps(self.file(name)))
            self.assertGreaterEqual(len([s for s in f["scenarios"] if s["set"] == "dev"]), gen.MIN_DEV, name)
            self.assertGreaterEqual(len([s for s in f["scenarios"] if s["set"] == "held"]), 1, name)
            r = gen.replay_file(gen._G["machine"], self.img, f, {})
            self.assertEqual(r["dev"]["bad"] + r["held"]["bad"], [], name)

    def test_generation_is_repeatable(self):
        a, b = self.file("magic"), self.file("magic")
        self.assertEqual(a["scenarios"], b["scenarios"])

    def test_held_out_inputs_are_not_in_the_development_set(self):
        f = self.file("magic")
        key = lambda s: json.dumps(s["input"], sort_keys=True)
        dev = [key(s) for s in f["scenarios"] if s["set"] == "dev"]
        held = [key(s) for s in f["scenarios"] if s["set"] == "held"]
        self.assertTrue(held)
        self.assertFalse(set(dev) & set(held))
        self.assertEqual(len(dev), len(set(dev)))

    def test_inputs_are_cut_down_to_what_was_read(self):
        for s in self.file("strlen0")["scenarios"]:
            self.assertLessEqual(sum(len(b) // 2 for _, b in s["input"]["mem"]), 8)

    def test_the_called_routine_is_listed_with_its_arity(self):
        f = self.file("caller")
        self.assertEqual(f["callees"], {"%08x" % self.at["leaf"]: {"arity": 2, "name": "leaf"}})

    def test_a_changed_routine_is_reported(self):
        # the positive control: the same scenarios on a routine with one changed constant differ from the record
        f = self.file("strlen0")
        words = list(STRLEN0)
        words[1] = ADDIU(T1, 0, 0x42)
        img2, at2 = make_image({"strlen0": words})
        r = gen.replay_file(machine.Machine(img2), img2, f, {})
        self.assertTrue(r["dev"]["bad"] or r["held"]["bad"])

    def test_write_and_read_keep_one_scenario_per_line(self):
        f = self.file("store")
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "x", "f.json")
            scenario.write(p, f)
            with open(p) as fh:
                self.assertEqual(len(fh.read().splitlines()), len(f["scenarios"]) + 3)
            self.assertEqual(scenario.read(p)["scenarios"], f["scenarios"])


@unittest.skipIf(machine is None, "needs unicorn")
class Pool(unittest.TestCase):
    SCRIPT = """
import os, sys
sys.path.insert(0, %r)
import gen

def task(args):
    if args[0] == 2:
        os._exit(9)                  # what an emulator crash looks like to the parent
    return args[0], "ok", ("%%x" %% args[0], {})

got = sorted(gen.run_pool([(n, "", {}) for n in (1, 2, 3, 4, 5)], 2, lambda: None, (), task), key=lambda r: r[0])
print([(r[0], r[1]) for r in got])
"""

    def test_a_worker_that_dies_costs_its_routine_and_not_the_batch(self):
        # in a process of its own: fork() from one that has run Unicorn cores can deadlock the child
        out = subprocess.run([sys.executable, "-c", self.SCRIPT % HERE], capture_output=True, text=True, timeout=60)
        self.assertEqual(out.stdout.strip(), "[(1, 'ok'), (2, 'worker died (exit 9)'), (3, 'ok'), (4, 'ok'), (5, 'ok')]", out.stderr)


@unittest.skipIf(machine is None, "needs unicorn")
class Comparison(unittest.TestCase):
    def test_differences_name_what_changed(self):
        exp = {"end": "return", "v0": 5, "saved": {}, "events": [("M", 1, b"\x01")]}
        self.assertEqual(scenario.differences(exp, machine.Result("return", 5, 0, {}, [("M", 1, b"\x01")])), [])
        res = machine.Result("return", 6, 0, {}, [("M", 1, b"\x02")])
        self.assertEqual(scenario.differences(exp, res), ["events", "v0"])
        self.assertEqual(scenario.differences(exp, res, ignore_v0=True), ["events"])

    def test_unset_v0_and_unset_arguments_match_anything_but_set_ones_do_not(self):
        exp = {"end": "return", "v0": None, "saved": {}, "events": [("C", 9, 1, None, None, None)]}
        self.assertEqual(scenario.differences(exp, machine.Result("return", 77, 0, {}, [("C", 9, 1, 12345, None, None)])), [])
        self.assertEqual(scenario.differences(exp, machine.Result("return", 0, 0, {}, [("C", 9, 2, None, None, None)])), ["events"])
        self.assertEqual(scenario.differences(exp, machine.Result("return", 0, 0, {}, [("C", 8, 1, None, None, None)])), ["events"])
        self.assertEqual(scenario.differences(exp, machine.Result("return", 0, 0, {}, [])), ["events"])


@unittest.skipIf(machine is None, "needs unicorn")
class StateCompared(unittest.TestCase):
    def run_sgi(self, words, args):
        img, at = make_image({"r": words})
        return fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["r"], {}), inputs.Input(args=args))[0]

    def test_a_run_of_sgis_routine_records_v1_and_the_fp_registers_its_code_writes(self):
        res = self.run_sgi(FPW, [0, 0x3FF00000, 0, 0])
        self.assertTrue(res.v1_set)
        self.assertEqual(res.fp, {4: (32, 0), 5: (32, 0x3FF00000), 6: (64, 0x4000000000000000)})
        res = self.run_sgi(MAGIC, [0, 0, 0, 0])
        self.assertEqual((res.v1_set, res.fp), (False, {}))

    def test_an_n64_double_is_one_register(self):
        img, at = make_image64({"r": [17 << 26 | 5 << 21 | A0 << 16 | 4 << 11, JR_RA, NOP]})      # dmtc1 a0, f4
        res = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["r"], {}), inputs.Input(args=[0x1122334455667788, 0, 0, 0, 0, 0, 0, 0]))[0]
        self.assertEqual(res.fp, {4: (64, 0x1122334455667788)})

    def test_v1_differs_only_when_sgis_routine_set_it(self):
        ref = machine.Result("return", 0, 7, {}, [], v1_set=True, fp={})
        self.assertEqual(scenario.state_differences(ref, machine.Result("return", 0, 7, {}, []), False), [])
        self.assertEqual(scenario.state_differences(ref, machine.Result("return", 0, 8, {}, []), False), ["v1"])
        ref.v1_set = False
        self.assertEqual(scenario.state_differences(ref, machine.Result("return", 0, 8, {}, []), False), [])

    def test_a_double_in_an_o32_register_pair_is_compared_whole(self):
        ref = machine.Result("return", 0, 0, {}, [], fp={6: (64, 0x4000000000000000), 8: (32, 7)})
        pair = [0] * 32
        pair[6], pair[7], pair[8] = 0, 0x40000000, 7
        self.assertEqual(scenario.state_differences(ref, machine.Result("return", 0, 0, {}, [], fpr=pair), False), [])
        pair[7] = 0x40000001
        self.assertEqual(scenario.state_differences(ref, machine.Result("return", 0, 0, {}, [], fpr=pair), False), ["fp"])
        pair[7], pair[8] = 0x40000000, 6
        self.assertEqual(scenario.state_differences(ref, machine.Result("return", 0, 0, {}, [], fpr=pair), False), ["fp"])

    def test_a_trap_is_not_compared_for_state(self):
        ref = machine.Result("trap", 0, 7, {}, [], v1_set=True)
        self.assertEqual(scenario.state_differences(ref, machine.Result("return", 0, 8, {}, []), False), [])


@unittest.skipIf(machine is None, "needs unicorn")
class Mutation(unittest.TestCase):
    def test_mutate_changes_the_body_only(self):
        import lifted
        text = ("#[allow(x)]\npub unsafe fn r_81000000(g: &mut Regs, a0: u32) -> u32 {\n    let mut v0: u32;\n    if a0 == 0x10 {\n"
                "        return a0.wrapping_add(1);\n    }\n    return 0;\n}\n\npub unsafe fn h_81000000(g: &mut Regs) {\n    let v = r_81000000(g, g.r[4] as u32);\n}\n")
        for seed in range(8):
            new, what = lifted.mutate(text, Rng(seed))
            self.assertNotEqual(new, text)
            self.assertEqual(new.split("pub unsafe fn h_")[1], text.split("pub unsafe fn h_")[1])
            self.assertEqual(new.split("{")[0], text.split("{")[0])

    def test_a_shift_amount_is_never_the_constant_that_changes(self):
        import lifted
        text = "pub unsafe fn r_8(g: &mut Regs, a0: u32) -> u32 {\n    return (a0 as i32) >> 0x1f;\n}\n"
        for seed in range(16):                  # 0x20 as a shift amount does not compile (a deny-by-default overflow lint)
            m = lifted.mutate(text, Rng(seed))
            self.assertTrue(m is None or "0x20" not in m[0], m)


@unittest.skipIf(machine is None, "needs unicorn")
class Comparable(unittest.TestCase):
    def test_a_routine_that_reads_a_coprocessor_register_is_not_compared(self):
        # Status.FR and Config.BE differ between SGI's core and a compiled build's, by construction
        import lifted
        img, at = make_image({"plain": [ADDIU(V0, 0, 1), JR_RA, NOP], "status": [0x40000000 | V0 << 16 | 12 << 11, JR_RA, NOP],
                              "write": [0x40800000 | A0 << 16 | 12 << 11, JR_RA, NOP]})
        files = [{"fn": "%08x" % at[n]} for n in ("plain", "status", "write")]
        kept, skipped = lifted.comparable(img, files)
        self.assertEqual(([f["fn"] for f in kept], skipped), (["%08x" % at["plain"], "%08x" % at["write"]], 1))


@unittest.skipIf(machine is None, "needs unicorn")
class Index(unittest.TestCase):
    """What is committed in place of the scenario files: a hash per scenario."""

    @classmethod
    def setUpClass(cls):
        cls.img, cls.at = _prog("strlen0", "magic", "store", "dev", "caller")
        gen._G.update(image=cls.img, machine=machine.Machine(cls.img), arity={})

    def records(self, **kw):
        return {"%08x" % self.at[n]: store.record(gen.generate_routine(self.at[n], max_execs=250, patience=150, **kw)) for n in ("magic", "store", "strlen0")}

    def test_an_index_survives_a_write_and_read_and_a_regeneration_matches_it(self):
        recs = self.records()
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "t.json")
            store.write_index(p, {"version": store.VERSION, "image": "t"}, recs)
            index = store.read_index(p)
            self.assertEqual(index["routines"], recs)
            self.assertEqual(store.differences(index, self.records()), [])

    def test_another_seed_is_a_difference_the_check_reports(self):
        recs = self.records()
        index = {"routines": recs}
        diff = store.differences(index, self.records(seed=2))
        self.assertTrue(diff and all(why.startswith("scenario") for _, why in diff), diff)

    def test_a_missing_or_extra_routine_is_reported(self):
        recs = self.records()
        drop = sorted(recs)[0]
        got = {k: v for k, v in recs.items() if k != drop}
        self.assertEqual(store.differences({"routines": recs}, got), [(drop, "not generated")])
        self.assertEqual(store.differences({"routines": got}, recs), [(drop, "not in the committed index")])

    def test_regenerated_routines_replace_their_entries_and_leave_the_rest(self):
        recs = self.records()
        a, b = sorted(recs)[:2]
        new = {a: {"name": "x", "size": 0, "dev": [], "held": []}}
        got = store.merged({"routines": recs}, new)
        self.assertEqual((got[a], got[b]), (new[a], recs[b]))

    def test_a_scenario_is_a_few_dozen_bytes_in_the_index(self):
        recs = self.records()
        n = sum(len(r["dev"]) + len(r["held"]) for r in recs.values())
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "t.json")
            store.write_index(p, {"version": store.VERSION}, recs)
            self.assertLess(os.path.getsize(p) / n, 40)

    def test_rng_is_the_same_on_every_python(self):
        r = Rng(1)
        self.assertEqual([r.randrange(1000) for _ in range(5)], [193, 103, 350, 267, 441])
        self.assertEqual((Rng(7).choice("abcdef"), Rng(7).sample(range(10), 3)), ("e", [7, 2, 4]))


@unittest.skipIf(machine is None, "needs unicorn")
class Describe(unittest.TestCase):
    """An image's description comes from chips' generated files, whatever the image."""

    def chips(self, d, seg, strings, funcs):
        g = os.path.join(d, "software", "firmware", "ip22", "generated")
        os.makedirs(g)
        with open(os.path.join(g, "t.prom.json"), "w") as f:
            json.dump({"segments": [seg], "strings": strings}, f)
        with open(os.path.join(g, "t.code.json"), "w") as f:
            json.dump({"functions": funcs}, f)

    def test_a_flat_image_with_no_load_address_sits_where_its_strings_say(self):
        fn = lambda a, size: {"address": {"address": "0x%x" % a, "segment": "image"}, "size": "0x%x" % size, "grade": "unknown", "name": None}
        spec = dict(family="ip22", prom="t", segment="image", file="t.bin", abi="o32")
        with tempfile.TemporaryDirectory() as d:
            self.chips(d, {"name": "image", "length": "0x100", "load": None, "regions": []},
                       [{"address": {"address": "0xbfc00040", "offset": "0x40", "segment": "image"}}], [fn(0xBFC00010, 0x20), fn(0xBFC00000, 0x10)])
            with open(os.path.join(d, "t.bin"), "wb") as f:
                f.write(bytes(range(256)))
            saved = dict(imagemod.SPECS)
            imagemod.SPECS["t"] = spec
            try:
                desc = imagemod.describe("t", d, d)
                img = imagemod.load("t", d, description=desc)
            finally:
                imagemod.SPECS.clear()
                imagemod.SPECS.update(saved)
        self.assertEqual((desc["base"], desc["abi"], desc["code"], desc["gp"]), (0xBFC00000, "o32", [[0xBFC00000, 0xBFC00030]], None))
        self.assertEqual([f[0] for f in img.functions], [0xBFC00000, 0xBFC00010])
        self.assertEqual(img.fetch(0xBFC00004), 0x04050607)
        self.assertEqual((img.wide, img.nargs), (False, 4))


IMAGES = ("o2", "indy", "ip27", "ip35")


@unittest.skipIf(machine is None or not os.environ.get("SHOJI_BENCH"), "needs unicorn and SHOJI_BENCH")
class OnSgiBytes(unittest.TestCase):
    """The committed indexes against SGI's own routines, on every image."""

    def test_regeneration_reproduces_a_sample_of_each_index(self):
        for name in IMAGES:
            path = store.index_path(name)
            if not os.path.exists(path):
                continue
            index = store.read_index(path)
            gen._G.clear()
            gen._init(name, os.environ["SHOJI_BENCH"])
            p = index["params"]
            keys = sorted(index["routines"])[::max(1, len(index["routines"]) // 3)][:3]
            got = {k: store.record(gen.generate_routine(int(k, 16), seed=p["seed"], max_execs=p["execs"], patience=p["patience"]))
                   for k in keys}
            self.assertEqual(store.differences({"routines": {k: index["routines"][k] for k in keys}}, got), [], name)

    def test_the_routine_list_is_the_one_the_index_covers(self):
        for name in IMAGES:
            path = store.index_path(name)
            if not os.path.exists(path):
                continue
            listed = {l.split()[0] for l in open(os.path.join(HERE, "routines-%s.txt" % name)) if l.strip() and not l.startswith("#")}
            self.assertLessEqual(set(store.read_index(path)["routines"]), listed, name)

    def test_the_index_was_made_from_the_image_on_the_bench(self):
        for name in IMAGES:
            path = store.index_path(name)
            if os.path.exists(path):
                self.assertEqual(imagemod.load(name, os.environ["SHOJI_BENCH"]).source["sha256"], store.read_index(path)["image_sha256"], name)


@unittest.skipUnless(machine is not None and os.environ.get("SCENGEN_WORK") and os.environ.get("SCENGEN_LIFT") and os.environ.get("SHOJI_BENCH"),
                     "needs SCENGEN_WORK, SCENGEN_LIFT (a tools/recomp output, --no-dispatch), the toolchain container and SHOJI_BENCH")
class LiftedPositiveControl(unittest.TestCase):
    """Builds recomp's output: unchanged it passes a routine's scenarios, with one change in that routine it fails them."""

    def test_a_changed_routine_fails_and_an_unchanged_one_passes(self):
        import lifted
        name = os.environ.get("SCENGEN_IMAGE", "o2")
        img = imagemod.load(name, os.environ["SHOJI_BENCH"])
        fn = int(os.environ.get("SCENGEN_CONTROL_FN", "81046014"), 16)
        gen._G.clear()
        gen._init(name, os.environ["SHOJI_BENCH"])
        files = [gen.generate_routine(fn)]
        for f in files:
            f["fn"] = "%0*x" % (img.wbytes * 2, fn)
        work, out = os.path.abspath(os.environ["SCENGEN_WORK"]), os.path.abspath(os.environ["SCENGEN_LIFT"])
        manifest = json.load(open(os.path.join(out, "manifest.json")))
        good = lifted.tally(files, lifted.machines_for(img, lifted.build_lift(out, work, "pc-good")), ("dev", "held"), False)[fn]
        self.assertEqual(good, {"be": [], "le": []})
        for seed in range(8):
            if not lifted.mutate_tree(out, os.path.join(work, "pc-src"), [fn], manifest, Rng(seed)):
                continue
            bad = lifted.tally(files, lifted.machines_for(img, lifted.build_lift(os.path.join(work, "pc-src"), work, "pc-bad")), ("dev", "held"), False)[fn]
            if bad["be"] and bad["le"]:
                return
        self.fail("no mutation of %x was caught on both byte orders" % fn)


if __name__ == "__main__":
    unittest.main()
