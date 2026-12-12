"""The IP35 stage's tree names what Setup and the drivers look for: the Cirrus card, the USB keyboard and pointer, the IOC3 ports.

devarc is a no_std binary with no host test harness, so this reads the source. The names and resource lists themselves are in
ip35/hal/src/stage_nodes.rs, which the stage includes with #[path] and the HAL's host tests run.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/ip35.rs").read_text()
PIC = (ROOT / "devarc/src/ip53.rs").read_text()
SHARED = (ROOT / "ip35/hal/src/stage_nodes.rs").read_text()


def tree_fn():
    return re.search(r"fn build_tree\(.*?\n}\n", TREE, re.S).group(0)


class DisplayNodeTests(unittest.TestCase):
    def test_the_stage_includes_the_file_the_hal_tests_run(self):
        self.assertIn('#[path = "../../ip35/hal/src/stage_nodes.rs"]\nmod stage_nodes;', TREE)

    def test_a_pci_display_is_named_from_its_ids_not_always_for_vga_sys(self):
        body = tree_fn()
        self.assertIn("stage_nodes::display_name(vendor, device)", body)
        self.assertNotIn('DISPLAY_CONTROLLER, OUTPUT, 0, "S3"', body)
        self.assertIn('pub const CIRRUS: (u16, u16) = (0x1013, 0x00b8);', SHARED)

    def test_both_probes_record_the_ids_of_the_card_they_found(self):
        self.assertIn("plat.vga = Some((s.vendor, s.device));", TREE)
        self.assertIn("plat.vga = Some((id as u16, (id >> 16) as u16));", PIC)

    def test_no_stand_in_node_goes_ahead_of_an_xio_boards_controller(self):
        self.assertNotIn("G364", TREE)


class ScsiAdapterNumberTests(unittest.TestCase):
    def test_the_fuels_option_cards_number_after_the_onboard_chip_and_the_chip_is_probed_first(self):
        probe = re.search(r"fn probe_xbridge\(.*?\n}\n", TREE, re.S).group(0)
        self.assertIn("stage_nodes::option_card_number(cfg!(feature = \"fuel\"), cards)", probe)
        self.assertLess(probe.index("start_onboard("), probe.index("Isp::start("))

    def test_a_disk_is_on_the_onboard_chip_only_by_its_adapter_number_not_by_the_chip_being_up(self):
        body = re.search(r"fn publish_disks\(.*?\n}\n", TREE, re.S).group(0)
        self.assertIn("*ONBOARD_UP.m() && card < stage_nodes::ONBOARD_BUSES", body)
        self.assertIn("ISPS.m()[card - stage_nodes::option_card_number(cfg!(feature = \"fuel\"), 0)]", body)

    def test_the_tree_names_each_adapter_for_its_own_driver_and_has_room_for_four(self):
        body = tree_fn()
        self.assertIn("let mut card_node = [usize::MAX; 4];", body)
        self.assertIn('stage_nodes::scsi_name(cfg!(feature = "fuel"), card)', body)


class UsbNodeTests(unittest.TestCase):
    def test_the_origin_300s_input_is_a_usb_keyboard_and_pointer_under_the_ioc3_head_adapter(self):
        block = re.search(r"    if ohci && !cad_duo[^{]*\{.*?\n    \}\n", tree_fn(), re.S).group(0)
        self.assertIn('KEYBOARD_CONTROLLER, INPUT, 0, "USB-OHCI"', block)
        self.assertIn('KEYBOARD_PERIPHERAL, INPUT, 0, "SGI-USB-KEYB"', block)
        self.assertIn('POINTER_CONTROLLER, INPUT, 0, "USB-OHCI"', block)
        self.assertIn('POINTER_PERIPHERAL, INPUT, 0, "SGI-USBM"', block)

    def test_the_controller_is_seen_by_its_pci_class_on_the_ioc3_head_only(self):
        probe = re.search(r"if s.present && s.class == CLASS_OHCI \{\n\s+plat.ohci = true;", TREE)
        self.assertIsNotNone(probe)


class Ioc3SerialNodeTests(unittest.TestCase):
    def test_both_ports_are_listed_under_pci_bus_1_of_the_xbridge_boards_with_the_cards_pin_plus_one(self):
        block = re.search(r'#\[cfg\(not\(feature = "pic"\)\)\]\s+if bus == 1 \{.*?\n        \}\n', tree_fn(), re.S).group(0)
        self.assertIn("[(stage_nodes::PORT_A, true), (stage_nodes::PORT_B, false)]", block)
        self.assertIn("stage_nodes::ioc3_uart_list(IOC3_BAR0, offset, IOC3_PIN + 1, &mut res)", block)
        self.assertIn('SERIAL_CONTROLLER, flags, key as u32, "IOC3-UART"', block)
        self.assertIn("CONSOLE_IN | CONSOLE_OUT", block)

    def test_the_bar_the_nodes_name_is_the_one_the_stage_programs(self):
        self.assertIn("bridge32(VA_HEAD_F, cfg(IOC3_DEV, 0x10), IOC3_BAR0);", TREE)
        self.assertIn("const IOC3_BAR0: u32 = 0x1000_0000;", TREE)

    def test_pci_bus_1_has_a_node_for_the_ports_to_sit_under(self):
        self.assertIn("let pci_buses = 0b11u8;", TREE)


if __name__ == "__main__":
    unittest.main()


class BehindBridgeTests(unittest.TestCase):
    def test_the_bus_behind_the_pci2050_has_an_arc_pci_node_numbered_as_nt_sees_it(self):
        body = re.search(r"pub fn pci_buses\(.*?\n}\n", PIC, re.S).group(0)
        self.assertIn("behind().map_or(0, |_| 1 << pics().buses())", body)

    def test_the_stage_sizes_the_secondary_window_from_the_bars_it_reads(self):
        body = re.search(r"fn probe_behind\(.*?\n}\n", PIC, re.S).group(0)
        for want in ("behind_mem_bars(", "pic::behind::mem_window(", "program_bridge_mem("):
            self.assertIn(want, body)

    def test_the_hal_places_secondary_bars_in_the_window_the_stage_programmed(self):
        exports = (ROOT / "ip35/hal/src/exports.rs").read_text()
        self.assertIn("ph.platform.behind_mem_range(&mut b)", exports)
        self.assertNotIn("MemPacker::within(pic::behind::MEM_BASE", exports)
