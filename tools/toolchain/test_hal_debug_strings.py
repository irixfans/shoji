"""check-hal.py fails a HAL image that carries the text of a debug build. Each port's list (PORT/hal-debug-strings.txt) is its own
because the trace and tick-log lines differ per port; these tests prove the search finds a string that is there (a negative
result means nothing otherwise) and that every list still matches its port's source (python3 -I tools/toolchain/test_hal_debug_strings.py)."""
import pathlib
import re
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE))
import debugstrings  # noqa: E402

PORTS = ("ip22", "ip27", "ip30", "ip32", "ip35")
# a PE-less stand-in for a ship image: code bytes and the few strings a HAL carries
SHIP = b"MZ\x00\x00.text\x00\x00KeUpdateSystemTime\x00HalInitSystem\x00Windy HAL: restarting, routine \x00\x00"


def strings(port):
    return debugstrings.load(ROOT / port / "hal-debug-strings.txt")


def sources(port):
    return {p: p.read_text() for p in (ROOT / port / "hal/src").rglob("*.rs")}


def trace_lines(port):
    """The format strings of the port's trace! calls."""
    return [m.group(1) for t in sources(port).values() for m in re.finditer(r'trace!\(\s*"((?:[^"\\]|\\.)*)"', t)]


class Search(unittest.TestCase):
    def test_a_string_in_the_image_is_found(self):
        self.assertEqual(debugstrings.found_in(SHIP + b"tick 5 rt 9\n", ["tick ", "pend0 "]), ["tick "])

    def test_a_trace_line_of_every_port_is_found_in_an_image_carrying_it(self):
        for port in PORTS:
            for s in strings(port):
                self.assertEqual(debugstrings.found_in(SHIP + s.encode("latin-1") + b"\x00", [s]), [s], (port, s))

    def test_an_image_without_them_is_clean(self):
        for port in PORTS:
            self.assertEqual(debugstrings.found_in(SHIP, strings(port)), [], port)

    def test_a_list_file_is_json_strings_with_comments(self):
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "s.txt"
            p.write_text('# c\n\n"tick "\n"a\\r\\n"\n')
            self.assertEqual(debugstrings.load(p), ["tick ", "a\r\n"])
            p.write_text('tick\n')
            with self.assertRaises(ValueError):
                debugstrings.load(p)
            p.write_text('""\n')
            with self.assertRaises(ValueError):
                debugstrings.load(p)


class ListsMatchSource(unittest.TestCase):
    def test_every_port_has_a_tick_string_and_every_string_is_in_its_source(self):
        for port in PORTS:
            text = "\n".join(sources(port).values())
            lits = strings(port)
            self.assertTrue([s for s in lits if s.startswith("tick")], port)
            for s in lits:
                # a byte string spells \r\n as an escape in the source
                self.assertIn(s.replace("\r", "\\r").replace("\n", "\\n"), text, (port, s))

    def test_every_trace_line_holds_one_of_its_ports_strings(self):
        for port in PORTS:
            lits = strings(port)
            for line in trace_lines(port):
                self.assertTrue([s for s in lits if s in line], (port, line))

    def test_the_ports_with_a_trace_feature_have_trace_lines_to_cover(self):
        # guards the regex above: a port whose trace! calls stopped matching would pass the test above with nothing to check
        for port in ("ip27", "ip30", "ip32", "ip35"):
            self.assertGreater(len(trace_lines(port)), 10, port)


if __name__ == "__main__":
    unittest.main()
