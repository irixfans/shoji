"""Tests for startblock.py. A small interpreter runs the block as a CPU of either byte order would fetch it under each
reading of the flash; Unicorn's VR5432 model reports Config.BE clear in both orders, so it cannot run the stub's test."""
import os
import random
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import startblock as sb  # noqa: E402

READINGS = ("words", "pairs")       # what a little-endian CPU fetches at A: the image word at A, or at A ^ 4 ("bytes": QEMU's)
BASE = sb.KSEG1_FLASH


def be(flash, off):
    return struct.unpack(">I", flash[off:off + 4])[0]


def run(flash, little, reading, stop):
    """Flash offset the CPU reaches first among `stop`, from the reset vector; None past 200 instructions."""
    if little and reading == "bytes":
        fetch = lambda a: struct.unpack("<I", flash[a:a + 4])[0]
    else:
        fetch = lambda a: be(flash, a ^ 4 if little and reading == "pairs" else a)
    cfg_be = 0 if little else 0x8000
    regs, pc, delay = [0] * 32, 0, None
    for _ in range(200):
        if pc in stop and delay is None:
            return pc
        w = fetch(pc)
        op, rs, rt, imm = w >> 26, w >> 21 & 31, w >> 16 & 31, w & 0xFFFF
        nxt, jump = pc + 4, None
        if w == 0:
            pass
        elif op == 0x10 and rs == 0 and w >> 11 & 31 == 16:         # mfc0 rt, Config
            regs[rt] = cfg_be
        elif op == 0xC:
            regs[rt] = regs[rs] & imm
        elif op == 4:
            if regs[rs] == regs[rt]:
                jump = pc + 4 + ((imm - (imm & 0x8000) * 2) << 2)
        elif op == 2:
            jump = (w & 0x03FFFFFF) << 2 & 0x0FFFFFFF
            jump -= BASE & 0x0FFFFFFF
        else:
            raise AssertionError("unmodelled word %#x at %#x" % (w, pc))
        if delay is not None:
            pc, delay = delay, None
            continue
        if jump is not None:
            delay = jump
        pc = nxt
    return None


def stock(port, seed=3):
    """A stand-in for the stock payload: SGI's reset vector, a record, the slots the IP35's stub goes over, noise."""
    p = sb.PORTS[port]
    r = random.Random(seed)
    img = bytearray(r.randrange(256) for _ in range(p["payload_len"]))
    img[:16] = struct.pack(">4I", sb.j(BASE + p["stock"]), 0, sb.j(BASE + 0x900), 0)
    if port == "ip35":
        for at in range(0x108, 0x200, 8):
            img[at:at + 8] = struct.pack(">II", 0x0FF00928, 0)
    img[0x97] = 0
    img[-1] = (-sum(img[:-1])) & 0xFF
    assert sum(img) % 256 == 0
    return bytes(img)


class Block(unittest.TestCase):
    def test_both_orders_find_their_own_code_under_both_readings(self):
        for port, p in sb.PORTS.items():
            flash, entry = sb.apply(port, stock(port), bytes(range(8)))
            self.assertEqual(entry, p["start_at"])
            for reading in READINGS:
                self.assertEqual(run(flash, False, reading, {p["stock"], entry}), p["stock"], (port, reading))
                self.assertEqual(run(flash, True, reading, {p["stock"], entry}), entry, (port, reading))

    def test_the_byte_reading_is_not_served(self):
        # QEMU's reading (bytes, least significant first) is not one the block is built for
        flash, entry = sb.apply("ip27", stock("ip27"))
        try:
            reached = run(flash, True, "bytes", {0x800, entry})
        except AssertionError:      # it fetched a word this interpreter does not model
            reached = None
        self.assertNotEqual(reached, entry)

    def test_only_the_vector_balance_byte_stub_and_start_code_change(self):
        for port, p in sb.PORTS.items():
            old = stock(port)
            flash, entry = sb.apply(port, old, b"\x12" * 16)
            diff = [i for i in range(len(old)) if flash[i] != old[i]]
            self.assertTrue(all(i < 8 or i == sb.BALANCE or p["stub_at"] <= i < p["stub_end"] for i in diff), (port, diff[:8]))
            self.assertEqual(sum(flash[:p["payload_len"]]) % 256, 0)
            self.assertEqual(flash[entry:entry + 16], b"\x12" * 16)
            self.assertEqual(be(flash, 8), be(old, 8))      # a second processor re-enters the stock table at 0x8 and up

    def test_the_stub_is_the_big_endian_test_then_the_jump_to_the_little_endian_code(self):
        to_stock = [sb.mfc0_config(sb.T0), sb.andi(sb.T0, sb.T0, 0x8000), sb.beq(sb.T0, sb.ZERO, 3), 0, sb.j(BASE + 0x800), 0, 0]
        self.assertEqual(sb.stub("ip27", 0xDDE80), sb.neutral(to_stock) + sb.neutral([sb.j(BASE + 0xDDE80), 0]))

    def test_stub_fits_its_room(self):
        for port, p in sb.PORTS.items():
            self.assertLessEqual(p["stub_at"] + len(sb.stub(port, p["start_at"])), p["stub_end"])

    def test_neutral_doubles_branch_offsets(self):
        w = struct.unpack(">2I", sb.neutral([sb.beq(8, 0, 3)]))
        self.assertEqual((w[0] & 0xFFFF, w[1]), (7, 0))
        self.assertEqual(struct.unpack(">I", sb.neutral([sb.beq(8, 0, -2), 0])[:4])[0] & 0xFFFF, 0xFFFD)

    def test_neutral_refuses_a_delay_slot_that_is_not_a_nop(self):
        with self.assertRaises(SystemExit):
            sb.neutral([sb.beq(8, 0, 3), sb.andi(8, 8, 1)])

    def test_refusals(self):
        for port, p in sb.PORTS.items():
            img = bytearray(stock(port))
            bad = bytearray(img)
            bad[0] ^= 1
            with self.assertRaises(SystemExit):
                sb.apply(port, bytes(bad))
            with self.assertRaises(SystemExit):
                sb.apply(port, bytes(img), bytes(p["flash_end"] - p["start_at"] + 1))
            used = bytearray(img) + bytes([0xFF]) * (p["flash_end"] - len(img))
            used[p["stub_at"] + 0x20:p["stub_at"] + 0x24] = b"\x01\x02\x03\x04"
            with self.assertRaises(SystemExit):
                sb.apply(port, bytes(used))

    @unittest.skipUnless(os.environ.get("IP27PROM_PAYLOAD"), "IP27PROM_PAYLOAD not set")
    def test_the_real_ip27_payload(self):
        old = Path(os.environ["IP27PROM_PAYLOAD"]).read_bytes()
        flash, entry = sb.apply("ip27", old, bytes(8))
        for reading in READINGS:
            self.assertEqual(run(flash, False, reading, {0x800, entry}), 0x800)
            self.assertEqual(run(flash, True, reading, {0x800, entry}), entry)
        self.assertEqual(sum(flash[:len(old)]) % 256, sum(old) % 256)

    @unittest.skipUnless(os.environ.get("IP35PROM_PAYLOAD"), "IP35PROM_PAYLOAD not set")
    def test_the_real_ip35_payload(self):
        old = Path(os.environ["IP35PROM_PAYLOAD"]).read_bytes()
        flash, entry = sb.apply("ip35", old, bytes(8))
        for reading in READINGS:
            self.assertEqual(run(flash, False, reading, {0x400, entry}), 0x400)
            self.assertEqual(run(flash, True, reading, {0x400, entry}), entry)
        self.assertEqual(sum(flash[:len(old)]) % 256, sum(old) % 256)


if __name__ == "__main__":
    unittest.main()
