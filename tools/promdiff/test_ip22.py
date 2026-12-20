"""The Indigo2's Rev E scenario table: `python3 -m unittest test_ip22` (needs unicorn, as the harness does)."""
import importlib.util
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)


@unittest.skipUnless(importlib.util.find_spec("unicorn"), "needs unicorn")
class ReveScenarios(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import harness
        harness.use_profile("ip22")
        import scenarios_ip22
        cls.s = scenarios_ip22
        cls.H = harness

    def test_every_function_the_rev_e_modules_rebuild_has_a_scenario(self):
        have = {x.function for x in self.s.ALL}
        self.assertEqual(sorted(hex(f) for f in self.s.REBUILT - have), [])

    def test_every_scenario_runs_a_function_of_the_rev_e_list(self):
        starts = {o for o, _ in self.s.revemap.functions(os.path.join(self.s.PROM, "functions-reve.txt"))}
        self.assertEqual(sorted(hex(x.function) for x in self.s.ALL if x.function not in starts), [])

    def test_a_scenario_moves_with_its_routine_its_callees_and_the_code_it_patches(self):
        a, b = sorted(self.s.PAIRS)[1:3]
        sc = self.H.Scenario(name="t", function=a, stubs={b: 1}, real=(b,), entry=a + 4,
                             patch=[(a + 8, b"\1\2\3\4"), (0x7EEF0, b"\5\6\7\x08")])
        got = self.s.build(sc, {"name": "reve.t", "function": self.s.PAIRS[a]}, self.s.PAIRS[a])
        self.assertEqual((got.function, got.entry, set(got.stubs), got.real), (self.s.PAIRS[a], self.s.PAIRS[a] + 4, {self.s.PAIRS[b]}, (self.s.PAIRS[b],)))
        self.assertEqual([o for o, _ in got.patch], [self.s.PAIRS[a] + 8, 0x7EEF0])

    def test_a_pointer_to_a_routine_moves_with_it_and_one_with_no_counterpart_goes_to_an_unpaired_routine(self):
        a = sorted(self.s.PAIRS)[1]
        lost = self.s.LOST[3]
        sc = self.H.Scenario(name="t", function=a, stubs={lost: 0}, args=(0xFFFFFFFF9FC00000 | a,),
                             init=[(0x1000, (0x9FC00000 | lost).to_bytes(4, "big"))])
        got = self.s.build(sc, {"name": "t", "function": self.s.PAIRS[a]}, self.s.PAIRS[a])
        free = self.s.FREE[3]
        self.assertEqual(got.args, (0xFFFFFFFF9FC00000 | self.s.PAIRS[a],))
        self.assertEqual(got.init, [(0x1000, (0x9FC00000 | free).to_bytes(4, "big"))])
        self.assertIn(free, got.stubs)
        self.assertNotIn(free, self.s.PAIRS.values())

    def test_an_address_that_is_no_routine_is_refused(self):
        with self.assertRaises(self.s.Unmoved):
            self.s.place(0x4)


if __name__ == "__main__":
    unittest.main()
