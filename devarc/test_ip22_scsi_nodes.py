"""The Indigo2's tree lists the HPC3's second SCSI port as a second adapter node, with the disks the stage finds on it; the Indy's lists one.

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

    def test_the_stage_scans_one_port_on_the_indy_and_both_on_the_indigo2(self):
        self.assertRegex(TREE, r'#\[cfg\(feature = "indigo2"\)\]\s*const PORTS: usize = 2;\s*#\[cfg\(not\(feature = "indigo2"\)\)\]\s*const PORTS: usize = 1;')
        self.assertIn("for port in 0..PORTS", TREE)
        self.assertIn("HpcLayout::SCSI[port]", TREE)

    def test_a_disk_hangs_under_the_adapter_of_its_port_and_keeps_its_port_for_reads(self):
        self.assertIn("adapters[port]", TREE)
        self.assertRegex(TREE, r"WdDisk \{ port, target")
        self.assertIn("scsi(self.port, self.target,", TREE)
        self.assertNotIn("ctl()", TREE, "one global controller reads every disk from port 0")

    def test_a_disk_behind_the_second_port_is_read_once_before_nt_starts(self):
        at = TREE.index("if port > 0 && typ == 0")
        body = TREE[at : at + 600]
        self.assertIn(".read(0, &mut sector)", body)
        self.assertIn("55aa", body)


if __name__ == "__main__":
    unittest.main()
