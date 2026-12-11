"""ip32/smoke/oemsetup.inf names the service key the driver writes its result under, and starts on demand. Run `python3 -m unittest` here."""
import re
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
INF = (HERE / "oemsetup.inf").read_text()
SRC = (HERE / "src/lib.rs").read_text()


def active(text):
    return "\n".join(l.split(";")[0].strip() for l in text.splitlines())


class SmokeInf(unittest.TestCase):
    def test_the_service_is_the_key_the_driver_writes_to(self):
        key = re.search(r'Services\\+(\w+)"\)', SRC)
        self.assertTrue(key)
        self.assertIn(f"AddService = {key.group(1)},", active(INF))

    def test_the_service_starts_on_demand_as_a_kernel_driver(self):
        a = active(INF)
        self.assertIn("StartType    = 3", a)
        self.assertIn("ServiceType  = 1", a)

    def test_the_built_file_is_copied_under_the_service_name(self):
        a = active(INF)
        self.assertIn("w2smoke.sys, smoke.sys", a)
        self.assertIn("smoke.sys = 1", a)
        self.assertIn(r"ServiceBinary = %12%\w2smoke.sys", a)

    def test_no_stock_file_is_copied(self):
        for stock in ("serial.sys", "i8042prt.sys", "jazzg364.sys", "vga.sys"):
            self.assertNotIn(stock, INF.lower())

    def test_an_answer_file_does_not_install_it(self):
        for d in HERE.parent.glob("setup*"):
            for f in d.rglob("*"):
                if f.is_file() and f.suffix.lower() in (".toml", ".txt", ".oem", ".sif"):
                    self.assertNotIn("smoke", f.read_text(errors="ignore").lower(), f)


if __name__ == "__main__":
    unittest.main()
