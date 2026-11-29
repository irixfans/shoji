"""Tests for mipsplit.py. The decoder tests run in Unicorn when ELITEDEC_ELF names the build `build.sh` makes."""
import os
import random
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mipsplit as mp  # noqa: E402

PLANS = [
    mp.Plan(), mp.Plan(regs="one"), mp.Plan(regs="head"), mp.Plan(split16=True), mp.Plan(jump="rel"), mp.Plan(branch="abs"),
    mp.Plan(merge16=("lui", "alu")), mp.Plan(regs="head", merge16=mp.KINDS, jump="rel", branch="abs"),
]
OPS = [0, 0, 0, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 15, 20, 35, 43, 36, 40, 1]


def code_like(seed, n):
    """Words with an instruction mix's shape: mostly valid opcodes, small offsets, a few registers."""
    r = random.Random(seed)
    out = []
    for _ in range(n):
        op = r.choice(OPS)
        rs, rt = r.choice((0, 4, 5, 29, 31)), r.randrange(32)
        if op == 0:
            f = r.choice((0, 8, 33, 37, 43))
            w = (0 if f == 0 else rs << 21) | (0 if f == 8 else rt << 16 | r.randrange(32) << 11) | (r.randrange(32) << 6 if f == 0 else 0) | f
        elif op in (2, 3):
            w = op << 26 | r.randrange(1 << 20)
        else:
            w = op << 26 | rs << 21 | rt << 16 | r.choice((r.randrange(64) * 4, 0xFFFF - r.randrange(64), r.randrange(1 << 16)))
        out.append(w)
    return b"".join(w.to_bytes(4, "big") for w in out)


class SplitTests(unittest.TestCase):
    def test_round_trip_all_plans(self):
        for data in (code_like(1, 3000), random.Random(2).randbytes(4000)):
            for plan in PLANS:
                with self.subTest(plan=plan):
                    self.assertEqual(mp.join(mp.split(data, plan), len(data) // 4, plan), data)

    def test_round_trip_at_an_offset(self):
        data = code_like(3, 500)
        plan = mp.Plan(jump="rel", branch="abs")
        self.assertEqual(mp.join(mp.split(data, plan, 7000), 500, plan, 7000), data)

    def test_fields_land_in_their_streams(self):
        jal, addu, beq, lw = 0x0C000010, 0x00851021, 0x1000FFFE, 0x8FBF0014
        s = mp.split(b"".join(w.to_bytes(4, "big") for w in (jal, addu, beq, lw)))
        self.assertEqual(bytes(s["op"]), bytes([3, 64 + 33, 4, 35]))
        self.assertEqual(bytes(s["jt"]), (0x10).to_bytes(4, "big"))
        self.assertEqual((bytes(s["rs"]), bytes(s["rt"])), (bytes([4, 0, 29]), bytes([5, 0, 31])))
        self.assertEqual(bytes(s["br"]), b"\xff\xfe")
        self.assertEqual(bytes(s["mem"]), b"\x00\x14")

    def test_branch_and_jump_forms(self):
        beq = (0x1000FFFE).to_bytes(4, "big")
        jal = (0x0C000010).to_bytes(4, "big")
        self.assertEqual(bytes(mp.split(b"\0" * 8 + beq, mp.Plan(branch="abs"), 0)["br"]), ((0xFFFE + 3) & 0xFFFF).to_bytes(2, "big"))
        self.assertEqual(bytes(mp.split(b"\0" * 8 + jal, mp.Plan(jump="rel"))["jt"]), ((0x10 - 2) & 0x3FFFFFF).to_bytes(4, "big"))

    def test_partial_round_trip(self):
        data = code_like(4, 2000)
        for take in (("jt",), ("br",), ("jt", "br", "mem", "lui", "alu")):
            for plan in (mp.Plan(), mp.Plan(jump="rel", branch="abs")):
                with self.subTest(take=take, plan=plan):
                    s = {k: bytes(v) for k, v in mp.split_partial(data, take, plan, 40).items()}
                    self.assertEqual(mp.join_partial(s, 2000, take, plan, 40), data)

    def test_partial_br_clears_only_branch_offsets(self):
        s = mp.split_partial((0x1000FFFE).to_bytes(4, "big") + (0x8FBF0014).to_bytes(4, "big"), ("br",))
        self.assertEqual(bytes(s["main"]), (0x10000000).to_bytes(4, "big") + (0x8FBF0014).to_bytes(4, "big"))
        self.assertEqual(bytes(s["br"]), b"\xff\xfe")


class RunTests(unittest.TestCase):
    def test_code_runs_find_code_between_text(self):
        text = b"".join(b"ABCD" for _ in range(50))
        data = code_like(5, 100) + text + code_like(6, 100)
        runs = mp.code_runs(data)
        self.assertEqual([(b - a, c) for a, b, c in runs], [(100, True), (50, False), (100, True)])

    def test_run_split_round_trip(self):
        text = random.Random(7).randbytes(800)
        data = text + code_like(8, 300) + text + code_like(9, 200)
        runs = mp.code_runs(data)
        for plan in (mp.Plan(), mp.Plan(jump="rel", branch="abs")):
            s, raw = mp.split_runs(data, runs, plan)
            self.assertEqual(mp.join_runs(s, raw, runs, plan), data)
        for take in (("br",), ("jt", "br")):
            s = {k: bytes(v) for k, v in mp.split_partial_runs(data, runs, take).items()}
            self.assertEqual(mp.join_partial_runs(s, runs, take), data)

    def test_run_table_is_varints(self):
        self.assertEqual(mp.run_table([(0, 200, True), (200, 201, False)]), bytes([0, 200 & 127 | 128, 1, 1]))


@unittest.skipUnless(os.environ.get("ELITEDEC_ELF"), "set ELITEDEC_ELF to the decoder build (elite/build.sh) and run where unicorn is")
class DecoderTests(unittest.TestCase):
    def test_decoders_rebuild_the_input(self):
        import decode_cost
        m = decode_cost.Machine(os.environ["ELITEDEC_ELF"])
        decode_cost.run(m, "synthetic", code_like(10, 6000))


if __name__ == "__main__":
    unittest.main()
