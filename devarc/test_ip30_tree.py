"""The Octane stage's configuration tree carries the identifiers of the stock 6.5.30 PROM's tree (chips platforms/ip30/prom-arcs-tree.md).

devarc is a no_std binary with no host test harness, so this reads the source: `python3 -m unittest test_ip30_tree` in this directory."""
import pathlib
import re
import unittest

SRC = (pathlib.Path(__file__).resolve().parent / "src" / "ip30.rs").read_text()


def const(name):
    m = re.search(rf'const {name}: &str = "([^"]*)";', SRC)
    assert m, name
    return m.group(1)


def build_tree():
    return SRC[SRC.index("fn build_tree("):]


class TreeNames(unittest.TestCase):
    def test_the_identifiers_are_the_proms(self):
        self.assertEqual(
            [const(n) for n in ("ID_ROOT", "ID_HEART", "ID_IOC3", "ID_SERIAL", "ID_KEYBOARD", "ID_POINTER")],
            ["SGI-IP30", "heart", "ioc3", "IP30 tty", "pckbd", "pcms"],
        )

    def test_the_processor_and_floating_point_names_follow_the_implementation_field(self):
        fn = SRC[SRC.index("fn cpu_ids("):]
        fn = fn[: fn.index("\n}\n")]
        arms = dict(re.findall(r'(0x0e|0x0f|_) => \("([^"]+)", "([^"]+)"\)', fn) and [(a, (b, c)) for a, b, c in re.findall(r'(0x0e|0x0f|_) => \("([^"]+)", "([^"]+)"\)', fn)])
        self.assertEqual(arms["0x0e"], ("MIPS-R12000", "MIPS-R12010FPC"))
        self.assertEqual(arms["0x0f"], ("MIPS-R14000", "MIPS-R14010FPC"))
        self.assertEqual(arms["_"], ("MIPS-R10000", "MIPS-R10010FPC"), "any other part keeps the R10000 strings, as the PROM does")
        self.assertNotIn("R16000", fn, "the PROM has no such name")

    def test_the_tree_uses_the_identifiers_and_none_of_the_stand_ins(self):
        tree = build_tree()
        for ident in ("ID_ROOT", "ID_IOC3", "ID_SERIAL", "ID_KEYBOARD,", "ID_POINTER,", "ID_HEART"):
            self.assertIn(ident, tree)
        for gone in ("IP30-Internal Bus", "IOC3-UART", "IOC3-PS2", '"IOC3"'):
            self.assertNotIn(gone, SRC)

    def test_the_widgets_hang_from_heart_and_the_display_fixture_from_the_onboard_bridge(self):
        tree = build_tree()
        self.assertRegex(tree, r"let heart = t\.add\(Some\(sys\), ADAPTER, MULTI_ADAPTER, 0, 0, ID_HEART")
        self.assertRegex(tree, r"let onboard = t\.add\(Some\(heart\), ADAPTER, MULTI_ADAPTER, 0, 15, ID_ONBOARD_WIDGET")
        self.assertRegex(tree, r't\.add\(Some\(heart\), ADAPTER, MULTI_ADAPTER, 0, e\.widget, "", &\[\]\)')
        self.assertRegex(tree, r'Some\(onboard\), CONTROLLER, DISPLAY_CONTROLLER, OUTPUT, 0, "S3"')

    def test_the_onboard_widget_is_ip30_and_an_expansions_has_no_invented_name(self):
        self.assertEqual(const("ID_ONBOARD_WIDGET"), "IP30")
        self.assertIn('e.widget, "", &[]', build_tree())

    def test_the_widget_nodes_come_after_the_adapters_nt_numbers_from(self):
        tree = build_tree()
        self.assertLess(tree.index("ID_IOC3"), tree.index("let heart"))
        self.assertLess(tree.index('ADAPTER, MULTI_ADAPTER, 0, bus, "PCI"'), tree.index("let heart"))

    def test_the_peripherals_the_prom_leaves_unnamed_keep_the_names_ioc3kbd_is_mapped_to(self):
        self.assertEqual((const("ID_KEYBOARD_PERIPHERAL"), const("ID_POINTER_PERIPHERAL")), ("SGI-IOC3-KEYB", "SGI-IOC3M"))
        manifest = (pathlib.Path(__file__).resolve().parent.parent / "ip30" / "setup" / "manifest.toml").read_text()
        self.assertIn('identifier = "SGI-IOC3-KEYB"', manifest)
        self.assertIn('pointer_identifier = "SGI-IOC3M"', manifest)

    def test_the_scsi_adapter_keeps_the_name_the_cds_map_matches(self):
        self.assertEqual(const("ID_SCSI"), "QL10WNT")
        self.assertIn("ID_SCSI", build_tree())


class KeptNames(unittest.TestCase):
    def test_the_names_the_cds_map_sections_require_say_so(self):
        text = SRC[SRC.index("What NT's setup finds"): SRC.index("const ID_SCSI")]
        self.assertEqual(text.count("the CD's Map section"), 2)


if __name__ == "__main__":
    unittest.main()
