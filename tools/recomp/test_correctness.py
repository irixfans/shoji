"""The differential check against SGI's bytes, with its positive control: a deliberately wrong build must be reported.

Needs SHOJI_BENCH, CHIPS_DIR, RECOMP_WORK (a scratch directory), unicorn, pyelftools and the toolchain container; skipped without them.
Run: RECOMP_WORK=DIR uv run --with unicorn --with pyelftools python3 -m unittest test_correctness"""
import os
import unittest

HAVE = all(os.environ.get(k) for k in ("SHOJI_BENCH", "CHIPS_DIR", "RECOMP_WORK"))
if HAVE:
    import autocheck
    import build
    import check
    import emit
    import harness
    import images


@unittest.skipUnless(HAVE, "needs SHOJI_BENCH, CHIPS_DIR and RECOMP_WORK")
class PositiveControl(unittest.TestCase):
    def test_a_changed_constant_is_reported_and_the_good_build_is_not(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img = images.load("o2")
        check.setup_arity(img, os.environ["CHIPS_DIR"])
        res = emit.lift_image(img, os.environ["CHIPS_DIR"], {0x81026610})        # fromBcd: multiply by ten, mask
        rows = {}
        for tag, edit in (("pc-good", lambda t: t), ("pc-bad", lambda t: t.replace("wrapping_mul(0xa)", "wrapping_mul(0xb)"))):
            out = os.path.join(work, tag + "-out")
            emit.write(res, out)
            path = os.path.join(out, "routines", res["routines"][0]["rust_name"] + ".rs")
            with open(path) as f:
                text = f.read()
            self.assertIn("wrapping_mul(0xa)", text)
            with open(path, "w") as f:
                f.write(edit(text))
            build.crate(out, work, tag)
            builds = {o: harness.Lifted(build.build(work, tag, o), o) for o in ("be", "le")}
            rows[tag] = [r for r in check.run_all(img, builds, "fromBcd") if r["be"] or r["le"]]
        self.assertEqual(rows["pc-good"], [])
        self.assertTrue(rows["pc-bad"], "the harness did not notice a changed multiplier")


@unittest.skipUnless(HAVE, "needs SHOJI_BENCH, CHIPS_DIR and RECOMP_WORK")
class AutoCheckPositiveControl(unittest.TestCase):
    def test_autocheck_reports_a_changed_multiplier_and_passes_the_good_build(self):
        import autocheck
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        args = [os.path.join(work, "ac-%s"), "--addr", "0x81026610", "--seeds", "4"]
        self.assertEqual(autocheck.main([args[0] % "good"] + args[1:]), 0)
        self.assertEqual(autocheck.main([args[0] % "bad"] + args[1:] + ["--mutate", "wrapping_mul(0xa)=wrapping_mul(0xb)"]), 1)


SYNTH_BASE = 0x81000000
SLOT = 0x40          # each routine below is assembled at SYNTH_BASE + SLOT * its index
SYNTH = [            # (name, lines, words the routine map gives it): instructions and control flow the O2 image rarely or never uses
    ("unaligned_copy", ["lwl t0, 0(a0)", "lwr t0, 3(a0)", "swl t0, 0(a1)", "swr t0, 3(a1)", "or v0, t0, zero", "jr ra", "nop"], None),
    ("mult_div", ["multu a0, a1", "mflo t0", "mfhi t1", "ori a1, a1, 1", "divu a0, a1", "mflo t2", "mfhi t3", "xor v0, t0, t1", "addu v0, v0, t2",
                  "addu v0, v0, t3", "jr ra", "nop"], None),
    ("wide", ["dsll t0, a0, 12", "dsra t1, t0, 7", "daddu v0, t0, t1", "dsrl32 t2, v0, 0", "movn v0, a1, t2", "jr ra", "nop"], None),
    ("doubleword_copy", ["ld t0, 0(a0)", "dsll32 t1, t0, 4", "sd t1, 8(a1)", "lwu v0, 4(a0)", "jr ra", "nop"], None),
    ("callee", ["addiu v0, a0, 7", "jr ra", "nop"], None),                                            # 0x100
    ("caller", ["jal 0x81000100", "nop", "jr ra", "nop"], None),                                      # makes callee a called routine
    ("tail_caller", ["bne a0, zero, skip", "nop", "j 0x81000100", "nop", "skip:", "jr ra", "or v0, a1, zero"], None),
    ("shared_tail", ["bne a0, zero, out", "nop", "j 0x81000204", "nop", "out:", "jr ra", "or v0, a1, zero"], None),
    ("tail_donor", ["addiu t0, a2, 1", "addiu v0, a2, 9", "jr ra", "nop"], None),                       # 0x200: shared_tail enters at its second word
    ("branch_at_end", ["top:", "andi a0, a0, 7", "addiu a0, a0, -1", "bgez a0, again", "nop", "jr ra", "or v0, a0, zero", "again:", "beq zero, zero, top", "nop"], None),
    ("sum3", ["addu v0, a0, a1", "addu v0, v0, a2", "jr ra", "nop"], None),                        # 0x280
    ("passes_args_on", ["addiu sp, sp, -24", "sw ra, 20(sp)", "jal 0x81000280", "or a2, zero, zero", "lw ra, 20(sp)", "jr ra",
                        "addiu sp, sp, 24"], None),                                                   # a0 and a1 are its own, a2 is set here
    ("indirect_caller", ["addiu sp, sp, -24", "sw ra, 20(sp)", "lui t9, 0x8100", "ori t9, t9, 0x100", "jalr ra, t9", "addiu a0, a0, 1",
                         "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"], None),                           # the callee's address is in a register
    ("delay_slot_next_door", ["or v0, a0, zero", "jr ra", "addiu v0, v0, 1"], 2),                     # the map ends it before its delay slot
    ("overflowing_add", ["add v0, a0, a1", "jr ra", "nop"], None),                                    # traps when the sum leaves 32 bits
    ("trap_on_zero_divisor", ["div a0, a1", "teq a1, zero, 7", "mflo v0", "jr ra", "nop"], None),
    ("sum_down", ["addiu sp, sp, -24", "sw ra, 20(sp)", "sw s0, 16(sp)", "beq a0, zero, done", "or v0, zero, zero", "or s0, a0, zero", "jal 0x81000400",
                  "addiu a0, a0, -1", "addu v0, v0, s0", "done:", "lw s0, 16(sp)", "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"], None),    # 0x400: calls itself
]


@unittest.skipUnless(HAVE, "needs SHOJI_BENCH, CHIPS_DIR and RECOMP_WORK")
class AssembledRoutines(unittest.TestCase):
    """The instructions the unit tests only render, run against SGI's semantics (Unicorn's MIPS core) in both byte orders."""

    def image(self, work):
        import json
        import mipsasm
        data, funcs = b"", []
        for k, (name, lines, words) in enumerate(SYNTH):
            addr = SYNTH_BASE + SLOT * k
            w = mipsasm.assemble(lines, addr)
            data += b"".join(x.to_bytes(4, "big") for x in w).ljust(SLOT, b"\0")
            funcs.append({"address": {"address": "%#x" % addr, "segment": "s"}, "size": "%#x" % (4 * (words or len(w))), "name": name, "confidence": 99})
        os.makedirs(os.path.join(work, "chips"), exist_ok=True)
        with open(os.path.join(work, "chips", "synth.json"), "w") as f:
            json.dump({"functions": funcs}, f)
        return images.Image("synth", data, ((SYNTH_BASE, SYNTH_BASE + len(data), 0),), "o32", "synth.json", "s"), os.path.join(work, "chips")

    def test_unaligned_multiply_divide_and_64_bit_routines_match(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img, chips = self.image(work)
        r = autocheck.check(img, chips, os.path.join(work, "synth-good"), seeds=24, stub=[SYNTH_BASE + 4 * SLOT])
        self.assertEqual(r["lifted"], len(SYNTH))
        self.assertEqual(r["differ"], {})
        self.assertGreater(r["scenarios"], 8 * len(SYNTH) // 2)
        self.assertEqual(sorted(x["tail_calls"] for x in r["manifest"] if x.get("tail_calls")), [1])
        self.assertTrue(any(x.get("borrowed_insns") for x in r["manifest"]))

    def test_traps_are_raised_where_sgi_raises_them(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img, chips = self.image(work)
        r = autocheck.check(img, chips, os.path.join(work, "synth-trap"), seeds=40, addrs=[SYNTH_BASE + SLOT * k for k in (14, 15)])
        self.assertEqual(r["lifted"], 2)
        self.assertEqual(r["differ"], {})
        self.assertGreater(r["trapped"], 0)

    def test_an_add_that_wraps_where_sgi_traps_is_reported(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img, chips = self.image(work)
        r = autocheck.check(img, chips, os.path.join(work, "synth-wrap"), seeds=40, addrs=[SYNTH_BASE + SLOT * 14],
                            mutate="add_ov(a0, a1)=a0.wrapping_add(a1)")
        self.assertIn(SYNTH_BASE + SLOT * 14, r["differ"])

    def test_a_changed_unaligned_load_is_reported(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img, chips = self.image(work)
        r = autocheck.check(img, chips, os.path.join(work, "synth-bad"), seeds=40, mutate="lwr(a0.wrapping_add(3)=lwr(a0.wrapping_add(2)")
        self.assertTrue(r["differ"], "the harness did not notice a shifted lwr")

    def test_a_routine_that_calls_itself_recurses_in_the_lifted_build(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img, chips = self.image(work)
        r = autocheck.check(img, chips, os.path.join(work, "synth-rec"), seeds=24, addrs=[SYNTH_BASE + SLOT * 16])
        self.assertEqual(r["lifted"], 1)
        self.assertEqual((r["differ"], r["sgi_fetch"]), ({}, {}))
        self.assertGreater(r["scenarios"], 4)

    def test_a_recursion_that_leaves_the_build_for_sgis_bytes_is_reported(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img, chips = self.image(work)
        r = autocheck.check(img, chips, os.path.join(work, "synth-recbad"), seeds=24, addrs=[SYNTH_BASE + SLOT * 16],
                            mutate="callh(g, h_81000400, &[a0.wrapping_sub(1)])=callg(g, 0x81000400, &[a0.wrapping_sub(1)])")
        self.assertIn(SYNTH_BASE + SLOT * 16, r["sgi_fetch"])

    def test_a_changed_shared_tail_is_reported(self):
        work = os.path.abspath(os.environ["RECOMP_WORK"])
        img, chips = self.image(work)
        r = autocheck.check(img, chips, os.path.join(work, "synth-tail"), seeds=40, mutate="a2.wrapping_add(9)=a2.wrapping_add(10)")
        self.assertIn(SYNTH_BASE + SLOT * 7, r["differ"])


if __name__ == "__main__":
    unittest.main()
