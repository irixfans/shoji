"""The ship crime.sys and crime.dll answer no diagnostic request: the byte-rule probe (`IOCTL_PROBE`) and the code that runs and
asks for it are behind the `test-hooks` feature, as `IOCTL_SAY` is. Run `python3 -m unittest test_ship` in this directory."""
import re
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SYS = (HERE / "src/lib.rs").read_text().splitlines()
DLL = (HERE.parent / "crime-dll/src/lib.rs").read_text().splitlines()
HOOKS = '#[cfg(feature = "test-hooks")]'


def gated(lines, pattern):
    """Every line matching `pattern` is the item after a test-hooks attribute (doc comments and other attributes between)."""
    hits = [i for i, l in enumerate(lines) if re.search(pattern, l)]
    assert hits, pattern
    for i in hits:
        j = i - 1
        while lines[j].lstrip().startswith(("///", "//", "#[")) and lines[j].strip() != HOOKS:
            j -= 1
        if lines[j].strip() != HOOKS:
            return False
    return True


class ShipCrime(unittest.TestCase):
    def test_the_miniport_answers_the_probe_request_only_in_a_bench_build(self):
        self.assertTrue(gated(SYS, r"^\s*IOCTL_PROBE =>"))

    def test_the_miniport_carries_the_probe_only_in_a_bench_build(self):
        for pattern in (r"fn run_probe\(", r"^struct Three\(", r"^impl Three ", r"^impl crime::Io for Three", r"^use crime::probe;"):
            self.assertTrue(gated(SYS, pattern), pattern)

    def test_the_miniport_imports_the_request_code_only_in_a_bench_build(self):
        self.assertTrue(gated(SYS, r"^use .*IOCTL_PROBE"))

    def test_the_display_driver_asks_for_the_probe_only_in_a_bench_build(self):
        self.assertTrue(gated(DLL, r"fn probe\(&self\)"))
        self.assertTrue(gated(DLL, r"^use .*IOCTL_PROBE"))


class SayLine(unittest.TestCase):
    def test_the_miniport_prints_a_bench_request_whole(self):
        # gdiscene and glscene send every count line in one request; a private 128-byte copy cut it mid-line
        body = "\n".join(SYS[next(i for i, l in enumerate(SYS) if re.search(r"^\s*IOCTL_SAY =>", l)):][:12])
        self.assertIn("port_core::req::say_line(", body)
        self.assertNotIn("[0u8; 128]", body)


if __name__ == "__main__":
    unittest.main()
