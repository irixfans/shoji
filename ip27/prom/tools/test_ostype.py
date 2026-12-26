"""Run: python3 -m unittest test_ostype (from this directory). Builds each port's src/ostype.rs, and the IP27's src/ostype_le.rs, as host
test binaries and runs them, and checks that the part of ostype.rs above the board marker is one text in both ports. The NT hand-over
(src/handover.rs) is tested here too: the same, and its record is read back by crates/chainload's own reader."""
import os
import re
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
def src(port, name):
    return os.path.join(HERE, "..", "..", "..", port, "prom", "src", name)


SRC = {port: src(port, "ostype.rs") for port in ("ip27", "ip35")}
SRC_LE = {port: src(port, "ostype_le.rs") for port in ("ip27", "ip35")}
MARKER = "// ---- the board"


class OsType(unittest.TestCase):
    def test_host_tests_of_each_port(self):
        for port, path in {**{f"{p} ostype": v for p, v in SRC.items()}, **{f"{p} ostype_le": v for p, v in SRC_LE.items()}}.items():
            with self.subTest(port=port), tempfile.TemporaryDirectory() as d:
                exe = os.path.join(d, "ostype-test")
                subprocess.run(["rustc", "--edition", "2024", "--test", "-o", exe, path], check=True)
                subprocess.run([exe, "--quiet"], check=True)

    def test_the_logic_is_one_text_in_both_ports(self):
        # the data piece is named for a function of its own port; that name is the only difference
        anchor = {"ip27": "fn_514c4", "ip35": "fn_05594"}
        head = {}
        for port, path in SRC.items():
            with open(path) as f:
                head[port] = f.read().split(MARKER)[0].replace(anchor[port], "fn_ANCHOR")
        self.assertEqual(head["ip27"], head["ip35"])

    def test_a_little_endian_start_reaches_the_early_check(self):
        # the way back runs from the check, so the hook in the segment loader must not be limited to a big-endian build
        with open(os.path.join(HERE, "..", "..", "..", "ip35", "prom", "src", "baseio.rs")) as f:
            text = f.read()
        hook = text.index("crate::ostype::check_entry();")
        self.assertIn('#[cfg(feature = "os-type")]\n', text[hook - 120:hook])
        self.assertNotIn("target_endian", text[hook - 120:hook])

    def test_a_little_endian_start_reaches_the_early_check_on_the_ip27(self):
        # the way back runs from the check, and the check ran only in a big-endian build, so no little-endian start could ever return
        with open(os.path.join(HERE, "..", "src", "boot.rs")) as f:
            text = f.read()
        hook = text.index("crate::ostype::check_entry(")
        self.assertIn('#[cfg(feature = "os-type")]\n', text[hook - 120:hook])
        self.assertNotIn("target_endian", text[hook - 120:hook])

    def test_the_credit_is_a_piece_of_its_own_that_the_ip35_link_pins_in_the_sector_the_way_back_rewrites(self):
        sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "tools", "pack"))
        import freelink
        for port in ("ip27", "ip35"):
            with open(SRC[port]) as f:
                text = f.read()
            self.assertRegex(text, r'link_section = "\.text\.ovf\.fn_[0-9a-f]+\.oscredit"\)\)\]\n#\[cfg_attr\(not\(test\), unsafe\(export_name = "rb_os_type_credit"\)\)\]\npub static CREDIT', port)
        with open(SRC_LE["ip35"]) as f:
            sector = int(re.search(r"pub const SECTOR: usize = (0x[0-9a-f_]+);", f.read()).group(1), 16)
        self.assertEqual(freelink.PORTS["ip35"]["windows"], {"oscredit": (0, sector)})

    def test_the_ways_back_credit_is_the_byte_the_little_endian_flash_maker_balances(self):
        sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "tools", "pack"))
        import ip27le
        with open(SRC_LE["ip27"]) as f:
            text = f.read()
        self.assertEqual(int(re.search(r"pub const BACK_CREDIT_AT: u32 = (0x[0-9a-f]+);", text).group(1), 16), ip27le.BALANCE)

    def test_the_stub_the_way_back_looks_for_is_where_the_flash_packer_puts_it(self):
        sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "tools", "pack"))
        import startblock
        with open(SRC["ip27"]) as f:
            text = f.read()
        for port in ("ip27", "ip35"):
            at = re.search(r"pub const %s_PART.*stub_at: (0x[0-9a-f]+) };" % port.upper(), text).group(1)
            self.assertEqual(int(at, 16), startblock.PORTS[port]["stub_at"], port)


CHAINLOAD = os.path.join(HERE, "..", "..", "..", "crates", "chainload", "src", "lib.rs")
HANDOVER = {port: src(port, "handover.rs") for port in ("ip27", "ip35")}


class HandOver(unittest.TestCase):
    def test_host_tests_of_each_port(self):
        with tempfile.TemporaryDirectory() as d:
            rlib = os.path.join(d, "libchainload.rlib")
            subprocess.run(["rustc", "--edition", "2021", "--crate-type", "rlib", "--crate-name", "chainload", "-o", rlib, CHAINLOAD], check=True)
            for port, path in HANDOVER.items():
                with self.subTest(port=port):
                    exe = os.path.join(d, f"handover-{port}")
                    subprocess.run(["rustc", "--edition", "2024", "--test", "--extern", f"chainload={rlib}", "-o", exe, path], check=True)
                    subprocess.run([exe, "--quiet"], check=True)

    def test_the_logic_is_one_text_in_both_ports(self):
        anchor = {"ip27": "fn_514c4", "ip35": "fn_05594"}
        head = {}
        for port, path in HANDOVER.items():
            with open(path) as f:
                head[port] = f.read().split(MARKER)[0].replace(anchor[port], "fn_ANCHOR")
        self.assertEqual(head["ip27"], head["ip35"])


if __name__ == "__main__":
    unittest.main()
