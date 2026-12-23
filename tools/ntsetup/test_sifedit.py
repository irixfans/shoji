import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("sifedit", HERE / "sifedit.py")
sifedit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sifedit)

# a synthetic file with the retail shapes: CRLF, the Map and entry sections, a comment inside one, a Ctrl-Z at the end. Names are made up.
SIF = "\r\n".join([
    "[SourceDisksFiles.mips]", "old.sys = 1,,,,,,_x,4,1", "",
    "[Map.Keyboard]", "STANDARD = PCAT_ENHANCED", "",
    "[Map.Mouse]", 'ps2      = "PS2 MOUSE"', "",
    "[Map.Display]", "g364     = *G364", "s3       = *S3", "",
    "[Display.Load]", "g364     = jazzg364.sys", "",
    "[Extenders.Load]", ";", "pcmcia = pcmcia.sys,4", "",
    "[Display]", 'g364     = "Frame Buffer 364",files.video', "",
    "[Mouse]", 'ps2 = "Mouse Port Mouse",files.i8042,i8042prt', "",
    "[Keyboard]", 'STANDARD = "XT, AT, or Enhanced Keyboard",files.i8042,i8042prt', "",
    "[files.video]", "jazzg364.sys,4", "\x1a"])

KBD = {"name": "ioc3kbd", "class": "keyboard", "routes": ["text"], "identifier": "SGI-IOC3-KEYB", "pointer_identifier": "SGI-IOC3M",
       "pointer_key": "ioc3ptr", "description": "SGI IOC3 keyboard", "pointer_description": "SGI IOC3 pointer"}
NET = {"name": "seeq8003", "class": "net", "routes": ["text"], "inf": "oemnadsq.inf", "cdinf": "drv:seeq8003/oemsetup.inf", "sys": "build:seeq8003.sys"}
DISP = {"name": "newport", "class": "display", "routes": ["text"], "identifier": "SGI-NEWPORT", "description": "SGI Newport", "dll": "build:newport.dll"}


class AddedOnly(unittest.TestCase):
    def test_bytes_and_text_agree(self):
        new = SIF.replace("[Map.Mouse]", "x = 1\r\n[Map.Mouse]")
        self.assertTrue(sifedit.added_only(SIF, new))
        self.assertTrue(sifedit.added_only(SIF.encode("latin-1"), new.encode("latin-1")))

    def test_a_changed_or_dropped_line_fails(self):
        self.assertFalse(sifedit.added_only(SIF.encode(), SIF.replace("g364     = *G364", "g364     = *G365").encode()))
        self.assertFalse(sifedit.added_only(SIF.encode(), SIF.replace("s3       = *S3\r\n", "").encode()))

    def test_a_changed_line_ending_fails(self):
        self.assertFalse(sifedit.added_only(b"a\r\nb\r\n", b"a\nb\r\n"))

    def test_a_form_feed_does_not_split_a_line(self):
        self.assertFalse(sifedit.added_only(b"a\x0cb\r\n", b"a\r\nb\r\n"))


class Lines(unittest.TestCase):
    def test_keyboard_adds_the_maps_the_entries_the_files_and_the_extender(self):
        add = sifedit.driver_lines([KBD])
        self.assertEqual(add["Map.Keyboard"], ["ioc3kbd = SGI-IOC3-KEYB"])
        self.assertEqual(add["Map.Mouse"], ['ioc3ptr = "SGI-IOC3M"'])
        self.assertEqual(add["Keyboard"], ['ioc3kbd = "SGI IOC3 keyboard",files.ioc3kbd,ioc3kbd'])
        self.assertEqual(add["Mouse"], ['ioc3ptr = "SGI IOC3 pointer",files.ioc3kbd,ioc3kbd'])
        self.assertEqual(add["SourceDisksFiles.mips"], ["ioc3kbd.sys = 1,,,,,,_x,4,1"])
        self.assertEqual(add["files.ioc3kbd"], ["ioc3kbd.sys,4"])
        self.assertEqual(add["Extenders.Load"], ["ioc3kbd = ioc3kbd.sys,4"])

    def test_display_adds_a_substring_map_the_loader_line_and_the_dll(self):
        add = sifedit.driver_lines([DISP])
        self.assertEqual(add["Map.Display"], ["newport = *SGI-NEWPORT"])
        self.assertEqual(add["Display.Load"], ["newport = newport.sys"])
        self.assertEqual(add["Display"], ['newport = "SGI Newport",files.newport'])
        self.assertEqual(add["files.newport"], ["newport.sys,4", "newport.dll,2"])
        self.assertEqual(add["SourceDisksFiles.mips"], ["newport.sys = 1,,,,,,_x,4,1", "newport.dll = 1,,,,,,,2,1"])
        self.assertNotIn("Extenders.Load", add)

    def test_a_display_dll_with_a_name_of_its_own_is_listed_under_it(self):
        add = sifedit.driver_lines([{**DISP, "name": "rad4", "identifier": "SGI-RAD4", "dll": "build:rad4disp.dll"}])
        self.assertEqual(add["files.rad4"], ["rad4.sys,4", "rad4disp.dll,2"])
        self.assertEqual(add["SourceDisksFiles.mips"], ["rad4.sys = 1,,,,,,_x,4,1", "rad4disp.dll = 1,,,,,,,2,1"])

    def test_an_exact_display_map_is_quoted(self):
        add = sifedit.driver_lines([{**DISP, "match": "exact"}])
        self.assertEqual(add["Map.Display"], ['newport = "SGI-NEWPORT"'])

    def test_an_adapter_is_listed_as_microsofts_own_are_the_script_in_the_source_directory_and_the_miniport_in_drivers(self):
        # retail: oemnadde.inf = 1,,,,,,,2,0,0 and lance.sys = 1,,,,,,,4,1; no Map or loader line, the network pages find the adapter
        add = sifedit.driver_lines([NET])
        self.assertEqual(add, {"SourceDisksFiles.mips": ["seeq8003.sys = 1,,,,,,,4,1", "oemnadsq.inf = 1,,,,,,,2,0,0"]})

    def test_a_driver_with_no_text_route_adds_nothing(self):
        self.assertEqual(sifedit.driver_lines([{**KBD, "routes": ["unattended"]}]), {})


STOCK = {"name": "ioc2kbd", "class": "keyboard", "routes": ["text"], "stock": "i8042prt", "identifier": "SGI-IOC2-KEYB", "pointer_identifier": "SGI-IOC2M",
         "pointer_key": "ioc2ptr"}


class Stock(unittest.TestCase):
    """A keyboard map onto a Microsoft driver: our identifiers, the retail entries' own text, nothing of ours loaded."""

    def test_adds_only_the_maps_and_copies_of_the_retail_entries(self):
        add = sifedit.driver_lines([STOCK], SIF)
        self.assertEqual(add, {
            "Map.Keyboard": ["ioc2kbd = SGI-IOC2-KEYB"],
            "Map.Mouse": ['ioc2ptr = "SGI-IOC2M"'],
            "Keyboard": ['ioc2kbd = "XT, AT, or Enhanced Keyboard",files.i8042,i8042prt'],
            "Mouse": ['ioc2ptr = "Mouse Port Mouse",files.i8042,i8042prt']})

    def test_extended_keeps_every_line_and_loads_nothing_of_ours(self):
        out = sifedit.extended(SIF.encode("latin-1"), [STOCK]).decode("latin-1")
        self.assertTrue(sifedit.added_only(SIF, out))
        self.assertIn("STANDARD = PCAT_ENHANCED\r\nioc2kbd = SGI-IOC2-KEYB\r\n", out)
        self.assertEqual(out.count("[Extenders.Load]"), 1)
        self.assertNotIn("ioc2kbd.sys", out)
        self.assertNotIn("files.ioc2kbd", out)

    def test_no_retail_entry_for_the_service_is_refused(self):
        with self.assertRaises(ValueError):
            sifedit.extended(SIF.encode("latin-1"), [{**STOCK, "stock": "kbdhid"}])

    def test_two_retail_entries_need_a_named_key(self):
        two = SIF.replace("[Keyboard]\r\n", '[Keyboard]\r\nenh = "Other",files.i8042,i8042prt\r\n')
        self.assertIn("2 retail entries", sifedit.retail_collisions(two, [STOCK])[0])
        add = sifedit.driver_lines([{**STOCK, "stock_key": "enh"}], two)
        self.assertEqual(add["Keyboard"], ['ioc2kbd = "Other",files.i8042,i8042prt'])

    def test_a_retail_identifier_or_key_still_collides(self):
        self.assertTrue(sifedit.retail_collisions(SIF, [{**STOCK, "identifier": "pcat_enhanced"}]))
        self.assertTrue(any("is a retail key" in b for b in sifedit.retail_collisions(SIF, [{**STOCK, "name": "standard"}])))

    def test_clean_names_find_nothing(self):
        self.assertEqual(sifedit.retail_collisions(SIF, [STOCK, KBD]), [])


class Extended(unittest.TestCase):
    def test_original_lines_survive_and_ours_go_after_each_sections_last_entry(self):
        out = sifedit.extended(SIF.encode("latin-1"), [KBD, DISP]).decode("latin-1")
        self.assertTrue(sifedit.added_only(SIF, out))
        self.assertIn("pcmcia = pcmcia.sys,4\r\nioc3kbd = ioc3kbd.sys,4\r\n", out)
        self.assertIn("STANDARD = PCAT_ENHANCED\r\nioc3kbd = SGI-IOC3-KEYB\r\n", out)
        self.assertTrue(out.endswith("[files.newport]\r\nnewport.sys,4\r\nnewport.dll,2\r\n\x1a"))

    def test_no_section_header_repeats(self):
        out = sifedit.extended(SIF.encode("latin-1"), [KBD, DISP]).decode("latin-1")
        heads = [l.lower() for l in out.split("\r\n") if l.startswith("[")]
        self.assertEqual(len(heads), len(set(heads)))

    def test_a_driver_that_collides_is_refused(self):
        with self.assertRaises(ValueError):
            sifedit.extended(SIF.encode("latin-1"), [{**DISP, "identifier": "SGI-S3"}])


class Collisions(unittest.TestCase):
    def test_clean_names_find_nothing(self):
        self.assertEqual(sifedit.retail_collisions(SIF, [KBD, DISP]), [])

    def test_a_substring_pattern_of_ours_inside_a_retail_one(self):
        bad = sifedit.retail_collisions(SIF, [{**DISP, "identifier": "G36"}])
        self.assertEqual(len(bad), 1)
        self.assertIn("matches the retail pattern g364 = '*G364'", bad[0])

    def test_a_retail_substring_pattern_inside_our_identifier(self):
        bad = sifedit.retail_collisions(SIF, [{**DISP, "identifier": "MY-S3-BOARD"}])
        self.assertIn("matches the retail pattern s3 = '*S3'", bad[0])

    def test_an_exact_retail_identifier(self):
        bad = sifedit.retail_collisions(SIF, [{**KBD, "identifier": "pcat_enhanced"}])
        self.assertIn("matches the retail pattern standard = 'PCAT_ENHANCED'", bad[0])

    def test_a_retail_key(self):
        bad = sifedit.retail_collisions(SIF, [{**DISP, "name": "g364"}])
        self.assertTrue(any("key g364 is a retail key" in b for b in bad))
        self.assertTrue(any("[Display.Load] key g364 is already in the retail file" in b for b in bad))

    def test_a_retail_file_name(self):
        bad = sifedit.retail_collisions(SIF, [{**KBD, "name": "old"}])
        self.assertIn("old.sys is a retail source file", bad)

    def test_two_drivers_with_one_identifier(self):
        bad = sifedit.retail_collisions(SIF, [DISP, {**DISP, "name": "other"}])
        self.assertTrue(any("another driver" in b for b in bad))


if __name__ == "__main__":
    unittest.main()
