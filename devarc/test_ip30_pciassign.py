"""The Octane stage places the cards' BARs behind the PCI module's and the adapter's Bridge by the PROM's rule (crates/pciprom), and keeps a display
card's 16 MiB frame buffer clear of its register BAR.

devarc is a no_std binary with no host test harness, so this reads the source: `python3 -m unittest test_ip30_pciassign` in this directory."""
import pathlib
import re
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SRC = (HERE / "src" / "ip30.rs").read_text()


def probe_expansions():
    body = SRC[SRC.index("fn probe_expansions("):]
    return body[: body.index("\n}\n")]


class PciAssign(unittest.TestCase):
    def test_the_pass_runs_only_where_the_proms_does_and_only_over_slots_a_guarded_read_found(self):
        body = probe_expansions()
        self.assertIn("pciprom::runs_for(raw.swap_bytes(), status)", body)
        self.assertIn("pciprom::assign(&mut ExpansionBridge(base), present,", body)
        self.assertLess(body.index("present |= 1 << d"), body.index("pciprom::assign("))

    def test_the_status_word_is_read_after_the_hand_off_at_its_own_offset(self):
        body = probe_expansions()
        self.assertLess(body.index("hand_off_bridge_at(base)"), body.index("read_volatile((base + 0x8)"))

    def test_the_bridge_impl_uses_the_slot_and_device_register_layout(self):
        impl = SRC[SRC.index("impl pciprom::Bridge for ExpansionBridge"):]
        impl = impl[: impl.index("\n}\n")]
        self.assertIn("(self.0 + cfg(slot, reg))", impl)
        self.assertIn("(self.0 + 0x200 + 8 * slot)", impl)

    def test_the_crate_is_a_dependency_of_the_ip30_feature_only(self):
        toml = (HERE / "Cargo.toml").read_text()
        self.assertRegex(toml, r'(?m)^ip30 = \[.*"dep:pciprom".*\]$')
        self.assertEqual(toml.count('"dep:pciprom"'), 1)
        self.assertRegex(toml, r'(?m)^pciprom = \{ path = "\.\./crates/pciprom", optional = true \}$')


class DisplayCard(unittest.TestCase):
    def const(self, name):
        m = re.search(rf"const {name}: u32 = 0x([0-9a-f_]+);", SRC)
        self.assertIsNotNone(m, name)
        return int(m.group(1).replace("_", ""), 16)

    def test_the_register_bar_is_past_a_full_16_mib_frame_buffer(self):
        bar0, bar2 = self.const("VGA_BAR0"), self.const("VGA_BAR2")
        self.assertGreaterEqual(bar2, bar0 + (16 << 20))
        self.assertEqual(bar0 % (16 << 20), 0, "a BAR is aligned to its size")

    def test_both_bars_are_placed_from_those_constants(self):
        self.assertIn("bridge32(cfg(d as u32, 0x10), VGA_BAR0);", SRC)
        self.assertIn("bridge32(cfg(d as u32, 0x18), VGA_BAR2);", SRC)

    def test_neither_overlaps_the_ioc3_the_isp1040s_or_the_rad1(self):
        for fixed in (0x1000_0000, 0x1020_0000, 0x1060_0000):
            self.assertLess(self.const("VGA_BAR2") + 0x1000, fixed)


if __name__ == "__main__":
    unittest.main()
