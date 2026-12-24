"""Run by hand_ip24.rs on the linked image (ELF, ORDER): the reset entry and the exception handler against the Indy's
reset spec, with a stand-in memory controller holding one 16 MiB bank. The model is ours, not the part."""
import os
import subprocess
import unittest

import unicorn
from unicorn import mips_const as mc

ELF = os.environ["ELF"]
BIG = os.environ["ORDER"] == "mips"
ORDER = "big" if BIG else "little"
# registers below are the little-endian view's offsets; a big-endian CPU sees them 4 on, its byte registers 3 lanes on
MOVE, LANE = (4, 3) if BIG else (0, 0)
MC, HPC, ROM, RAM, WINDOW = 0x1FA00000, 0x1FBB0000, 0x1FC00000, 0x08000000, 0x20000000
SCC, IOC = 0x1FBD9830, 0x1FBD9858
CPUCTRL0, SYSID, MEMCFG0, MEMCFG1, RPSS_CTR, DMA_RUN = 0x00, 0x18, 0xC0, 0xC8, 0x1000, 0x2048
LITTLE = 1 << 18
BANK = 16 << 20
BSS = 0xA8720000


def symbols():
    out = subprocess.run(["mips-linux-gnu-nm", ELF], check=True, capture_output=True, text=True).stdout
    return {f[2]: int(f[0], 16) for f in (l.split() for l in out.splitlines()) if len(f) == 3}


class Board:
    def __init__(self):
        self.uc = uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS32 | (unicorn.UC_MODE_BIG_ENDIAN if BIG else unicorn.UC_MODE_LITTLE_ENDIAN))
        self.regs, self.words, self.out, self.calls = {}, {}, bytearray(), []
        self.rpss = self.dma_reads = 0
        uc.mem_map(ROM, 0x80000)
        uc.mem_map(RAM, BANK)
        uc.mem_write(RAM, b"\xa5" * BANK)
        uc.mem_map(0, 0x1000)
        uc.mmio_map(MC, 0x3000, self.mc_read, None, self.mc_write, None)
        uc.mmio_map(HPC, 0x1000, lambda *a: 0, None, lambda *a: None, None)
        uc.mmio_map(0x1FBD9000, 0x1000, self.io_read, None, self.io_write, None)
        uc.mmio_map(WINDOW, 0x10000000, self.win_read, None, self.win_write, None)
        with open(ELF, "rb") as f:
            data = f.read()
        u = lambda at, n: int.from_bytes(data[at:at + n], ORDER)
        for k in range(u(44, 2)):
            head = u(28, 4) + k * u(42, 2)
            kind, off, va, size = u(head, 4), u(head + 4, 4), u(head + 8, 4), u(head + 16, 4)
            if kind == 1 and size:
                uc.mem_write(va & 0x1FFFFFFF, data[off:off + size])
        self.at = symbols()
        self.bad = []
        uc.hook_add(unicorn.UC_HOOK_MEM_INVALID, lambda uc, kind, at, size, value, _: self.bad.append((hex(at), hex(uc.reg_read(mc.UC_MIPS_REG_PC)))) and False)

    def mc_read(self, uc, off, size, _):
        reg = off - MOVE
        if reg == SYSID:
            return 3
        if reg == RPSS_CTR:
            self.rpss += 1000
            return self.rpss
        if reg == DMA_RUN:
            self.dma_reads += 1
            return 0x40 if self.dma_reads % 2 else 0
        return self.regs.get(reg, 0)

    def mc_write(self, uc, off, size, value, _):
        self.regs[off - MOVE] = value

    def io_read(self, uc, off, size, _):
        at = 0x1FBD9000 + off
        if at == IOC ^ LANE:
            return 0x26
        return 4 if at == SCC ^ LANE else 0

    def io_write(self, uc, off, size, value, _):
        if 0x1FBD9000 + off == (SCC + 4) ^ LANE:
            self.out.append(value & 0xFF)

    def probed(self):
        """Whether bank 0, the only one fitted, is the one pointed at the probe window."""
        half = self.regs.get(MEMCFG0, 0) >> 16
        return half != 0 and half & 0xFF == 0x80

    def win_read(self, uc, off, size, _):
        # half the probe window up is the second sub-bank, which is not fitted
        return self.words.get(off % BANK, 0) if self.probed() and off < 64 << 20 else 0

    def win_write(self, uc, off, size, value, _):
        if self.probed() and off < 64 << 20:
            self.words[off % BANK] = value

    def run(self, start, stop, limit=20_000_000):
        try:
            self.uc.emu_start(start, stop, count=limit)
        except unicorn.UcError as e:
            raise AssertionError(f"{e}: (address, pc) {self.bad}; console {self.out}") from e
        return self.uc.reg_read(mc.UC_MIPS_REG_PC) == stop


class Indy(unittest.TestCase):
    def test_reset_brings_memory_up_and_enters_the_main_routine(self):
        b = Board()
        names = ["setup_peripheral_bus", "start_audio_transmit", "setup_scsi", "setup_interrupts", "setup_serial_console"]
        for n in names:
            b.uc.hook_add(unicorn.UC_HOOK_CODE, lambda uc, pc, size, n: b.calls.append(n), n, b.at[n], b.at[n])
        # no stack until the memory is up: a phase that spills faults here
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0)
        self.assertTrue(b.run(b.at["reset_entry"], b.at["prom_main"]), b.out)
        self.assertEqual(b.calls, names)
        self.assertEqual(b.out, b"")
        # bank 0 placed at physical 0x08000000: 16 MiB, valid
        self.assertEqual(b.regs[MEMCFG0] >> 16, 0x2320)
        self.assertEqual(b.regs[CPUCTRL0] & LITTLE, 0 if BIG else LITTLE)
        sp = b.uc.reg_read(mc.UC_MIPS_REG_29)
        self.assertTrue(0xA87FE000 < sp <= 0xA87FEFD0, hex(sp))
        end = b.at["recomp_bss_end"]
        self.assertGreater(end, BSS)
        self.assertEqual(bytes(b.uc.mem_read(BSS & 0x1FFFFFFF, end - BSS)), bytes(end - BSS))
        self.assertEqual(int.from_bytes(b.uc.mem_read(0x087C7AD0, 4), ORDER), 0xFEEDDEAD)

    def test_an_exception_is_reported_on_the_console(self):
        b = Board()
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0xA87FE000)
        b.uc.emu_start(b.at["exception_entry"], 0, count=100_000)
        self.assertRegex(bytes(b.out).decode(), r"^\nshoji: exception [0-9a-f]{8} [0-9a-f]{8} [0-9a-f]{8}\n$")


if __name__ == "__main__":
    unittest.main()
