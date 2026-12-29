import pathlib
import tempfile
import unittest

import check

SYMBOLS = [(0x81000000, "start"), (0x81000100, "recomp_bus_read"), (0x81000200, "last")]


class Check(unittest.TestCase):
    def test_a_translated_routine_s_own_access_is_a_miss_and_an_accessor_s_is_not(self):
        trace = "0x81000010\t0x14000000\t4\n0x81000110\t0x1f390000\t2\n0xbfc00040\t0x14000000\t8\n"
        inside, missed = check.check(trace, SYMBOLS, {"start"})
        self.assertEqual((len(inside), [m[3] for m in missed]), (2, ["start"]))

    def test_the_last_routine_of_the_image_is_checked(self):
        _, missed = check.check("0x81000210\t0x14000000\t4\n", SYMBOLS, {"last"})
        self.assertEqual([m[3] for m in missed], ["last"])

    def test_only_the_generator_s_routines_are_translated(self):
        with tempfile.TemporaryDirectory() as crate:
            (pathlib.Path(crate) / "src").mkdir()
            (pathlib.Path(crate) / "src/routines.rs").write_text(
                "pub use crate::g_8100::r_81000100::poll;\n"
                "pub use crate::g_8100::r_81000200::walk as sgi_walk;\n"
                "pub use crate::hand::r_81004d70::read64_halves;\n")
            self.assertEqual(check.translated(pathlib.Path(crate)), {"poll", "walk"})


if __name__ == "__main__":
    unittest.main()
