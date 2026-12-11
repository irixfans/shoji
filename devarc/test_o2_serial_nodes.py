"""The O2 tree lists MACE's two UARTs only with the HAL that reports the same ranges.

devarc is a no_std binary with no host test harness, so this reads the source: the nodes' port starts and length must be the ranges
ip32/hal reports with HalReportResourceUsage, and both must be mace's UART addresses.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/o2tree.rs").read_text()
MACE = (ROOT / "crates/mace/src/lib.rs").read_text()
HAL_SERIAL = (ROOT / "ip32/hal/src/serial.rs").read_text()
EXPORTS = (ROOT / "ip32/hal/src/exports.rs").read_text()


def const(source, name):
    m = re.search(rf"const {name}: [^=]+= ([^;]+);", source)
    assert m, name
    return m.group(1)


class SerialNodeTests(unittest.TestCase):
    def test_the_nodes_are_the_uarts_the_hal_reports(self):
        tree = [int(x.replace("_", ""), 16) for x in re.findall(r"0x([0-9a-f_]+)", const(TREE, r"UART_PHYS"))]
        mace = [int(const(MACE, n).replace("0x", "").replace("_", ""), 16) for n in ("UART1", "UART2")]
        self.assertEqual(tree, mace)
        self.assertIn("[UART1, UART2]", HAL_SERIAL)
        self.assertEqual(int(const(TREE, "UART_LEN"), 16), int(const(MACE, "PORT_LEN").replace("0x", ""), 16))

    def test_each_uart_is_a_serial_controller_named_as_the_stock_prom_names_it(self):
        self.assertIn('SERIAL_CONTROLLER, INPUT | OUTPUT, key as u32, "MACE-16550"', TREE)

    def test_the_node_carries_a_port_the_clock_and_the_uarts_isa_interrupt(self):
        call = re.search(r"resource_list\(&mut res, ([^;]+)\);", TREE).group(1)
        self.assertIn("(1, [*base, 0, UART_LEN])", call)
        self.assertIn("(2, [UART_LEVEL[key], UART_LEVEL[key], 0])", call)
        self.assertEqual(const(TREE, "UART_CLOCK"), "1_843_200")

    def test_the_interrupt_levels_are_the_hals_bus_levels_for_isa_bits_20_and_26(self):
        # HalGetInterruptVector reads levels 32..63 as MACE ISA bits 0..31 (ip32/hal irq.rs from_bus_level)
        self.assertEqual(const(TREE, "UART_LEVEL"), "[32 + 20, 32 + 26]")
        self.assertIn("32..=63 => Source::Isa((level - 32) as u8)", (ROOT / "ip32/hal/src/irq.rs").read_text())

    def test_the_hal_reports_the_ranges_and_sets_the_debuggers_port(self):
        self.assertIn("report_hal_resources(banner::NAME, &serial::uart_ranges())", EXPORTS)
        self.assertIn("KdComPortInUse = serial::debugger_port();", EXPORTS)


if __name__ == "__main__":
    unittest.main()
