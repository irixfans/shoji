"""The IP35 stage gives the VPro (V12) a text-mode frame: odsy.sys maps it for Setup's text mode, and a node without one ends in
STATUS_NOT_IMPLEMENTED (0xc0000002) at the first video call.

devarc is a no_std binary with no host test harness, so this reads the source. The node's words round-trip in crates/odsy
(display.rs); here: the stage takes the frame for the board, names it in a version 3 node, keeps it in the memory list before the
tree is built, and the frame fits the RAM the stage describes. `python3 -m unittest test_ip35_vpro` in this directory."""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/ip35.rs").read_text()
SHADOW = (ROOT / "devarc/src/shadow.rs").read_text()
MAIN = (ROOT / "devarc/src/main.rs").read_text()
CARGO = (ROOT / "devarc/Cargo.toml").read_text()
BUILD = (ROOT / "tools/toolchain/build-all.sh").read_text()


def body(src, head):
    at = src.index(head)
    return src[at : src.index("\n}\n", at)]


def cfg_before(src, item):
    """The `#[cfg(...)]` line above `item`."""
    return re.search(r"#\[cfg\(([^\n]*)\)\]\n(?:///[^\n]*\n)*\s*" + re.escape(item), src).group(1)


def const(src, name):
    m = re.search(r"const %s: u32 = (\d+) << (\d+);" % name, src)
    return int(m.group(1)) << int(m.group(2))


class NodeNamesTheFrame(unittest.TestCase):
    def test_the_board_gets_a_frame_from_the_reserve_and_names_it_in_a_version_3_node(self):
        boot = TREE[TREE.index("let display = start_vpro()") :]
        self.assertIn("with_shadow(frames.take(crate::shadow::GEOMETRY))", boot[:300])
        self.assertIn("words_shadow()", body(TREE, "fn display_words("))

    def test_a_board_without_a_frame_keeps_the_version_1_and_2_node(self):
        words = body(TREE, "fn display_words(")
        self.assertIn("Shadow::NONE", words)
        self.assertIn("VERSION_2", words)

    def test_the_node_array_holds_the_version_3_words(self):
        n = re.search(r"const DISPLAY_WORDS: usize = (\d+);", TREE)
        self.assertIsNotNone(n)
        self.assertGreaterEqual(int(n.group(1)), 6 + 9 + 2)


class FrameIsKept(unittest.TestCase):
    def test_the_frame_is_kept_after_the_layout_exists_and_before_the_tree_is_built(self):
        boot = TREE[TREE.index("st.layout = Layout {") :]
        keep = boot.index("crate::shadow::keep_all(&mut st.layout, &frames)")
        self.assertLess(keep, boot.index("build_tree(st,"))
        self.assertEqual(cfg_before(TREE, "if !crate::shadow::keep_all"), 'feature = "vpro"')

    def test_the_reserve_is_made_where_the_display_is_computed_and_ends_under_256_mib(self):
        self.assertRegex(TREE, r'#\[cfg\(feature = "vpro"\)\]\n\s*let mut frames = shadow_refresh::Reserve::new\(plat\.ram_bytes\.min\(RAM_BYTES\)\);')

    def test_the_shadow_module_is_built_and_keeps_every_frame_for_this_stage(self):
        self.assertRegex(MAIN, r'cfg\(any\([^\n]*all\(feature = "ip35", feature = "vpro"\)[^\n]*\)\)\]\nmod shadow;')
        self.assertRegex(cfg_before(SHADOW, "pub fn keep_all"), r'all\(feature = "ip35", feature = "vpro"\)')

    def test_the_vpro_feature_pulls_in_the_reserve(self):
        self.assertIn("dep:shadow-refresh", re.search(r"^vpro = \[(.*)\]$", CARGO, re.M).group(1))

    def test_the_build_runs_this_test(self):
        self.assertIn("test_ip35_vpro", BUILD)


class FrameFits(unittest.TestCase):
    """The pair of TLB pages MmMapVideoDisplay maps (shadow-refresh `Shadow::below`) is on its own boundary below the RAM top."""

    def test_the_frame_pair_sits_between_the_firmware_pages_and_the_top_of_the_stages_ram(self):
        ram = const(TREE, "RAM_BYTES")
        geo = re.search(r"width: (\d+), height: (\d+), bytes_per_pixel: (\d+)", SHADOW)
        size = int(geo.group(1)) * int(geo.group(2)) * int(geo.group(3))
        page, left = 4096, (size - 1) >> 13
        while left:
            left >>= 2
            page <<= 2
        pair = 2 * page
        reserve = -(-size // pair) * pair
        base = ram // pair * pair - reserve
        self.assertEqual((base % pair, base + size <= ram), (0, True))
        # the highest fixed descriptor: the staged layer and the way back to IRIX (chain, irix) end below 8 MiB
        self.assertGreater(base, 8 << 20)


if __name__ == "__main__":
    unittest.main()
