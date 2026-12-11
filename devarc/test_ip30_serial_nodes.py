"""The Octane tree's IOC3 UART nodes carry the interrupt level the HAL translates, not the raw Bridge pin.

devarc is a no_std binary with no host test harness, so this reads the source: the Interrupt descriptor's level is the IOC3's
Bridge pin plus one (what HalAssignSlotResources gives a card and ip30/hal's from_bus_level takes), and that pin is the
platform's default.
"""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
TREE = (ROOT / "devarc/src/ip30.rs").read_text()
HAL_IRQ = (ROOT / "ip30/hal/src/irq.rs").read_text()
HAL_PLATFORM = (ROOT / "ip30/hal/src/platform.rs").read_text()


class SerialNodeTests(unittest.TestCase):
    def test_the_interrupt_level_is_the_ioc3_pin_plus_one(self):
        call = re.search(r'resource_list\(&mut res, &\[\(1, \[IOC3_BAR \+ off[^;]+', TREE).group(0)
        self.assertIn("(2, [IOC3_PIN + 1, IOC3_PIN + 1, 0xffff_ffff])", call)

    def test_the_hal_reads_a_level_as_the_pin_plus_one(self):
        self.assertIn("let pin = level as u8 - 1;", HAL_IRQ)

    def test_the_pin_is_the_one_the_hal_defaults_to(self):
        pin = int(re.search(r"const IOC3_PIN: u32 = (\d+);", TREE).group(1))
        self.assertIn(f"ioc3_pin: {pin},", HAL_PLATFORM)


if __name__ == "__main__":
    unittest.main()
