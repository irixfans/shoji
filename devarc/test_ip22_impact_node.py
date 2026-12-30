"""The Indigo2's stage describes an IMPACT board in the graphics slot, as it does an Express board, for mgras.sys.

devarc is a no_std binary with no host test harness, so this reads the source. The node's words are tested in crates/mgras
(display.rs); here: the feature exists and excludes the other boards, the board is probed by the GIO product word under the
bus-error guard, and the node carries the frame the layout keeps.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/ip22.rs").read_text()
CARGO = (ROOT / "devarc/Cargo.toml").read_text()
MAIN = (ROOT / "devarc/src/main.rs").read_text()
BUILD = (ROOT / "tools/toolchain/build-all.sh").read_text()


def body(src, head):
    at = src.index(head)
    return src[at : src.index("\n}\n", at)]


class ImpactNodeTests(unittest.TestCase):
    def test_the_feature_pulls_in_the_chip_crate_and_no_xio_window(self):
        m = re.search(r'^impact-gio = \[(.*)\]$', CARGO, re.M)
        self.assertIsNotNone(m)
        self.assertEqual(sorted(re.findall(r'"([^"]+)"', m.group(1))), ["dep:mgras", "dep:shadow-refresh"])

    def test_it_is_for_the_indigo2_and_excludes_the_other_boards(self):
        self.assertRegex(TREE, r'cfg\(all\(feature = "impact-gio", not\(feature = "indigo2"\)\)\)\]\s*compile_error!')
        self.assertRegex(TREE, r'cfg\(all\(feature = "impact-gio", any\(feature = "newport", feature = "gr2"\)\)\)\]\s*compile_error!')

    def test_the_slot_is_read_under_the_bus_error_guard_and_never_written(self):
        probe = body(TREE, "impl mmio::Io for GioProbe")
        self.assertIn("guarded_read(", probe)
        self.assertRegex(probe, r"fn io_write\([^)]*\) \{\s*unreachable!")

    def test_the_board_is_found_by_the_gio_product_word(self):
        find = body(TREE, "fn find_impact()")
        self.assertIn("mgras::probe_lane_on(&mut GioProbe, mgras::Host::Gio,", find)
        self.assertIn("mgras::display::Config::indigo2(0,", find)

    def test_the_node_is_the_displays_and_holds_the_frame_the_layout_kept(self):
        node = TREE[TREE.index('#[cfg(feature = "impact-gio")]\n    if let Some(c) = impact'):]
        self.assertIn("c.words_shadow()", node)
        self.assertIn("mgras::display::IDENTIFIER", node)
        boot = TREE[TREE.index("let impact = find_impact()") :]
        self.assertIn("crate::shadow::place(&mut st.layout,", boot[:400])
        self.assertLess(boot.index("shadow::place"), boot.index("build_tree("))

    def test_the_text_mode_frame_module_is_built_for_it(self):
        self.assertRegex(MAIN, r'cfg\(any\(feature = "ip27", [^\n]*all\(feature = "ip22", feature = "impact-gio"\)\)\)\]\nmod shadow;')

    def test_the_build_makes_the_stage_with_it_and_runs_this_test(self):
        self.assertIn("FEATURES=,impact-gio,indigo2 sh /src/devarc/build.sh ip22chain ", BUILD)
        self.assertIn("test_ip22_impact_node", BUILD)


if __name__ == "__main__":
    unittest.main()
