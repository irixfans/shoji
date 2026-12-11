"""The PIC boards' tree lists the IOC4's UART 1 with the interrupt level the HAL translates.

devarc is a no_std binary with no host test harness, so this reads the source: the node's port is UART 1 at the IOC4's BAR0 and
its Interrupt descriptor is the INTA pin plus one, which ip35/hal's from_bus_level reads as pin level - 1.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
PIC = (ROOT / "devarc/src/ip53.rs").read_text()
TREE = (ROOT / "devarc/src/ip35.rs").read_text()
HAL_IRQ = (ROOT / "ip35/hal/src/irq.rs").read_text()


class SerialNodeTests(unittest.TestCase):
    def test_the_node_is_uart_1_at_the_ioc4_bar_with_its_pin_plus_one_as_the_level(self):
        body = re.search(r"pub fn uart_node\(.*?\n}\n", PIC, re.S).group(0)
        self.assertIn("let level = IOC4_PIN + 1;", body)
        self.assertIn("(1, [IOC4_BAR0 + ioc4::uart(1) as u32, 0, ioc4::uart::PORT_LEN])", body)
        self.assertIn("(2, [level, level, 0])", body)

    def test_the_hal_reads_the_level_as_the_pin_plus_one(self):
        self.assertIn("let pin = level as u8 - 1;", HAL_IRQ)

    def test_the_node_sits_under_the_first_pci_bus_of_a_pic_board_only(self):
        block = re.search(r'#\[cfg\(feature = "pic"\)\]\s+if bus == 0 \{.*?\n        \}', TREE, re.S).group(0)
        self.assertIn("ip53::uart_node", block)
        self.assertIn('SERIAL_CONTROLLER, INPUT | OUTPUT, 0, "IOC4-UART"', block)


if __name__ == "__main__":
    unittest.main()
