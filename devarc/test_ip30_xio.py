"""The Octane stage's XIO slot map is the one SGI's installation guides print (chips platforms/ip30/xio-slots.md).

devarc is a no_std binary with no host test harness, so this reads the source: `python3 -m unittest test_ip30_xio` in this directory."""
import pathlib
import re
import unittest

SRC = (pathlib.Path(__file__).resolve().parent / "src" / "ip30.rs").read_text()


def slots():
    body = re.search(r"const XIO_SLOTS: \[\(&str, u32\); 4\] = \[(.*?)\];", SRC).group(1)
    return re.findall(r'\("XIO slot (\w)", (\d+)\)', body)


class XioSlots(unittest.TestCase):
    def test_the_letters_map_to_the_widgets_the_guides_print(self):
        self.assertEqual(dict(slots()), {"A": "12", "B": "11", "C": "9", "D": "10"})

    def test_the_table_runs_from_the_highest_widget_down(self):
        self.assertEqual([int(w) for _, w in slots()], [12, 11, 10, 9])

    def test_an_impact_board_is_looked_for_in_slot_order_so_a_primary_in_a_beats_a_second_head(self):
        find = SRC[SRC.index("fn find_impact("):]
        find = find[: find.index("\n}\n")]
        self.assertIn("for (_, widget) in XIO_SLOTS", find)
        self.assertNotIn("9..13", find)

    def test_the_module_is_13_and_14_is_not_a_port_the_stage_reads(self):
        self.assertIn("const MODULE_WIDGET: u32 = 13;", SRC)
        probe = SRC[SRC.index("fn probe_expansions("):]
        probe = probe[: probe.index("\n}\n")]
        self.assertIn("(9..=MODULE_WIDGET)", probe)
        self.assertNotIn("14", probe)

    def test_the_vpro_board_is_at_widget_11_where_every_capture_reports_it(self):
        self.assertRegex(SRC, r"VPRO_WIDGET_PHYS: u64 = 0x1b00_0000")


if __name__ == "__main__":
    unittest.main()
