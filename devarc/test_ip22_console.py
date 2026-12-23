"""The Indy and Indigo2 stage reads its console (SCC channel B) as well as writing it: arcinst's menus take their keys there.

devarc is a no_std binary with no host test harness, so this reads the source.
"""
import pathlib
import unittest

STAGE = (pathlib.Path(__file__).resolve().parent / "src/ip22.rs").read_text()


class ConsoleReceiverTests(unittest.TestCase):
    def test_the_boot_turns_the_channels_receiver_on_beside_its_transmitter(self):
        boot = STAGE[STAGE.index("fn boot() -> !"):]
        self.assertIn("scc_cmd(5, 0x68)", boot)
        self.assertIn("scc_cmd(3, 0xc1)", boot)
        self.assertLess(boot.index("scc_cmd(3, 0xc1)"), boot.index("arcfw::p!"))


if __name__ == "__main__":
    unittest.main()
