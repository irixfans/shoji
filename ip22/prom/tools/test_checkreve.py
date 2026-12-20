"""Run: python3 -m unittest test_checkreve (from this directory)."""
import contextlib
import io
import os
import tempfile
import unittest

import checkreve

FUNCS = [(0, 8), (8, 8), (16, 8)]
IMAGE = bytes(range(24))


def hybrid(*changes):
    b = bytearray(IMAGE)
    for i in changes:
        b[i] ^= 0xFF
    return bytes(b)


class Differences(unittest.TestCase):
    def test_an_unchanged_image_has_none(self):
        self.assertEqual(checkreve.differences(IMAGE, IMAGE, FUNCS, set()), ([], 0))

    def test_a_change_inside_a_rust_function_is_its_scenarios_to_judge(self):
        self.assertEqual(checkreve.differences(IMAGE, hybrid(9, 10), FUNCS, {8}), ([], 1))

    def test_a_change_outside_them_is_reported_once_per_run(self):
        self.assertEqual(checkreve.differences(IMAGE, hybrid(1, 2, 3, 20), FUNCS, {8})[0], [1, 20])

    def test_a_rust_function_leaves_the_neighbours_alone(self):
        self.assertEqual(checkreve.differences(IMAGE, hybrid(7), FUNCS, {8})[0], [7])
        self.assertEqual(checkreve.differences(IMAGE, hybrid(16), FUNCS, {8})[0], [16])

    def test_a_short_hybrid_is_a_difference(self):
        self.assertEqual(checkreve.differences(IMAGE, IMAGE[:16], FUNCS, set())[0], [16])


class Main(unittest.TestCase):
    def run_main(self, hyb, rust):
        with tempfile.TemporaryDirectory() as d:
            for name, data in (("image", IMAGE), ("hybrid", hyb)):
                with open(os.path.join(d, name), "wb") as f:
                    f.write(data)
            with open(os.path.join(d, "functions.txt"), "w") as f:
                f.write("# list\n" + "".join("0x%x 0x%x fn_%05x\n" % (o, s, o) for o, s in FUNCS))
            with open(os.path.join(d, "pk_reve_x.rs"), "w") as f:
                f.write("".join('#[unsafe(export_name = "rb_fn_%05x")]\n' % o for o in rust))
            with contextlib.redirect_stdout(io.StringIO()):
                return checkreve.main(["checkreve", os.path.join(d, "image"), os.path.join(d, "hybrid"), os.path.join(d, "functions.txt"), d])

    def test_a_clean_hybrid_passes(self):
        self.assertEqual(self.run_main(hybrid(9), {8}), 0)

    def test_a_stray_change_exits_with_it(self):
        with self.assertRaises(SystemExit) as e:
            self.run_main(hybrid(1), {8})
        self.assertIn("0x1", str(e.exception))

    def test_a_rust_function_that_is_not_in_the_list_is_refused(self):
        with self.assertRaises(SystemExit):
            self.run_main(IMAGE, {12})


if __name__ == "__main__":
    unittest.main()
