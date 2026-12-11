"""The O2 tree's network node carries the station address only when a source gave a valid one.

devarc is a no_std binary with no host test harness, so this reads the source: the node is the MACE Ethernet under the internal bus,
its block is arcfw's device block (which ndis-eth reads back in a host test), the PROM-carried layer takes the address from the PROM's
`eaddr` and drops an unreadable ID chip's ff:ff:ff:ff:ff:ff, and the stand-alone stage invents none.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/o2tree.rs").read_text()
PROM = (ROOT / "devarc/src/o2prom.rs").read_text()
STAGE = (ROOT / "devarc/src/o2.rs").read_text()
MACENET = (ROOT / "drivers/macenet/src/lib.rs").read_text()


class NetworkNodeTests(unittest.TestCase):
    def test_the_node_is_the_mace_ethernet_under_the_internal_bus(self):
        self.assertIn('t.add(Some(bus), CONTROLLER, NETWORK_CONTROLLER, IO, 0, "MACE-EC", &net[..k])', TREE)

    def test_the_block_is_the_six_byte_device_block_and_absent_without_an_address(self):
        self.assertIn("mac.map_or(0, |m| device_block(&mut net, &m))", TREE)

    def test_the_layer_takes_the_address_from_the_proms_eaddr_and_validates_it(self):
        m = re.search(r'let mac = st\.env\.first\(b"eaddr"\)([^;]+);', PROM)
        self.assertTrue(m)
        self.assertIn("ndis_eth::addr::parse", m.group(1))
        self.assertIn("ndis_eth::addr::validate(m).is_ok()", m.group(1))

    def test_the_environment_is_loaded_before_the_tree_reads_eaddr(self):
        self.assertLess(PROM.index("STORE.m().load(&mut st.env);"), PROM.index('st.env.first(b"eaddr")'))

    def test_the_stand_alone_stage_gives_no_address(self):
        call = re.search(r"o2tree::build\(st, [^;]+\);", STAGE).group(0)
        self.assertTrue(call.endswith(", None);"), call)

    def test_macenet_reads_the_node_after_the_registry_and_the_proms_eaddr(self):
        self.assertIn("addr::from_resource_list", MACENET)
        self.assertIn("&mut [&mut hal, &mut node]", MACENET)


if __name__ == "__main__":
    unittest.main()
