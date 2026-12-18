"""The Indigo2's tree lists the HPC3's second SCSI port as a second adapter node; the Indy's lists one.

devarc is a no_std binary with no host test harness, so this reads the source. The resource lists are tested in
ip22/hal (nodes) and the channel layouts in crates/hpc3.
"""
import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/ip22.rs").read_text()


class ScsiNodeTests(unittest.TestCase):
    def test_the_first_adapter_has_no_board_gate_and_key_0(self):
        at = TREE.index("nodes::scsi_resources(&mut res, 0)")
        self.assertIn("SCSI_ADAPTER, 0, 0, nodes::SCSI_NODE", TREE[at : at + 200])
        self.assertNotIn("cfg(", TREE[TREE.rindex("\n", 0, TREE.rindex("\n", 0, at)) : at])

    def test_the_second_adapter_is_the_indigo2s_alone_and_has_key_1(self):
        at = TREE.index("nodes::scsi_resources(&mut res, 1)")
        gate = TREE[TREE.rindex("#[cfg(", 0, at) : at]
        self.assertTrue(gate.startswith('#[cfg(feature = "indigo2")]'), gate)
        self.assertIn("SCSI_ADAPTER, 0, 1, nodes::SCSI_NODE", TREE[at : at + 200])
        self.assertEqual(TREE.count("nodes::scsi_resources("), 2)


if __name__ == "__main__":
    unittest.main()
