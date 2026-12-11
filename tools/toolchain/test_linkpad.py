"""linkpad.py links again with leading padding when LINK32 says "Cannot adjust code" (python3 -I tools/toolchain/test_linkpad.py).

The stand-in linker fails as LINK32 2.42 did for the Octane's HAL: sweeping 0 to 1100 words of leading padding in front of the
objects, the link failed for 29 to 32 and 57 to 64 words (and the same plus 1024, one page), with error 101 in the last pages."""
import io
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import coff  # noqa: E402
import linkpad  # noqa: E402

# the padding that failed, modulo a page of 1024 words
FAILING = [*range(29, 33), *range(57, 65)]
MESSAGE = "sw.dll() : error 101: Cannot adjust code for (.text) @ offset=0x0002e000, va=0x00001000"

# a linker whose layout is `base` words further along than the Octane HAL's: it counts the padding it is given
FAKE = """
import sys
base, pad = int(sys.argv[1]), sys.argv[2:]
words = (len(open(pad[0], "rb").read()) - 64) // 4 if pad else 0
print("Microsoft(R) Windows NT Linker Version 2.42")
if "--other" in sys.argv:
    print("sw.dll() : error 126: Unknown switch")
    sys.exit(1)
if (base + words) % 1024 in @FAILING@:
    print(@MESSAGE@)
    sys.exit(1)
"""


class Pad(unittest.TestCase):
    def test_the_padding_object_is_a_code_section_of_no_ops(self):
        for words in (1, 5, 64):
            obj = coff.Obj(linkpad.pad_object(words))
            (text,) = obj.sections
            self.assertEqual((text.name, text.size, text.is_code), (".text", 4 * words, True))
            self.assertEqual(text.data, bytes(4 * words))
            self.assertEqual(obj.symbols, [])


class Link(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = pathlib.Path(tmp.name)
        self.fake = self.dir / "fake.py"
        self.fake.write_text(FAKE.replace("@FAILING@", repr(FAILING)).replace("@MESSAGE@", repr(MESSAGE)))
        self.pad = str(self.dir / "pad.obj")

    def cmd(self, base, *extra):
        return [sys.executable, "-I", str(self.fake), str(base), linkpad.TOKEN, *extra]

    def test_a_layout_that_links_gets_no_padding(self):
        rc, words, _ = linkpad.link(self.cmd(0), self.pad, 64, log=io.StringIO())
        self.assertEqual((rc, words), (0, 0))
        self.assertFalse(pathlib.Path(self.pad).exists())

    def test_a_layout_inside_a_failing_window_gets_the_smallest_padding_that_links(self):
        for base, want in ((29, 4), (31, 2), (32, 1), (57, 8), (60, 5), (1053, 4)):
            with self.subTest(base=base):
                rc, words, out = linkpad.link(self.cmd(base), self.pad, 64, log=io.StringIO())
                self.assertEqual((rc, words), (0, want))
                self.assertEqual(len(pathlib.Path(self.pad).read_bytes()), 64 + 4 * want)
                self.assertIn("Linker Version", out)

    def test_padding_that_never_links_fails_and_says_so(self):
        rc, words, out = linkpad.link(self.cmd(29), self.pad, 2, log=io.StringIO())
        self.assertEqual((rc, words), (1, 2))
        self.assertIn("error 101", out)

    def test_each_failed_attempt_is_reported(self):
        log = io.StringIO()
        linkpad.link(self.cmd(31), self.pad, 64, log=log)
        self.assertEqual(log.getvalue().count("cannot place the code"), 2)
        self.assertIn("error 101: Cannot adjust code", log.getvalue())

    def test_another_error_is_not_retried(self):
        rc, words, _ = linkpad.link(self.cmd(0, "--other"), self.pad, 64, log=io.StringIO())
        self.assertEqual((rc, words), (1, 0))

    def test_the_command_line_run_prints_the_link_and_the_padding_used(self):
        cmd = [sys.executable, "-I", str(HERE / "linkpad.py"), "--pad", self.pad, "--"] + self.cmd(29)
        r = subprocess.run(cmd, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("linked with 4 words of leading padding", r.stderr)
        self.assertIn("cannot place the code", r.stderr)


if __name__ == "__main__":
    unittest.main()
