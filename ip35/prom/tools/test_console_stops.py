import unittest

import console_stops


def store(n, ic, pa, ch):
    return '{"n":%d,"ic":%d,"k":"ram","pc":"0x1","va":"0x2","pa":"%#x","w":1,"d":"w","v":"%#x"}\n' % (n, ic, pa, ord(ch))


class RunsTest(unittest.TestCase):
    def test_a_run_ends_at_its_last_byte_and_a_jump_starts_another(self):
        lines = [store(1, 10, 0x100, "O"), store(2, 11, 0x101, "K"), store(3, 12, 0x200, "O"), store(4, 13, 0x201, "K")]
        self.assertEqual(list(console_stops.runs(lines)), [(2, 11, 0x101, "OK"), (4, 13, 0x201, "OK")])

    def test_other_widths_and_loads_are_not_text(self):
        wide = '{"n":5,"ic":1,"k":"ram","pc":"0x1","va":"0x2","pa":"0x102","w":8,"d":"w","v":"0x41"}\n'
        load = store(6, 2, 0x102, "A").replace('"d":"w"', '"d":"r"')
        self.assertEqual(list(console_stops.runs([store(1, 1, 0x100, "A"), wide, load])), [(1, 1, 0x100, "A")])

    def test_cut_ends_at_the_third_run_and_keeps_the_header(self):
        import os
        import tempfile
        recs = [store(i, i, 0x100 + i, c) for i, c in enumerate("OK", 1)]
        recs += [store(i + 10, i + 10, 0x200 + i, c) for i, c in enumerate("OK", 1)]
        recs += [store(i + 20, i + 20, 0x300 + i, c) for i, c in enumerate("OK", 1)] + [store(30, 30, 0x400, "X")]
        with tempfile.TemporaryDirectory() as d:
            src, dst = os.path.join(d, "t"), os.path.join(d, "c")
            open(src, "w").write('{"schema":"prom-trace-draft/1"}\n' + "".join(recs))
            self.assertEqual(console_stops.main(["x", src, "OK", "--cut", dst, "--copy", "3"]), 0)
            lines = open(dst).read().splitlines()
            self.assertEqual(lines[0], '{"schema":"prom-trace-draft/1"}')
            self.assertEqual(lines[-1], '{"k":"end","n":22,"ic":22,"stop":"text"}')
            self.assertEqual(len(lines), 1 + 6 + 1)


if __name__ == "__main__":
    unittest.main()
