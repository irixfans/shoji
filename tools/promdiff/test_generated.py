"""tools/scengen's scenarios as promdiff's: the conversion on a made-up file, and, with the user's firmware segment, promdiff's own run of SGI's
routine held to what scengen recorded.

    python3 -m unittest test_generated        (in the toolchain image, which has unicorn)
"""
import glob
import json
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "scengen"))
try:
    import generated
    import harness as H
except ImportError:            # no unicorn outside the toolchain image
    H = None

FILE = {"fn": "81000100", "name": "poll", "callees": {"81000200": {"arity": 2, "name": "leaf"}, "81000300": {"arity": 1, "name": "other"}}}


def scn(**kw):
    s = {"id": "dev-0", "set": "dev", "src": "fuzz", "insns": 10,
         "input": {"args": ["80200000", "00000005", "00000000", "ffffffff"], "mem": [["80200010", "0102"]], "fw": [["81060000", "ff"]],
                   "calls": {"81000200": [["00000001", "00000000"], ["00000002", "00000000"]]}},
         "expect": {"end": "return", "v0": "00000000", "events": [["R", "1f280064", "00000003"], ["R", "1f280064", "00000001"]]}}
    s["input"].update(kw)
    return s


@unittest.skipIf(H is None, "needs unicorn")
class Convert(unittest.TestCase):
    def test_fields(self):
        c = generated.convert(FILE, scn())
        self.assertEqual((c.function, c.ret_bits), (0x100, 32))
        self.assertEqual(c.args, (0xFFFFFFFF80200000, 5, 0, 0xFFFFFFFFFFFFFFFF))
        self.assertIn((0xFFFFFFFF80200010, b"\x01\x02"), c.init)
        self.assertIn((0xFFFFFFFF81060000, b"\xff"), c.init)
        self.assertEqual(c.stubs[0x200].ret, [1, 2])
        self.assertEqual((c.stubs[0x200].args, c.stubs[0x300].args), (2, 1))       # a callee never called still stubs

    def test_device_reads_come_back_in_order_and_the_last_repeats(self):
        c = generated.convert(FILE, scn())
        mach = type("M", (), {})()
        got = [c.dev_default(mach, 0xFFFFFFFFBF280064, 4) for _ in range(4)]
        self.assertEqual(got, [3, 1, 1, 1])

    def test_a_callee_that_set_v1_returns_both(self):
        c = generated.convert(FILE, scn(calls={"81000200": [["00000001", "00000007"], ["00000002", "00000000"]]}))
        regs = {}
        mach = type("M", (), {"model": type("Mo", (), {"calls": {0x200: 1}})(), "w": lambda self, n, v: regs.update({n: v})})()
        self.assertEqual(c.stubs[0x200].ret(mach, ()), 1)
        self.assertEqual(regs, {3: 7})
        mach.model.calls[0x200] = 9
        self.assertEqual(c.stubs[0x200].ret(mach, ()), 2)

    def test_a_recursive_routine_is_left_out(self):
        s = scn()
        s["expect"]["events"].append(["C", "81000100", "00000001", None, None, None])
        self.assertIsNone(generated.convert(FILE, s))

    def test_functions_file_lists_every_routine_in_promdiffs_format(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "f.txt")
            generated.write_functions(p)
            with open(p) as fh:
                lines = [l.split() for l in fh]
        self.assertGreater(len(lines), 1000)
        self.assertTrue(all(l[0].startswith("0x") and l[1].startswith("0x") for l in lines))


DATA = generated.DATA if H else ""


@unittest.skipIf(H is None or not os.environ.get("SHOJI_BENCH") or not glob.glob(os.path.join(DATA, "o2", "*.json")), "needs unicorn, SHOJI_BENCH and `scengen expand o2`")
class AgainstTheStockRoutine(unittest.TestCase):
    def test_promdiffs_run_of_sgis_routine_matches_the_recording(self):
        import image
        H.use_profile("ip32fw")
        img = image.load_o2fw()
        with tempfile.TemporaryDirectory() as d:
            fp = os.path.join(d, "functions.txt")
            generated.write_functions(fp)
            functions = H.load_functions(fp)
            total = same = 0
            for path in sorted(glob.glob(os.path.join(DATA, "o2", "*.json")))[::25]:
                with open(path) as fh:
                    f = json.load(fh)
                for s in f["scenarios"][:3]:
                    c = generated.convert(f, s)
                    if c is None:
                        continue
                    t = H.run_one(bytes(img.ram), c, functions)
                    total += 1
                    want = s["expect"]["v0"]
                    same += want is None or (t.ret & 0xFFFFFFFF) == int(want, 16)
        self.assertGreater(total, 50)
        # the exceptions are routines that touch the firmware image through a pointer: promdiff keeps its code apart from RAM
        self.assertGreaterEqual(same / total, 0.97, "%d of %d agree" % (same, total))


if __name__ == "__main__":
    unittest.main()
