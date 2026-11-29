"""The request folding and comparison of tests/record/ip32_alt_copy_qemu.py, on a synthetic trace.

    python3 -m unittest test_alt_copy_qemu        (from this directory; no QEMU needed)
"""
import importlib.util
import json
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("alt_copy_qemu", HERE.parent / "firmware/tests/record/ip32_alt_copy_qemu.py")
Q = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(Q)

SERIAL = "0x1f390000"


def sync(i):
    return {"k": "sync", "pc": "0x%x" % ((Q.PAD & 0xFFFFFFFF) + 4 * i), "stype": 0}


def write(v, pa=SERIAL, w=4):
    return {"k": "io", "d": "w", "pa": pa, "va": "0xffffffffbf390000", "v": hex(v), "w": w, "n": 1, "pc": "0x81022c40"}


def read(v, pa=SERIAL, w=4):
    return dict(write(v, pa, w), d="r")


def trace_file(tmp, name, scenarios):
    """A trace of one marker and its requests per scenario, then the markers' end."""
    p = pathlib.Path(tmp) / name
    lines = [{"schema": "pc-trace/0"}]
    for i, recs in enumerate(scenarios):
        lines += [sync(i)] + recs
    lines += [sync(len(scenarios)), {"k": "end"}]
    p.write_text("".join(json.dumps(r, separators=(",", ":")) + "\n" for r in lines))
    return p


def scenarios(n):
    return [Q.Scenario(i, "fn_022c40", "fn_022c40#%d" % i, [], b"", {}) for i in range(n)]


def obs(ret=0):
    return {"status": "done", "ret": ret, "args": None, "mem": [[0] * 16], "tree": [], "statics": {}}


class Folding(unittest.TestCase):
    def split(self, scen):
        with tempfile.TemporaryDirectory() as t:
            reqs, ended = Q.split_requests(trace_file(t, "t.jsonl", scen), len(scen))
        self.assertIsNotNone(ended)
        return reqs

    def test_requests_land_in_their_own_marker(self):
        reqs = self.split([[write(1)], [write(2), read(7)], []])
        self.assertEqual([len(reqs[i]) for i in range(3)], [1, 2, 0])
        self.assertEqual(reqs[1][0][1].split()[:3], ["io", "w", "4"])

    def test_a_longer_repeat_of_one_read_folds_to_the_same_requests(self):
        short = self.split([[write(1)] + [read(0x20)] * 5 + [write(2)]])
        long = self.split([[write(1)] + [read(0x20)] * 9 + [write(2)]])
        self.assertEqual([k for k, _ in short[0]], [k for k, _ in long[0]])


class Comparing(unittest.TestCase):
    def run_compare(self, stock_reqs, fixture_reqs, n=2):
        with tempfile.TemporaryDirectory() as t:
            sr, _ = Q.split_requests(trace_file(t, "s.jsonl", stock_reqs), n)
            fr, _ = Q.split_requests(trace_file(t, "f.jsonl", fixture_reqs), n)
        o = {i: obs() for i in range(n)}
        return Q.compare(scenarios(n), o, sr, dict(o), fr)

    def test_equal_requests_match(self):
        recs = [[write(1), read(5)], [write(2)]]
        bad, ran = self.run_compare(recs, recs)
        self.assertEqual(dict(bad), {})
        self.assertEqual(ran["fn_022c40"], 2)

    def test_a_different_write_value_is_a_difference(self):
        bad, _ = self.run_compare([[write(1)], [write(2)]], [[write(1)], [write(3)]])
        self.assertEqual(list(bad), ["fn_022c40#1"])
        self.assertIn("requests differ at 0", bad["fn_022c40#1"][0])

    def test_a_different_return_is_a_difference(self):
        with tempfile.TemporaryDirectory() as t:
            r, _ = Q.split_requests(trace_file(t, "s.jsonl", [[write(1)]]), 1)
        bad, _ = Q.compare(scenarios(1), {0: obs(1)}, r, {0: obs(2)}, r)
        self.assertIn("ret: stock 1 fixture 2", bad["fn_022c40#0"][0])

    def test_a_scenario_that_did_not_run_is_reported(self):
        bad, ran = Q.compare(scenarios(1), {0: obs()}, {}, {0: {"status": "no result"}}, {})
        self.assertIn("fixture did not run", bad["fn_022c40#0"][0])
        self.assertEqual(sum(ran.values()), 0)


class Plan(unittest.TestCase):
    def test_the_excluded_routines_are_the_specs_seven(self):
        out = {Q.FUNCS[n][0] for n in set(Q.EXCLUDED) | Q.ENDS_MACHINE}
        self.assertEqual(out, {0x81022CC8, 0x81022D30, 0x81022DDC, 0x81022E08, 0x81022EB8, 0x8102308C, 0x8102324C})

    def test_default_seeds_give_242_scenarios_over_25_routines(self):
        sc = Q.make_scenarios(12, [])
        self.assertEqual((len(sc), len({s.name for s in sc})), (242, 25))


if __name__ == "__main__":
    unittest.main()
