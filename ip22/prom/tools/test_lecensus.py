"""Run: python3 -m unittest test_lecensus (from this directory). With IP24PROM_PAYLOAD (the user's IP24 image) set, the committed
le-census.txt is also checked against what the image gives."""
import os
import struct
import tempfile
import unittest

import lecensus

HERE = os.path.dirname(os.path.abspath(__file__))
PROM = os.path.join(HERE, "..")
JR_RA = 0x03E00008
LW = 0x8C820000          # lw v0, 0(a0)
SW = 0xAC820000
NOP = 0


def i_type(op, off=0):
    return op << 26 | 4 << 21 | 2 << 16 | off


def jal(offset):
    return 3 << 26 | ((lecensus.BASE + offset) >> 2) & 0x03FFFFFF


def j(offset):
    return 2 << 26 | ((lecensus.BASE + offset) >> 2) & 0x03FFFFFF


def image(*funcs):
    """funcs: lists of words; each is padded to 16 bytes. Returns (image, function list text)."""
    words, rows = [], []
    for k, body in enumerate(funcs):
        body = list(body) + [JR_RA, NOP]
        body += [NOP] * (-len(body) % 4)
        rows.append("0x%05x 0x%x fn_%05x" % (len(words) * 4, len(body) * 4, len(words) * 4))
        words += body
    return struct.pack(">%dI" % len(words), *words), "\n".join(rows) + "\n"


class Census(unittest.TestCase):
    def run_census(self, *funcs, executed=()):
        data, listing = image(*funcs)
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "functions.txt")
            with open(path, "w") as f:
                f.write(listing)
            lines = lecensus.census(data, path, executed)
        return [l.split() for l in lines]

    def test_each_sub_word_class_is_counted_where_it_is(self):
        rows = self.run_census(
            [LW, SW],
            [i_type(0x20), i_type(0x24), i_type(0x28)],       # lb lbu sb
            [i_type(0x21), i_type(0x29)],                      # lh sh
            [i_type(0x22), i_type(0x26), i_type(0x2A), i_type(0x2E)],  # lwl lwr swl swr
            [i_type(0x37), i_type(0x3D)],                      # ld sdc1
        )
        counts = [tuple(int(x) for x in r[3:7]) for r in rows]
        self.assertEqual(counts, [(0, 0, 0, 0), (3, 0, 0, 0), (0, 2, 0, 0), (0, 0, 4, 0), (0, 0, 0, 2)])
        self.assertEqual([r[-1] for r in rows], ["closed", "order", "order", "order", "order"])

    def test_a_caller_of_an_order_function_is_word_not_closed(self):
        rows = self.run_census([LW], [i_type(0x20)], [jal(0), NOP], [jal(0x10), NOP], [j(0x10), NOP])
        self.assertEqual([r[-1] for r in rows], ["closed", "order", "closed", "word", "word"])

    def test_an_indirect_call_is_never_closed(self):
        rows = self.run_census([LW, 0x0040F809, NOP])        # jalr v0
        self.assertEqual((rows[0][7], rows[0][-1]), ("1", "word"))

    def test_a_jump_through_a_register_is_counted_and_a_return_is_not(self):
        rows = self.run_census([0x00400008, NOP])            # jr v0
        self.assertEqual(rows[0][8], "1")
        rows = self.run_census([LW])
        self.assertEqual(rows[0][8], "0")

    def test_recursion_does_not_hide_an_order_callee(self):
        rows = self.run_census([jal(0x10), NOP], [jal(0), i_type(0x20)])
        self.assertEqual([r[-1] for r in rows], ["word", "order"])

    def test_a_table_word_that_is_an_address_is_not_a_sub_word_access(self):
        rows = self.run_census([0x9FC01234, 0xBFC05678, LW])
        self.assertEqual(rows[0][3:7], ["0", "0", "0", "0"])

    def test_the_first_slice_that_runs_the_function_is_named(self):
        data, listing = image([LW], [LW], [LW])
        with tempfile.TemporaryDirectory() as d:
            fl = os.path.join(d, "f.txt")
            s1 = os.path.join(d, "s1.txt")
            s2 = os.path.join(d, "s2.txt")
            for path, text in ((fl, listing), (s1, "0x00004 0x4\n"), (s2, "0x00004 0x4\n0x00014 0x4\n")):
                with open(path, "w") as f:
                    f.write(text)
            lines = lecensus.census(data, fl, [(1, s1), (2, s2)])
        self.assertEqual([l.split()[9] for l in lines], ["1", "2", "-"])


@unittest.skipUnless(os.environ.get("IP24PROM_PAYLOAD"), "IP24PROM_PAYLOAD (the user's IP24 image) is not set")
class CommittedCensus(unittest.TestCase):
    def test_the_committed_census_is_what_the_image_gives(self):
        with open(os.environ["IP24PROM_PAYLOAD"], "rb") as f:
            data = f.read()
        executed = [(n, os.path.join(PROM, "executed.d", "s%d.txt" % n)) for n in (1, 2)]
        lines = lecensus.census(data, os.path.join(PROM, "functions.txt"), executed)
        with open(os.path.join(PROM, "le-census.txt")) as f:
            self.assertEqual(f.read(), "\n".join(lecensus.summary(lines) + lines) + "\n")

    def test_a_function_known_to_use_bytes_is_found(self):
        # Positive control: the PROM's string routines cannot be word-only, so a census that finds none is blind.
        with open(os.path.join(PROM, "le-census.txt")) as f:
            rows = [l.split() for l in f if not l.startswith("#")]
        self.assertGreater(sum(int(r[3]) > 0 for r in rows), 100)


if __name__ == "__main__":
    unittest.main()
