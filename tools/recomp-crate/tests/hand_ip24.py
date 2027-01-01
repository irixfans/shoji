"""Run by hand_ip24.rs on the linked image (ELF, ORDER): the reset entry and the exception handler against the Indy's
reset spec, with a stand-in memory controller holding one 16 MiB bank. The model is ours, not the part."""
import os
import pathlib
import subprocess
import sys
import unittest

import unicorn
from unicorn import mips_const as mc

# the packer whose slot the NT hook reads
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "tools/pack"))
import layerslot  # noqa: E402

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
        uc.mem_map(0, 0x2000)
        uc.mmio_map(MC, 0x3000, self.mc_read, None, self.mc_write, None)
        uc.mmio_map(HPC, 0x1000, lambda *a: 0, None, lambda *a: None, None)
        for channel in (0x1FB91000, 0x1FB93000):
            uc.mmio_map(channel, 0x1000, lambda *a: 0, None, lambda *a: None, None)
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

    def test_reset_unpacks_the_code_named_for_it_before_sgi_s_set_up(self):
        b, at, block = Board(), 0x70000, b"\x2fab\x02\x00\x030xyz"
        want = b"ab" + b"ab" * 11 + b"xyz"
        b.uc.mem_write(ROM + at, block)
        words = (0xBFC00000 + at, len(block), 0x88680000, len(want))
        b.uc.mem_write(b.at["recomp_packed"] & 0x1FFFFFFF, b"".join(w.to_bytes(4, ORDER) for w in words))
        found = []
        b.uc.hook_add(unicorn.UC_HOOK_CODE, lambda uc, *a: found.append(bytes(uc.mem_read(0x08680000, len(want)))),
                      None, b.at["init_trap_vectors"], b.at["init_trap_vectors"])
        self.assertTrue(b.run(b.at["reset_entry"], b.at["prom_main"]), b.out)
        self.assertEqual(found, [want])

    def test_a_little_endian_image_takes_its_ram_out_of_sgi_s_memory_list(self):
        b, end = Board(), 0x800
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0xA87FE000)
        b.uc.reg_write(mc.UC_MIPS_REG_31, 0x80000000 + end)
        self.assertTrue(b.run(b.at["fn_bfc02470"], 0x80000000 + end, 100_000), b.out)
        args = [int.from_bytes(b.uc.mem_read(at, 4), ORDER) for at in (0x20, 0x24, 0x28)]
        # FirmwarePermanent, from the first unpacked page up to SGI's own data; a big-endian image has nothing there
        self.assertEqual(args, [0, 0, 0] if BIG else [0x08680000, 0xC0, 7])

    def test_a_fault_is_reported_once_bev_is_clear(self):
        b = Board()
        self.assertTrue(b.run(b.at["reset_entry"], b.at["prom_main"]), b.out)
        for vector in (0x000, 0x080, 0x100, 0x180):
            b.out.clear()
            b.uc.emu_start(0x80000000 + vector, 0, count=100_000)
            self.assertRegex(bytes(b.out).decode(), r"^\nshoji: exception [0-9a-f]{8} [0-9a-f]{8} [0-9a-f]{8}\n$", hex(vector))

    def test_an_exception_is_reported_on_the_console(self):
        b = Board()
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0xA87FE000)
        b.uc.emu_start(b.at["exception_entry"], 0, count=100_000)
        self.assertRegex(bytes(b.out).decode(), r"^\nshoji: exception [0-9a-f]{8} [0-9a-f]{8} [0-9a-f]{8}\n$")


class Devices(unittest.TestCase):
    def test_sgis_addresses_reach_the_register_in_the_cpu_s_byte_order(self):
        b, stores = Cpu(), []
        b.uc.mem_map(0x1F0F0000, 0x1000)
        for base in (MC, HPC, 0x1FB91000, 0x1FB93000, 0x1FBD9000, 0x1F0F0000):
            b.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, lambda uc, kind, at, size, value, _: stores.append((at, size, value)),
                          None, base, base + 0xFFF)
        b.call("poke_devices", 0xBFA000FC)
        want = [(0x1FA000D4, 4, 0x11223344), (0x1FBD9833, 1, 0x55), (0x1FBD9812, 2, 0x6677), (0x1FBD9858, 4, 0x8899AABB),
                (0x1FA000FC, 4, 0xCCDDEEFF)]
        if not BIG:
            # MC registers four down, the HPC3's bytes and halfwords in the other lane, its words where they were
            want = [(0x1FA000D0, 4, 0x11223344), (0x1FBD9830, 1, 0x55), (0x1FBD9810, 2, 0x6677), (0x1FBD9858, 4, 0x8899AABB),
                    (0x1FA000F8, 4, 0xCCDDEEFF)]
        # a little-endian CPU's DMA descriptors (GIO_MISC bit 1) and SCSI data (channel bit 1) are in its own order
        order = 0 if BIG else 2
        want += [(0x1FBB0004, 4, 0x1 | order), (0x1FB91004, 4, 0x10 | order), (0x1FB93004, 4, 0x40 | order)]
        want += [(0x1F0F0243 ^ (0 if BIG else 3), 1, 0x77), (0x1F0F0242 ^ (0 if BIG else 2), 2, 0x1D01), (0x1F0F0240, 4, 0x2468ACE0)]
        self.assertEqual(stores, want)


class Start(unittest.TestCase):
    """Start System's offer to NT: the ARC layer in a flash slot, entered with the banks moved to physical 0."""
    VECTOR, FLUSH, SLOT = 0x88000800, 0xBFC7FE00, 0x60000
    ENTRY, LAYER = 0xA0411000, bytes(range(256)) * 3

    def board(self, slot=True, bank0=0x2320):
        b, log = Cpu(), []
        put = lambda at, v: b.uc.mem_write(at, v.to_bytes(4, ORDER))
        put(0x1020, self.VECTOR)
        put(self.VECTOR - 0x80000000 + 4 * 34, self.FLUSH)
        b.uc.mem_write(self.FLUSH - 0xA0000000, (0x03E00008).to_bytes(4, ORDER) + bytes(4))
        b.uc.hook_add(unicorn.UC_HOOK_CODE, lambda *a: log.append("flush"), None, self.FLUSH, self.FLUSH)
        if slot:
            data = layerslot.blob("ip22", self.LAYER)
            b.uc.mem_write(ROM + self.SLOT, layerslot.table([(self.SLOT + 0x100, len(data))]))
            b.uc.mem_write(ROM + self.SLOT + 0x100, data)
        # one 16 MiB bank where SGI's PROM puts it, the others off
        b.regs.update({MEMCFG0: bank0 << 16, MEMCFG1: 0})
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0xA87FE000)
        b.uc.reg_write(mc.UC_MIPS_REG_31, self.FLUSH + 0x100)
        entered = b.run(b.at["autoboot"] | 0xBFC00000, self.ENTRY, 3_000_000) if slot and not BIG and bank0 == 0x2320 else None
        if entered is None:
            self.assertTrue(b.run(b.at["autoboot"] | 0xBFC00000, self.FLUSH + 0x100, 3_000_000), b.out)
        return b, log, entered

    def test_autoboot_goes_on_without_a_layer_or_on_a_big_endian_cpu(self):
        for slot in (False,) + ((True,) if BIG else ()):
            b, log, _ = self.board(slot)
            self.assertEqual((b.uc.reg_read(mc.UC_MIPS_REG_2), b.regs[MEMCFG0], log, b.out), (1, 0x2320 << 16, [], b""))

    @unittest.skipIf(BIG, "the offer is the little-endian build's")
    def test_banks_that_are_not_where_sgi_s_prom_puts_them_are_left_alone(self):
        b, log, _ = self.board(bank0=0x2300)
        self.assertEqual((b.regs[MEMCFG0], log), (0x2300 << 16, []))
        self.assertIn(b"staying with the PROM", bytes(b.out))

    @unittest.skipIf(BIG, "the offer is the little-endian build's")
    def test_the_layer_is_entered_with_the_banks_at_zero_and_its_record(self):
        b, log, entered = self.board()
        self.assertTrue(entered, b.out)
        self.assertEqual(log, ["flush"])
        self.assertEqual((b.regs[MEMCFG0], b.regs[MEMCFG1]), (0x2300 << 16, 0))
        self.assertEqual(b.uc.reg_read(mc.UC_MIPS_REG_4), 0xA0410000)
        # written where the move takes them from: physical 0x411000 is offset 0x411000 of bank 0
        self.assertEqual(bytes(b.uc.mem_read(RAM + 0x411000, len(self.LAYER))), self.LAYER)
        rec = bytes(b.uc.mem_read(RAM + 0x410000, 0x100))
        self.assertEqual((rec[:6], rec[8:12], rec[16:20]), (b"NTCL\x01\x16", (0xA0411000).to_bytes(4, "big"), (0x411000).to_bytes(4, "big")))
        # one range: 16 MiB of free memory from page 0
        self.assertEqual(rec[28:40], bytes([7, 0, 0, 0]) + (0).to_bytes(4, "big") + (0x1000).to_bytes(4, "big"))
        # the pages the layer reads at entry: the marker, host id 0 and no environment seed
        self.assertEqual(int.from_bytes(b.uc.mem_read(RAM + 0x60000, 4), ORDER), 0x1E11F00D)
        self.assertEqual(bytes(b.uc.mem_read(RAM + 0x60004, 32)), bytes(32))
        self.assertEqual(bytes(b.uc.mem_read(RAM + 0x62000, 0x1C00)), bytes(0x1C00))


SIZES = 0x087C7AD8
CONFIG, PRID, TAGLO, TAGHI = 16, 15, 28, 29
CACHED_ALIAS = 0x9FC00000
RETURN = 0xBFC7FF00
# the model's RAM before anything writes it
UNSET = 0xA5A5A5A5


class Cpu(Board):
    """The CP0 cache registers, one secondary cache's tags, a Z8530 command port and the CPU board's EEPROM."""

    def __init__(self, scache=1 << 20, prid=0x0460, words=()):
        self.cp0 = {CONFIG: (2 << 9) | (3 << 6) | (0 if scache else 1 << 17), PRID: prid, TAGLO: 0, TAGHI: 0}
        self.scache, self.tags, self.ops = scache, {}, []
        self.commands, self.eeprom, self.pins = [], dict(words), 0
        self.bits, self.shift, self.loads = [], [], []
        super().__init__()
        self.uc.hook_add(unicorn.UC_HOOK_CODE, self.step)
        # Unicorn reports physical addresses; this stops short of the stack
        self.uc.hook_add(unicorn.UC_HOOK_MEM_READ, self.fill, None, RAM, RAM + 0x600000 - 1)

    def step(self, uc, pc, size, _):
        w = int.from_bytes(uc.mem_read(pc & 0x1FFFFFFF, 4), ORDER)
        rt, rd = w >> 16 & 31, w >> 11 & 31
        if w == 0x42000018 and 14 in self.cp0:
            uc.reg_write(mc.UC_MIPS_REG_PC, self.cp0[14])
        elif w >> 26 == 0x2F:
            address = (uc.reg_read(mc.UC_MIPS_REG_0 + (w >> 21 & 31)) + (w & 0xFFFF)) & 0xFFFFFFFF
            self.ops.append((rt, address, pc >> 29))
            if self.scache and rt == 0x0B:
                self.tags[address % self.scache] = self.cp0[TAGLO]
            elif self.scache and rt == 0x07:
                self.cp0[TAGLO] = self.tags.get(address % self.scache, 0)
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)
        elif w >> 26 == 0x10 and w >> 21 & 31 in (0, 4) and rd in self.cp0:
            if w >> 21 & 4:
                self.cp0[rd] = uc.reg_read(mc.UC_MIPS_REG_0 + rt)
            else:
                uc.reg_write(mc.UC_MIPS_REG_0 + rt, self.cp0[rd])
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)

    def fill(self, uc, kind, at, size, value, _):
        self.loads.append(at)
        if self.scache:
            self.tags[at % self.scache] = 1

    def mc_read(self, uc, off, size, _):
        if off - MOVE == 0x30:
            out = self.shift[0] if self.shift else 0
            return self.pins & ~0x10 | (0x10 if out else 0)
        return super().mc_read(uc, off, size, _)

    def mc_write(self, uc, off, size, value, _):
        if off - MOVE != 0x30:
            return super().mc_write(uc, off, size, value, _)
        if not value & 2:
            self.bits, self.shift = [], []
        elif value & 4 and not self.pins & 4:
            if len(self.bits) < 11:
                self.bits.append(value >> 3 & 1)
                # the first data bit comes with the first edge after the command
                if len(self.bits) == 11:
                    assert self.bits[:3] == [1, 1, 0], self.bits
                    word = self.eeprom.get(int("".join(map(str, self.bits[3:])), 2), 0)
                    self.shift = [None] + [word >> i & 1 for i in range(15, -1, -1)]
            elif self.shift:
                self.shift.pop(0)
        self.pins = value

    def io_write(self, uc, off, size, value, _):
        if 0x1FBD9000 + off == SCC ^ LANE:
            self.commands.append(value & 0xFF)
        super().io_write(uc, off, size, value, _)

    def call(self, name, *args, alias=0xBFC00000, sp=0xA87FE000):
        uc = self.uc
        for n, v in enumerate(args):
            uc.reg_write(mc.UC_MIPS_REG_4 + n, v)
        uc.reg_write(mc.UC_MIPS_REG_29, sp)
        back = alias | (RETURN & 0xFFFFF)
        uc.reg_write(mc.UC_MIPS_REG_31, back)
        assert self.run(alias | (self.at[name] & 0xFFFFF), back), name + " did not return"
        return uc.reg_read(mc.UC_MIPS_REG_2)

    def sizes(self):
        word = lambda at: int.from_bytes(self.uc.mem_read(at, 4), ORDER)
        return {at: word(0x087C7A00 + at) for at in (0xD8, 0xDC, 0xE0, 0xE4, 0xE8, 0xEC, 0xF4, 0xF8, 0xFC, 0x100, 0x108)} | {"mask": word(0x08747500)}


class Routines(unittest.TestCase):
    def test_serial_console_is_set_for_9600_8n1(self):
        b = Cpu()
        b.call("setup_serial_console")
        pairs = [(9, 0xC0), (4, 0x44), (3, 0xC0), (5, 0xE2), (11, 0x50), (12, 10), (13, 0), (14, 1), (3, 0xC1), (5, 0xEA)]
        self.assertEqual(b.commands, [x for pair in pairs for x in pair])

    def test_secondary_cache_probe_finds_each_size_uncached(self):
        for size in (1 << 19, 1 << 20, 1 << 22):
            b = Cpu(scache=size)
            self.assertEqual(b.call("size_secondary_cache"), size, hex(size))
        self.assertEqual(Cpu(scache=0).call("size_secondary_cache"), 0)

    def test_cache_sizes_are_recorded_from_the_uncached_alias(self):
        b = Cpu()
        b.uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x30410001)
        # called cached: it returns there, but the tags are written uncached
        b.call("record_cache_sizes", alias=CACHED_ALIAS)
        self.assertEqual({(op, seg) for op, _, seg in b.ops}, {(8, 5), (9, 5), (11, 5), (7, 5)})
        self.assertEqual(b.uc.reg_read(mc.UC_MIPS_REG_CP0_STATUS), 0x30410001)
        self.assertEqual(b.sizes(), {0xD8: 0x4000, 0xDC: 16, 0xE0: 0x8000, 0xE4: 16, 0xE8: 1 << 20, 0xEC: 128, 0xF4: UNSET,
                                     0xF8: 127, 0xFC: 15, 0x100: 15, 0x108: UNSET, "mask": 127})

    def test_an_r5000_without_a_secondary_cache_reads_its_size_from_the_eeprom(self):
        b = Cpu(scache=0, prid=0x2321, words={0x11: 0x80})
        b.call("record_cache_sizes")
        self.assertEqual(b.sizes(), {0xD8: 0x4000, 0xDC: 32, 0xE0: 0x8000, 0xE4: 32, 0xE8: 0, 0xEC: 32, 0xF4: 0x80000,
                                     0xF8: 31, 0xFC: 31, 0x100: 31, 0x108: 0x4000, "mask": 31})

    def test_eeprom_read_returns_the_word_and_deselects(self):
        b = Cpu(words={0: 0x0412, 0x11: 0xBEEF})
        self.assertEqual(b.call("read_cpu_eeprom", 0x11), 0xBEEF)
        self.assertEqual(b.call("read_cpu_eeprom", 0), 0x0412)
        self.assertEqual(b.pins & 2, 0)

    def test_a_range_is_flushed_by_loading_each_line_and_its_alias(self):
        b = Cpu()
        b.call("flush_secondary_range", 0x88001010, 0x100)
        lines = [0x88001000, 0x88001080, 0x88001100]
        self.assertEqual([a for op, a, _ in b.ops if op == 0x13], [x ^ 0x400000 for x in lines])
        self.assertEqual(b.loads, [y & 0x1FFFFFFF for x in lines for y in (x, x ^ 0x400000)])


    def test_the_ram_vectors_are_ours_not_copies_of_sgis_code(self):
        b, flushed = Cpu(), []
        at = b.at["write_back_dcache"]
        args = (mc.UC_MIPS_REG_4, mc.UC_MIPS_REG_5)
        b.uc.hook_add(unicorn.UC_HOOK_CODE, lambda uc, *a: flushed.append(tuple(map(uc.reg_read, args))), None, at, at)
        b.call("init_trap_vectors")
        entry = b.at["exception_entry"]
        word = lambda at: int.from_bytes(b.uc.mem_read(at, 4), ORDER)
        for vector, target in ((0x000, entry), (0x080, entry), (0x100, entry | 0x20000000), (0x180, entry)):
            lui, addiu, jr, delay = (word(vector + 4 * n) for n in range(4))
            self.assertEqual((lui >> 16, addiu >> 16, jr, delay), (0x3C1A, 0x275A, 0x03400008, 0), hex(vector))
            self.assertEqual(((lui & 0xFFFF) << 16) + ((addiu & 0xFFFF) - ((addiu & 0x8000) << 1)) & 0xFFFFFFFF, target)
        self.assertEqual((word(0x1014), word(0x1018)), (entry, entry))
        self.assertEqual({op for op, _, _ in b.ops}, {0x15, 0x10})
        # or a dirty line holding them is written back over what the PROM stores uncached beside them
        self.assertEqual(flushed, [(0x80001014, 0x60)])

    def test_clock_ram_is_copied_and_then_read_again(self):
        b, reads = Cpu(), []
        # the clock chip: a byte register a word, the lanes above it not driven
        b.uc.mmio_map(0x1FBE0000, 0x1000, lambda uc, off, *a: reads.append(off) or 0xFFFFFF00 | off // 4 & 0xFF, None,
                      lambda *a: None, None)
        # it returns past the last register of the second round, which translated callers pass on
        self.assertEqual(b.call("read_clock_ram", 0xFA, 3, 0x88001000), 0xBFBE0000 + 4 * 0xFD)
        self.assertEqual(bytes(b.uc.mem_read(0x08001000, 5)), bytes([0x3A, 0x3B, 0x3C, 0, 0xA5]))
        self.assertEqual(reads, [0x100 + 4 * n for n in (0xFA, 0xFB, 0xFC)] * 2)
        self.assertEqual(b.call("read_clock_ram", 0, 0, 0x88001000), 0xBFBE0100)
        self.assertEqual((bytes(b.uc.mem_read(0x08001000, 2)), len(reads)), (bytes([0, 0x3B]), 6))

    def test_kseg0_is_made_uncached_and_the_rest_of_config_kept(self):
        b = Cpu()
        b.cp0[CONFIG] = 0x0002E4BB
        b.call("uncache_kseg0")
        self.assertEqual(b.cp0[CONFIG], 0x0002E4BA)


class JumpBuffer(unittest.TestCase):
    def test_the_buffer_is_sgi_s_eleven_words(self):
        b, buf = Cpu(), 0x88001000
        kept = [16, 17, 18, 19, 20, 21, 22, 23, 30]
        for n in kept:
            b.uc.reg_write(mc.UC_MIPS_REG_0 + n, 0x1000 + n)
        self.assertEqual(b.call("recomp_setjmp", buf), 0)
        words = [int.from_bytes(b.uc.mem_read(0x08001000 + 4 * n, 4), ORDER) for n in range(13)]
        self.assertEqual(words, [0xBFC7FF00, 0xA87FE000, 0x101E] + list(range(0x1010, 0x1018)) + [UNSET, UNSET])
        for n in kept:
            b.uc.reg_write(mc.UC_MIPS_REG_0 + n, 0)
        # it returns from the setjmp again, with its registers, and 1 for 0
        self.assertEqual(b.call("recomp_longjmp", buf, 0), 1)
        self.assertEqual([b.uc.reg_read(mc.UC_MIPS_REG_0 + n) for n in kept], [0x1000 + n for n in kept])


class Fault(unittest.TestCase):
    ARMED, BUFFER = 0x08740E94, 0x88001000
    KEPT = [16, 17, 18, 19, 20, 21, 22, 23, 30]

    def take(self, code, status=0x30410001 & ~0x400000):
        """An exception with a buffer armed by setjmp; what the handler left, run until it returns there or gives up."""
        b = Cpu()
        for n in self.KEPT:
            b.uc.reg_write(mc.UC_MIPS_REG_0 + n, 0x1000 + n)
        b.call("recomp_setjmp", self.BUFFER)
        b.uc.mem_write(self.ARMED, self.BUFFER.to_bytes(4, ORDER))
        for n in self.KEPT:
            b.uc.reg_write(mc.UC_MIPS_REG_0 + n, 0)
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0xA87F0000)
        b.uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, status)
        b.cp0.update({8: 0, 13: code << 2, 14: 0x88002000})
        b.regs[0xE8], b.regs[0xF8] = 0x400, 0x800
        back = b.run(b.at["exception_entry"], 0xBFC00000 | (RETURN & 0xFFFFF), 100_000)
        return b, back

    def test_a_fault_returns_from_the_armed_buffers_setjmp(self):
        b, back = self.take(7)
        self.assertTrue(back, b.out)
        self.assertEqual(b.uc.reg_read(mc.UC_MIPS_REG_2), 1)
        self.assertEqual(b.uc.reg_read(mc.UC_MIPS_REG_29), 0xA87FE000)
        self.assertEqual([b.uc.reg_read(mc.UC_MIPS_REG_0 + n) for n in self.KEPT], [0x1000 + n for n in self.KEPT])
        # disarmed, and the bus error interrupt's source cleared
        self.assertEqual((bytes(b.uc.mem_read(self.ARMED, 4)), b.regs[0xE8], b.regs[0xF8], b.out), (bytes(4), 0, 0, b""))

    def test_a_breakpoint_a_cache_error_or_a_boot_vector_fault_is_still_reported(self):
        for code, status in ((9, 0x30010001), (7, 0x30010005), (7, 0x30410001)):
            b, back = self.take(code, status)
            self.assertFalse(back, (code, hex(status)))
            self.assertIn(b"shoji: exception", b.out)


class Probe(unittest.TestCase):
    ADDRESS, RECORD, BEFORE = 0x88001000, 0x08740E94, 0x12345678

    def probe(self, width, fault):
        b, log = Cpu(), []
        b.uc.mem_write(self.RECORD, self.BEFORE.to_bytes(4, ORDER))
        b.uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x30410001)
        b.regs[0xE8] = 5
        b.uc.hook_add(unicorn.UC_HOOK_MEM_READ, lambda uc, kind, at, size, *a: log.append(("load", at, size)), None, 0x08001000, 0x08001003)

        def callee(uc, pc, size, name):
            log.append(name)
            back = uc.reg_read(mc.UC_MIPS_REG_31)
            # the bus error arrives during the delay and returns through the armed buffer
            if name == "delay_us" and fault:
                uc.reg_write(mc.UC_MIPS_REG_4, int.from_bytes(uc.mem_read(self.RECORD, 4), ORDER))
                uc.reg_write(mc.UC_MIPS_REG_5, 1)
                back = b.at["recomp_longjmp"]
            uc.reg_write(mc.UC_MIPS_REG_PC, back)

        for name in ("save_vectors", "restore_vectors", "delay_us"):
            b.uc.hook_add(unicorn.UC_HOOK_CODE, callee, name, b.at[name], b.at[name])
        got = b.call("probe_address", self.ADDRESS, width)
        self.assertEqual(int.from_bytes(b.uc.mem_read(self.RECORD, 4), ORDER), self.BEFORE)
        self.assertEqual(b.uc.reg_read(mc.UC_MIPS_REG_CP0_STATUS), 0x30410001)
        self.assertEqual(b.regs[0xE8], 0)
        self.assertEqual(log, ["save_vectors", ("load", 0x08001000, width), "delay_us", "restore_vectors"])
        return got

    def test_it_loads_the_width_asked_for_and_says_whether_that_faulted(self):
        for width in (1, 2, 4):
            self.assertEqual(self.probe(width, False), 0, width)
        self.assertEqual(self.probe(4, True), 1)


class PromRam(unittest.TestCase):
    """Clearing PROM RAM and the entry that starts over on a fresh stack."""
    MARKER, NONCONS, STACK, SIZE, HI = 0x087C7AD0, 0x08740DC8, 0x08740E40, 0x08740DBC, 0x087C7AD4
    FROM_PROM, OUTSIDE = 0xBFC7FF00, 0x88001000

    def board(self, scache=1 << 20):
        b = Cpu(scache=scache)
        b.log = []

        def stand_in(uc, pc, size, name):
            b.log.append((name, uc.reg_read(mc.UC_MIPS_REG_29)))
            if name == "size_memory_banks":
                uc.reg_write(mc.UC_MIPS_REG_2, 0x10000000)
            uc.reg_write(mc.UC_MIPS_REG_PC, uc.reg_read(mc.UC_MIPS_REG_31))

        for name in ("reset_hpc3_channels", "start_audio_transmit", "size_memory_banks", "pulse_gio_reset", "fn_bfc02470",
                     "arm_power_switch", "prom_monitor", "close_devices", "show_halt", "write_back_whole_dcache"):
            b.uc.hook_add(unicorn.UC_HOOK_CODE, stand_in, name, b.at[name], b.at[name])
        return b

    def word(self, b, at):
        return int.from_bytes(b.uc.mem_read(at, 4), ORDER)

    def test_prom_ram_is_cleared_between_two_cache_write_backs(self):
        for scache, ops in ((1 << 20, {3}), (0, {0, 1})):
            b = self.board(scache)
            # SGI calls it with no stack of its own: ours must be outside what it clears
            b.call("wipe_prom_ram", sp=0x88004000)
            for at in (0x08740000, 0x087FE000, 0x087FFFFC):
                if at not in (self.STACK, self.SIZE):
                    self.assertEqual(self.word(b, at), 0, hex(at))
            self.assertEqual(self.word(b, 0x0873FFFC), UNSET)
            self.assertEqual({op for op, _, _ in b.ops}, ops)
            self.assertEqual((self.word(b, self.MARKER), self.word(b, self.HI)), (0xFEEDDEAD, 0))
            # the test calls from uncached kseg1, and SGI's stack is in the caller's segment
            self.assertEqual((self.word(b, self.STACK), self.word(b, self.SIZE)), (0xA87FFFF0, 0x10000000))

    def enter(self, back, noncons=0, marker=0xFEEDDEAD):
        b = self.board()
        b.uc.mem_write(self.MARKER, marker.to_bytes(4, ORDER))
        b.uc.mem_write(self.NONCONS, noncons.to_bytes(4, ORDER))
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0x88002000)
        b.uc.reg_write(mc.UC_MIPS_REG_31, back)
        stop = b.at["fn_bfc02808"]  # the interactive set-up reaches it
        self.assertTrue(b.run(b.at["enter_interactive_mode"], stop, 30_000_000), b.log)
        return b

    def test_from_the_prom_the_monitor_is_entered_on_a_fresh_stack_without_clearing(self):
        b = self.enter(self.FROM_PROM)
        self.assertEqual(b.log[0][0], "prom_monitor")
        # under the top by no more than our own frame
        self.assertTrue(0xA87FFFF0 - 64 <= b.log[0][1] <= 0xA87FFFF0, hex(b.log[0][1]))
        self.assertEqual(b.log[1][0], "reset_hpc3_channels")

    def test_open_devices_are_closed_and_a_loaded_program_starts_over(self):
        for back, noncons, first in ((self.FROM_PROM, 1, ["close_devices"]), (self.OUTSIDE, 0, [])):
            b = self.enter(back, noncons)
            names = [n for n, _ in b.log]
            self.assertEqual(names[:len(first) + 3], first + ["reset_hpc3_channels", "start_audio_transmit", "size_memory_banks"])
            self.assertEqual(names[len(first) + 3:], ["pulse_gio_reset", "fn_bfc02470", "arm_power_switch",
                                                      "prom_monitor", "write_back_whole_dcache"])
            # the monitor runs 0x1000 under the top, in the segment of the clearing code
            top = self.word(b, self.STACK)
            self.assertIn(top, (0x887FFFF0, 0xA87FFFF0))
            self.assertTrue(top - 0x1000 - 64 <= dict(b.log)["prom_monitor"] <= top - 0x1000)

    def test_halt_starts_over_and_says_so_instead_of_entering_the_monitor(self):
        b = self.board()
        b.uc.reg_write(mc.UC_MIPS_REG_29, 0x88002000)
        self.assertTrue(b.run(b.at["halt_system"], b.at["fn_bfc02808"], 30_000_000), b.log)
        self.assertEqual([n for n, _ in b.log], ["reset_hpc3_channels", "start_audio_transmit", "size_memory_banks", "pulse_gio_reset",
                                                 "fn_bfc02470", "arm_power_switch", "show_halt", "write_back_whole_dcache"])

    def test_the_callers_address_is_returned(self):
        for alias in (0xBFC00000, CACHED_ALIAS):
            self.assertEqual(Cpu().call("caller_address", alias=alias), alias | (RETURN & 0xFFFFF))


class Counter(unittest.TestCase):
    """8254 counter 2 timed over a delay; its byte registers are at SGI's big-endian addresses."""
    IOC_WORD, FLIP = 0x1FBD9858, 0 if BIG else 3

    def board(self, sysid, counts):
        b, writes = Cpu(), []
        reads = [byte for count in counts for byte in (count & 0xFF, count >> 8)]

        def read(uc, off, size, _):
            at = 0x1FBD9000 + off
            if size == 4:
                return sysid
            if at == (0x1FBD903B ^ self.FLIP) or at == (0x1FBD98BB ^ self.FLIP):
                return reads.pop(0)
            return 0

        def write(uc, off, size, value, _):
            writes.append(((0x1FBD9000 + off) ^ self.FLIP, value & 0xFF))

        b.uc.mem_unmap(0x1FBD9000, 0x1000)
        b.uc.mmio_map(0x1FBD9000, 0x1000, read, None, write, None)
        return b, writes, reads

    def test_the_second_reading_is_taken_from_ten_thousand(self):
        for sysid, base in ((0, 0x1FBD9030), (0x28, 0x1FBD98B0)):
            b, writes, reads = self.board(sysid, [20000, 20000, 10001, 0x1234])
            self.assertEqual(b.call("counter_delay"), 10000 - 0x1234)
            self.assertEqual(reads, [])
            pass_ = [(base + 0xF, 0xB4), (base + 0xB, 0x10), (base + 0xB, 0x27), (base + 0xF, 0x80)]
            self.assertEqual(writes, (pass_ * 2 + [(base + 0xF, 0xB8)]) * 2)

    def test_a_pass_costs_what_a_pass_of_the_delay_it_calibrates_costs(self):
        b, writes, _ = self.board(0, [0x1234, 0x1234])
        # instructions run since the last timer write, kept at the latch that ends each wait
        ran, waits = [0], []
        b.uc.hook_add(unicorn.UC_HOOK_CODE, lambda *a: ran.__setitem__(0, ran[0] + 1))
        latch = lambda uc, kind, at, size, value, _: (waits.append(ran[0]) if value & 0xFF == 0x80 else None, ran.__setitem__(0, 0))
        b.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, latch, None, 0x1FBD9000, 0x1FBD9FFF)
        b.call("counter_delay")
        cost = []
        for passes in (1, 513):
            ran[0] = 0
            b.call("delay_loop", passes, 1)
            cost.append(ran[0])
        self.assertEqual([w // 513 for w in waits], [(cost[1] - cost[0]) // 512] * 2)

    def test_an_old_board_returns_a_constant_by_the_callers_segment(self):
        for alias, want in ((0xBFC00000, 0x12C), (CACHED_ALIAS, 0x14)):
            b, writes, _ = self.board(0x22, [])
            self.assertEqual((b.call("counter_delay", alias=alias), writes), (want, []))


class ScsiDma(unittest.TestCase):
    """HPC3 SCSI descriptors: three words, the second the end flag (31) and the count (13:0), in either byte order."""
    STATE, TABLE, CONTROL = 0x88001000, 0x88002000, 0x1FB91004

    def board(self):
        b = Cpu()
        self.put(b, self.STATE, 0, 0, 0, 64, 0x08002000, self.TABLE)
        self.put(b, 0x087C7AF0, 0)
        for n in range(8):
            # the bits the routines keep
            self.put(b, self.TABLE + 16 * n, 0, 0x40008000, 0, 0)
        return b

    def put(self, b, at, *words):
        b.uc.mem_write(at & 0x1FFFFFFF, b"".join(w.to_bytes(4, ORDER) for w in words))

    def get(self, b, at, n):
        data = b.uc.mem_read(at & 0x1FFFFFFF, 4 * n)
        return [int.from_bytes(data[4 * i:4 * i + 4], ORDER) for i in range(n)]

    def chain(self, b, n):
        return [self.get(b, self.TABLE + 16 * i, 3) for i in range(n)]

    def test_a_buffer_is_split_at_page_boundaries_and_the_chain_ended(self):
        b = self.board()
        self.assertEqual(b.call("map_scsi_dma", self.STATE, 0x88010F00, 0x2000), 0x2000)
        self.assertEqual(self.chain(b, 4), [[0x08010F00, 0x40008100, 0x08002010], [0x08011000, 0x40009000, 0x08002020],
                                            [0x08012000, 0x40008F00, 0x08002030], [0, 0xC0008000, 0]])

    def test_a_short_table_and_an_odd_buffer(self):
        b = self.board()
        self.put(b, self.STATE + 12, 2)
        self.assertEqual(b.call("map_scsi_dma", self.STATE, 0x88010F00, 0x3000), 0x1100)
        self.assertEqual([d[1] & 0x80003FFF for d in self.chain(b, 3)], [0x100, 0x1000, 0x80000000])
        self.assertEqual(b.call("map_scsi_dma", self.STATE, 0x88010002, 8), 0)

    def test_a_partial_read_moves_the_chain_on_by_what_arrived(self):
        b = self.board()
        stored = []
        b.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, lambda uc, kind, at, size, v, _: stored.append((at, v)), None, 0x1FB91000, 0x1FB91FFF)
        # SGI's channel table, in the flash
        self.put(b, 0x1FC7B418, 0xBFB91004)
        self.assertEqual(b.call("map_scsi_dma", self.STATE, 0x88010000, 0x3000), 0x3000)
        self.assertEqual(b.call("flush_scsi_dma", self.STATE, 1, 0x1800), 0)
        self.assertEqual(stored, [(self.CONTROL, 0x28 | (0 if BIG else 2))])
        self.assertEqual(self.chain(b, 2)[1], [0x08011800, 0x40008800, 0x08002020])
        self.assertEqual(self.get(b, self.STATE + 8, 1), [1])


HAL2, SAMPLES, CURSOR = 0x1FBD8000, 0x08800010, 0x08740008
# the PROM's tunes: data, length word
TUNES = {0: (0x1FC55AC0, 0x1FC60EBC), 1: (0x1FC60EC0, 0x1FC6A030), 2: (0x1FC6A034, 0x1FC6DB30)}
CALLEES = {"audio_alloc": 1, "read_nvram_string": 2, "parse_number": 2, "wait_audio_dma": 3, "setup_hal2": 0,
           "enable_audio_output": 0, "start_audio_dma": 3, "build_audio_descriptors": 3}


class Audio(Cpu):
    """The HAL2's revision and volume registers, with the routines play_startup_tune calls done here."""

    def __init__(self, data=b"", tune=0, volume=80, revision=0):
        super().__init__()
        self.volume, self.log, self.fetched = volume, [], set()
        self.uc.mmio_map(HAL2, 0x1000, lambda uc, off, *a: revision if off == 0x20 else 0, None,
                         lambda uc, off, size, value, _: self.log.append(("write", off, value)), None)
        start, length = TUNES[tune]
        self.uc.mem_write(start, data)
        self.uc.mem_write(length, len(data).to_bytes(4, ORDER))
        for name in CALLEES:
            self.uc.hook_add(unicorn.UC_HOOK_CODE, self.callee, name, self.at[name], self.at[name])
            alias = self.at[name] & ~0x20000000
            self.uc.hook_add(unicorn.UC_HOOK_CODE, self.callee, name, alias, alias)
        self.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, lambda *a: self.fetched.add(a[0].reg_read(mc.UC_MIPS_REG_PC) >> 29),
                         None, SAMPLES, SAMPLES + 0x10000)

    def callee(self, uc, pc, size, name):
        args = tuple(uc.reg_read(mc.UC_MIPS_REG_4 + i) for i in range(CALLEES[name]))
        result = 0
        if name == "audio_alloc":
            result = int.from_bytes(uc.mem_read(CURSOR, 4), ORDER)
            uc.mem_write(CURSOR, (result + args[0]).to_bytes(4, ORDER))
        elif name == "parse_number":
            uc.mem_write(args[1] & 0x1FFFFFFF, self.volume.to_bytes(4, ORDER))
        else:
            self.log.append((name, *args))
        uc.reg_write(mc.UC_MIPS_REG_2, result)
        uc.reg_write(mc.UC_MIPS_REG_PC, uc.reg_read(mc.UC_MIPS_REG_31))

    def samples(self, n):
        raw = bytes(self.uc.mem_read(SAMPLES, 4 * n))
        return [int.from_bytes(raw[4 * i:4 * i + 4], ORDER, signed=True) >> 8 for i in range(n)]


class Tune(unittest.TestCase):
    def test_the_tune_is_decoded_cached_and_handed_to_the_audio_dma(self):
        b = Audio(bytes([0x7F, 0x08]))
        b.call("play_startup_tune", 0)
        # by hand from the spec: steps 7, 16, 34, 31
        self.assertEqual(b.samples(4), [12, -18, -14, -17])
        self.assertEqual(b.fetched, {4})
        self.assertEqual(bytes(b.uc.mem_read(SAMPLES + 16, 4)), b"\xa5" * 4)
        descriptors, samples = 0xA8800010 + 2000000, 0xA8800010
        self.assertEqual(b.log, [("read_nvram_string", 0xE8, 3), ("setup_hal2",), ("write", 0x804, 80),
                                 ("write", 0x800, 80), ("build_audio_descriptors", descriptors, samples, 16),
                                 ("enable_audio_output",), ("start_audio_dma", descriptors, 0, 1),
                                 ("start_audio_dma", descriptors, 0, 2)])
        self.assertEqual(int.from_bytes(b.uc.mem_read(0x08740004, 4), ORDER), descriptors)

    def test_the_predictor_and_index_saturate(self):
        b = Audio(b"\x77" * 16 + b"\xff" * 16)
        b.call("play_startup_tune", 0)
        samples = b.samples(64)
        self.assertEqual((samples[31], samples[63]), (32767, -32768))

    def test_the_later_tunes_wait_for_the_audio_dma(self):
        wait = ("wait_audio_dma", 1, 2, 3000)
        for tune, waits in ((1, 1), (2, 2)):
            b = Audio(b"\x7f", tune)
            b.call("play_startup_tune", tune)
            self.assertEqual(b.samples(2), [12, -18])
            self.assertEqual(b.log.count(wait), waits)
            self.assertEqual(b.log[-1], wait)

    def test_no_audio_or_no_volume_is_silent(self):
        for b in (Audio(b"\x7f", revision=0x8000), Audio(b"\x7f", volume=0)):
            b.call("play_startup_tune", 0)
            self.assertEqual([x for x in b.log if x[0] != "read_nvram_string"], [])


if __name__ == "__main__":
    unittest.main()
