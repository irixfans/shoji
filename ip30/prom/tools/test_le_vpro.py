"""The little-endian PROM built with the vpro feature (IP30PROM_LE_VPRO_ELF) starts the V12 at widget 11 before it hands over to the layer.
The stand-in board is ours: it answers the identity word, the strap word and, once the command FIFO has taken its last start-up word, the
self-test word, and records every store. It shows the PROM's sequence and refusals, not how the board answers.
Run: IP30PROM_LE_VPRO_ELF=... python3 -m unittest test_le_vpro (from this directory). Skipped without the ELF or Unicorn."""
import os
import struct
import unittest

import mkflash

try:
    import unicorn
    from unicorn import mips_const as mc
except ImportError:  # pragma: no cover
    unicorn = None

from test_le_smoke import HEART, LAYER_VA, RESET, machine

ELF = os.environ.get("IP30PROM_LE_VPRO_ELF")
PLAIN_ELF = os.environ.get("IP30PROM_LE_ELF")
BOARD = 0x1b00_0000
SPAN = 0x100_0000
# odsy-defs board.rs and pbj.rs (odsy at the commit crates/odsy-defs names)
WIDGET_ID, ABORT, SDRAM_CONFIG, STRAPS = 0x4, 0x100c, 0x1004, 0x106c
CMD_FIFO, DISPLAY_FIFO, PROBE_POS, PROBE_VALUE = 0x110000, 0x400000, 0x201594, 0x3d0046
SCAN_WIDTH, SCAN_HEIGHT = 0x2802, 0x2803
# a display back-end register write: a type 3 header applied at once, with the register index in bits 14 and up
HEAD_WIDTH, HEAD_HEIGHT = 0x3000_0001 | SCAN_WIDTH << 14, 0x3000_0001 | SCAN_HEIGHT << 14
IDENTITY = 0xa << 28 | 0xc013 << 12 | 0x23 << 1 | 1
MB128 = 2 << 30
START_DONE = 0x0001_0046


class V12:
    """A V12 behind widget 11's window: `stores` lists (offset, bytes, value)."""

    def __init__(self, mu, identity=IDENTITY, loads=True):
        self.stores = []
        self.identity = identity
        self.loads = loads
        self.started = False
        mu.mem_map(BOARD, SPAN)
        mu.hook_add(unicorn.UC_HOOK_MEM_WRITE, self.write, begin=BOARD, end=BOARD + SPAN - 1)
        mu.hook_add(unicorn.UC_HOOK_MEM_READ, self.read, begin=BOARD, end=BOARD + SPAN - 1)
        # HEART's counter at 12.5 MHz in 1000-tick steps, so the PROM's timed waits end
        self.ticks = 0
        mu.hook_add(unicorn.UC_HOOK_MEM_READ, self.count, begin=HEART + 0x20000, end=HEART + 0x20007)

    def count(self, uc, access, address, size, value, data):
        self.ticks += 1000
        uc.mem_write(HEART + 0x20000, struct.pack(">Q", self.ticks))

    def write(self, uc, access, address, size, value, data):
        off = address - BOARD
        self.stores.append((off, size, value & (1 << 8 * size) - 1))
        if off == CMD_FIFO and size == 4 and value == START_DONE and self.loads:
            self.started = True

    def read(self, uc, access, address, size, value, data):
        word = {WIDGET_ID: self.identity, STRAPS: MB128, PROBE_POS: PROBE_VALUE if self.started else 0}.get(address - BOARD, 0)
        uc.mem_write(address, word.to_bytes(size, "little") if size <= 4 else bytes(size))

    def words(self, off):
        return [v for o, s, v in self.stores if o == off]


@unittest.skipUnless(unicorn and ELF, "needs unicorn and IP30PROM_LE_VPRO_ELF")
class StartsTheBoard(unittest.TestCase):
    layer = bytes((i * 7 + 3) & 0xff for i in range(70_000))

    def run_prom(self, **board):
        with open(ELF, "rb") as f:
            mu, out = machine(mkflash.image(f.read(), self.layer))
        v12 = V12(mu, **board)
        mu.emu_start(RESET, LAYER_VA, count=60_000_000)
        return mu, bytes(out), v12

    def test_the_board_is_reset_and_started_before_the_hand_over(self):
        mu, out, v12 = self.run_prom()
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        line = b"VPro: rev 10, 128 MB, lane Through; started without microcode or timing tables\n"
        self.assertIn(line, out)
        self.assertLess(out.index(line), out.index(b"handing over"))
        self.assertEqual(v12.stores[0], (ABORT, 4, 0x200), "the reset comes first")
        self.assertEqual(v12.words(SDRAM_CONFIG)[0], 8 << 19, "the host's widget is HEART's")
        self.assertIn(START_DONE, v12.words(CMD_FIFO))

    def test_the_scan_out_is_1280_by_1024(self):
        _, _, v12 = self.run_prom()
        self.assertEqual(v12.words(DISPLAY_FIFO)[-2:], [HEAD_WIDTH << 32 | 1280, HEAD_HEIGHT << 32 | 1024])

    def test_a_board_that_never_reports_its_self_test_word_is_refused_and_the_boot_goes_on(self):
        mu, out, v12 = self.run_prom(loads=False)
        self.assertIn(b"VPro: start-up failed (self-test word 0x0000000000000000)\n", out)
        self.assertNotIn(b"started without", out)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        self.assertNotIn(HEAD_WIDTH << 32 | 1280, v12.words(DISPLAY_FIFO), "no scan-out size was sent")

    def test_no_board_at_widget_11_is_said_and_nothing_is_written(self):
        mu, out, v12 = self.run_prom(identity=0x1234_5678)
        self.assertIn(b"VPro: no board at widget 11 (no byte-lane rule reads its identity)\n", out)
        self.assertEqual(v12.stores, [])
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)


@unittest.skipUnless(unicorn and PLAIN_ELF, "needs unicorn and IP30PROM_LE_ELF")
class WithoutTheFeature(unittest.TestCase):
    def test_an_octane_image_leaves_widget_11_alone(self):
        with open(PLAIN_ELF, "rb") as f:
            mu, out = machine(mkflash.image(f.read(), bytes(70_000)))
        v12 = V12(mu)
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertEqual(v12.stores, [])
        self.assertNotIn(b"VPro", bytes(out))


if __name__ == "__main__":
    unittest.main()
