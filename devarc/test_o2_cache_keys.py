"""The O2 tree's cache keys agree with the HAL's idea of an R10000-family processor.

devarc is a no_std binary with no host test harness, so this reads the source: the tree must give the R10000 and R12000 a 64-byte
instruction line and the HAL's `is_r10000_family` must name the same implementations, or the HAL would sweep with the wrong stride.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/o2tree.rs").read_text()
HAL_CPU = (ROOT / "ip32/hal/src/cpu.rs").read_text()


def implementations(source, pattern):
    m = re.search(pattern, source, re.S)
    assert m, pattern
    return {int(x, 16) for x in re.findall(r"0x([0-9a-fA-F]+)", m.group(1))}


class CacheKeyTests(unittest.TestCase):
    def test_the_tree_widens_the_instruction_line_for_the_hals_r10000_family(self):
        tree = implementations(TREE, r"fn cache_keys.*?matches!\(prid >> 8 & 0xff, ([^)]*)\)")
        hal = implementations(HAL_CPU, r"fn is_r10000_family.*?matches!\(\(prid >> 8\) & 0xff, ([^)]*)\)")
        self.assertEqual(tree, {0x09, 0x0E})
        self.assertEqual(tree, hal)

    def test_only_the_instruction_side_changes(self):
        body = re.search(r"fn cache_keys.*?\n}\n", TREE, re.S).group(0)
        self.assertIn("{ 64 } else { 32 }", body)
        self.assertIn("(cache_key(32 << 10, i_line), cache_key(32 << 10, 32))", body)

    def test_both_cache_nodes_use_the_keys(self):
        self.assertNotIn("CACHE_KEY", TREE)
        self.assertIn("PRIMARY_ICACHE, 0, icache", TREE)
        self.assertIn("PRIMARY_DCACHE, 0, dcache", TREE)


if __name__ == "__main__":
    unittest.main()
