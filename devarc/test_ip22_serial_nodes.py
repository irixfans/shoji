"""The Indy's and the Indigo2's trees both list the SCC's two channels.

devarc is a no_std binary with no host test harness, so this reads the source: the loop that adds the nodes carries no
board feature, and the interrupt the nodes name is one the HAL turns into a vector on either board.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/ip22.rs").read_text()
NODES = (ROOT / "ip22/hal/src/nodes.rs").read_text()


class SerialNodeTests(unittest.TestCase):
    def test_the_channel_loop_has_no_board_gate(self):
        at = TREE.index("for n in 0..nodes::SCC_PORTS.len()")
        self.assertNotIn("cfg(", TREE[TREE.rindex("\n", 0, TREE.rindex("\n", 0, at)) : at])
        self.assertIn("nodes::SERIAL_NODE", TREE[at : at + 300])

    def test_the_nodes_name_mappable_0_bit_5_as_level_2_vector_5(self):
        self.assertRegex(NODES, re.compile(r"const SCC_INTERRUPT: \[u32; 3\] = \[2, 5, 0\];"))


if __name__ == "__main__":
    unittest.main()
