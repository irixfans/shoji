#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["rabbitizer", "unicorn", "pyelftools"]
# ///
"""Checks of the spike's own tools, including the positive control: a deliberately wrong build must be reported as different.

Needs SHOJI_BENCH (the unpacked stock O2 image) and CHIPS_DIR; the build tests also need SPIKE_WORK (a scratch directory) and the
toolchain container, and are skipped without them. usage: test_spike.py"""
import collections
import os
import unittest

import lift
import o2fw
import restructure

HAVE_IMAGE = "SHOJI_BENCH" in os.environ and "CHIPS_DIR" in os.environ


def fetch_and_sizes():
    seg = o2fw.load()
    return (lambda a: int.from_bytes(o2fw.read(seg, a, 4), "big"),
            {a: z for a, z, *_ in o2fw.chips_functions(os.environ["CHIPS_DIR"])})


class Decode(unittest.TestCase):
    def test_known_words(self):
        self.assertEqual(lift.Insn(0, 0x03E00008).name, "jr")
        self.assertEqual(lift.Insn(0, 0x27BDFFF8).name, "addiu")
        self.assertEqual(lift.Insn(0, 0x27BDFFF8).imm, -8)
        self.assertEqual(lift.Insn(0, 0x46000000).kind, "fp")

    def test_little_endian_reading_is_a_different_instruction(self):
        word = 0x03E00008
        swapped = int.from_bytes(word.to_bytes(4, "big"), "little")
        self.assertNotEqual(lift.Insn(0, swapped).name, "jr")


@unittest.skipUnless(HAVE_IMAGE, "needs SHOJI_BENCH and CHIPS_DIR")
class Restructure(unittest.TestCase):
    def test_leaf_becomes_one_expression(self):
        fetch, sizes = fetch_and_sizes()
        text, st = restructure.restructure(fetch, 0x81026610, 0x20, sizes)
        self.assertIn("return (a0 >> 4).wrapping_mul(0xa).wrapping_add(a0 & 0xf) & 0xffff;", text)
        self.assertEqual(st["stmts_after_fold_dce"], 0)

    def test_frame_traffic_is_gone(self):
        fetch, sizes = fetch_and_sizes()
        text, _ = restructure.restructure(fetch, 0x810216F0, 0xCC, sizes)
        for junk in ("slot_", "ra", "sp"):
            self.assertNotIn(junk + " =", text)

    def test_unsupported_is_declined_not_guessed(self):
        with self.assertRaises(restructure.Unsup):
            restructure.build_cfg(lambda a: 0x46000000, 0x1000, 8)  # a floating-point word


@unittest.skipUnless(HAVE_IMAGE and os.environ.get("SPIKE_WORK"), "needs SPIKE_WORK and the toolchain container")
class PositiveControl(unittest.TestCase):
    def test_wrong_build_is_reported(self):
        import build_lifted
        import harness
        import run_spike
        import scenarios
        work = os.path.abspath(os.environ["SPIKE_WORK"])
        seg = o2fw.load()
        fetch = lambda a: int.from_bytes(o2fw.read(seg, a, 4), "big")
        run_spike.setup_arity(seg)
        here = os.path.dirname(os.path.abspath(__file__))
        src = open(os.path.join(here, "hand", "ec_mdio_rd.rs")).read()
        res = {}
        for tag, text in (("pc-good", src), ("pc-bad", src.replace("device << 5", "device << 4"))):
            build_lifted.generate(os.path.join(work, tag), run_spike.routines(), fetch, hand={0x81007518: text})
            builds = {}
            for order, tgt in (("be", "mips-r5000-none"), ("le", "mipsel-r5000-none")):
                elf = build_lifted.build(work, tag, order)
                builds[order] = harness.Lifted(elf, order)
            rows = run_spike.run_all(seg, builds, "ec_mdio_rd")
            res[tag] = [r for r in rows if r["be"] or r["le"]]
        self.assertEqual(res["pc-good"], [])
        self.assertTrue(res["pc-bad"], "the harness did not notice a changed shift")


if __name__ == "__main__":
    unittest.main()
