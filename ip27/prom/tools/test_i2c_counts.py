"""Run: python3 -m unittest test_i2c_counts (from this directory).

`i2c_transfer` stores the two byte counts it is given with `wr32`, which writes SGI's byte order, so a caller reading one with a plain
volatile load gets it reversed on the little-endian build (the L1 exchange then failed its count check with -100 and the console
never came up). Every caller must read them with `rd32`."""
import re
import unittest
from pathlib import Path

SRCS = Path(__file__).resolve().parent.parent / "src"
SRC = SRCS / "l1.rs"
COUNT_PLAIN_READ = re.compile(r"read_volatile\((?:tx_count|rx_count)\.as_ptr\(\)\)")


def function_body(text, name):
    start = text.index("fn %s(" % name)
    return text[start:text.index("\n}\n", start)]


class I2cCounts(unittest.TestCase):
    def test_l1_exchange_reads_the_counts_in_sgi_order(self):
        body = function_body(SRC.read_text(), "l1_exchange")
        self.assertEqual(COUNT_PLAIN_READ.findall(body), [])
        self.assertEqual(len(re.findall(r"rd32\(tx_count\.as_ptr\(\) as u64\)", body)), 1)
        self.assertEqual(len(re.findall(r"rd32\(rx_count\.as_ptr\(\) as u64\)", body)), 1)

    def test_a_module_id_byte_is_read_again_after_a_failed_transfer(self):
        """Without it a two-node start kept the byte before, and its bits skipped the I/O scan."""
        body = function_body((SRCS / "nic.rs").read_text(), "read_module_id_bytes")
        again = body.index("if result < 0")
        self.assertLess(body.index("let result = names::i2c_transfer("), again)
        self.assertLess(again, body.index("wr8(rd64(fb!() + OUT)"))

    def test_a_late_grant_leaves_a_transfer_its_full_time(self):
        """With SGI's single timeout a late grant put the STOP inside a byte, and the bus stayed busy for good."""
        body = function_body((SRCS / "i2c.rs").read_text(), "i2c_transfer")
        self.assertIn("let deadline = start.wrapping_add(timeout).wrapping_add(timeout);", body)


if __name__ == "__main__":
    unittest.main()
