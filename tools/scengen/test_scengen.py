"""Tests of the scenario generator on hand-encoded routines, then, with TESTBENCH, on SGI's own.

    python3 -m unittest test_scengen        (in the toolchain image, which has unicorn)

Optional: SCENGEN_WORK turns on the lifted-build positive control (builds in the toolchain container); the angr test needs angr.
"""
import json
import os
import random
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
    return imagemod.Image("test", BASE, 0x100000, (), BASE + 0x1000, ram, funcs, {"sha256": "0", "chips": "none"}), at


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


def _prog(*names):
    table = {"strlen0": STRLEN0, "magic": MAGIC, "store": STORE, "dev": DEV, "leaf": LEAF, "faulty": FAULTY, "clean": [ADDIU(V0, 0, 9), JR_RA, NOP],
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

    def test_call_is_stubbed_and_logs_only_the_arguments_the_callee_reads(self):
        inp = inputs.Input(args=[10, 20, 30, 40], calls={self.at["leaf"]: [(100, 0)]})
        res, cov = self.go("caller", inp)
        self.assertEqual(res.events, [("C", self.at["leaf"], 11, 20, None, None)])
        self.assertEqual(res.v0, 105)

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
        self.assertIsNone(scenario.expect_json(r1)["v0"])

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
            self.assertEqual((b.end, b.v0, b.insns), ("return", 9, 3))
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
        self.assertNotEqual((b.end, b.insns), ("return", 3))

    def test_budget_ends_a_loop(self):
        img, at = make_image({"spin": [BEQ(0, 0, -1 & 0xFFFF), NOP, JR_RA, NOP]})
        res, _ = fuzz.execute(machine.Machine(img), fuzz.make_ctx(img, at["spin"], {}), inputs.Input(), 200)
        self.assertEqual(res.end, "budget")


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
class Mutation(unittest.TestCase):
    def test_mutate_changes_the_body_only(self):
        import lifted
        text = ("#[allow(x)]\npub unsafe fn r_81000000(g: &mut Regs, a0: u32) -> u32 {\n    let mut v0: u32;\n    if a0 == 0x10 {\n"
                "        return a0.wrapping_add(1);\n    }\n    return 0;\n}\n\npub unsafe fn h_81000000(g: &mut Regs) {\n    let v = r_81000000(g, g.r[4] as u32);\n}\n")
        for seed in range(8):
            new, what = lifted.mutate(text, random.Random(seed))
            self.assertNotEqual(new, text)
            self.assertEqual(new.split("pub unsafe fn h_")[1], text.split("pub unsafe fn h_")[1])
            self.assertEqual(new.split("{")[0], text.split("{")[0])


DATA = os.path.join(HERE, "data", "ip32fw-4.18")


@unittest.skipIf(machine is None or not os.environ.get("TESTBENCH") or not os.path.isdir(DATA), "needs unicorn, TESTBENCH and the committed data")
class OnSgiBytes(unittest.TestCase):
    """The committed scenario files against SGI's own routines."""

    @classmethod
    def setUpClass(cls):
        cls.img = imagemod.load_o2fw()
        gen._G.update(image=cls.img, machine=machine.Machine(cls.img), arity={})
        cls.files = sorted(os.listdir(DATA))

    def test_every_fortieth_file_replays_to_its_recorded_outcomes(self):
        for name in self.files[::40]:
            f = scenario.read(os.path.join(DATA, name))
            r = gen.replay_file(gen._G["machine"], self.img, f, {})
            self.assertEqual(r["dev"]["bad"] + r["held"]["bad"], [], name)

    def test_regeneration_reproduces_a_committed_file(self):
        for name in self.files[100::300]:
            f = scenario.read(os.path.join(DATA, name))
            g = gen.generate_routine(int(f["fn"], 16))
            self.assertEqual(g["scenarios"], f["scenarios"], name)

    def test_the_routine_list_is_the_one_the_data_covers(self):
        listed = [l.split()[0] for l in open(os.path.join(HERE, "routines-ip32fw.txt")) if l.strip() and not l.startswith("#")]
        self.assertEqual(sorted(listed), sorted(n[:-5] for n in self.files))


@unittest.skipUnless(machine is not None and os.environ.get("SCENGEN_WORK") and os.environ.get("TESTBENCH") and os.path.isdir(DATA),
                     "needs SCENGEN_WORK, the toolchain container, TESTBENCH and the committed data")
class LiftedPositiveControl(unittest.TestCase):
    """Builds the spike lifter's output for one routine in the toolchain container: unchanged it passes, with one change it fails."""

    def test_a_changed_routine_fails_and_an_unchanged_one_passes(self):
        import lifted
        img = imagemod.load_o2fw()
        fn = int(os.environ.get("SCENGEN_CONTROL_FN", "81046014"), 16)
        files = [scenario.read(os.path.join(DATA, "%08x.json" % fn))]
        texts = lifted.lift_all(img, [fn])
        work = os.path.abspath(os.environ["SCENGEN_WORK"])
        good = lifted.tally(files, lifted.machines_for(img, lifted.build_crate(work, "pc-good", img, texts)), ("dev", "held"), False)[fn]
        self.assertEqual(good, {"be": [], "le": []})
        for seed in range(8):
            new, what = lifted.mutate(texts[fn], random.Random(seed))
            bad = lifted.tally(files, lifted.machines_for(img, lifted.build_crate(work, "pc-bad", img, {fn: new})), ("dev", "held"), False)[fn]
            if bad["be"] and bad["le"]:
                return
        self.fail("no mutation of %08x was caught on both byte orders" % fn)


if __name__ == "__main__":
    unittest.main()
