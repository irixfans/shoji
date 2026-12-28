"""Runs the little-endian image (ip24prom-le.elf, named by IP24PROM_LE_ELF) from its reset vector in Unicorn against a stand-in
machine: flash with the layer slot (mkflash.py), an MC with the page's registers whose bank decode, wrap, sub-banks and SIMM lanes
answer like fitted DRAM (chips, platforms/ip22/prom-memory-bringup.md), and an SCC that is always ready. RAM exists only where a valid
bank decodes it, so a PROM that touches RAM, or a stack (SP starts at zero), before the memory is up stops with an unmapped access.
The stand-in is ours, not the model's: it shows the PROM's code does what its host tests say, not how the MC or the HPC3 answer.
Newport is a stand-in too (`Newport`): it keeps the order of the PROM's REX3 and display-bus writes and the state the chips would hold.
Run: IP24PROM_LE_ELF=... python3 -m unittest test_le_smoke (from this directory). Skipped without the ELF or Unicorn."""
import ctypes
import mmap
import os
import struct
import unittest

import mkflash
import layerslot

try:
    import unicorn
    from unicorn import mips_const as mc
except ImportError:  # pragma: no cover
    unicorn = None

ELF = os.environ.get("IP24PROM_LE_ELF")
DUAL = os.environ.get("IP22_DUAL_FLASH")
LAYER = os.environ.get("IP24PROM_LAYER")
RESET = mkflash.RESET_VECTOR
LAYER_VA = 0xa041_1000
MC_PHYS = 0x1fa0_0000
SCC_PHYS = 0x1fbd_9000
WINDOW = 0x2000_0000
REX3_PHYS = 0x1f0f_0000
LITTLE = 1 << 18
VALID = 1 << 13
DEVICES = 0x7c
MIB = 1 << 20

# MC registers at the even word a little-endian CPU uses (the page's offsets less 4).
CPUCTRL0, CPUCTRL1, SYSID, RPSS_DIVIDER, GIO64_ARB = 0x00, 0x08, 0x18, 0x28, 0x80
MEMCFG0, MEMCFG1, CPU_MEMACC, GIO_MEMACC, CPU_ERROR_STAT, GIO_ERROR_STAT = 0xc0, 0xc8, 0xd0, 0xd8, 0xe8, 0xf8
RPSS_CTR, DMA_MEMADR, DMA_SIZE, DMA_GIO_ADRS, DMA_RUN = 0x1000, 0x2000, 0x2010, 0x2028, 0x2048
EEROM = 0x30  # the CPU-config EEPROM's register, four bytes higher for a big-endian CPU


def place(halves):
    """chainload::ip22::place in 4 MiB units: packed from 0 in bank order, a window that would cross the devices moved to 0x80."""
    at, out = 0, []
    for h in halves:
        if h & VALID:
            size = (h >> 8 & 0x1f) + 1
            if at < DEVICES and at + size > DEVICES:
                at = 0x80
            h = h & ~0xff | at
            at += size
        out.append(h)
    return out


def words(halves):
    return halves[0] << 16 | halves[1], halves[2] << 16 | halves[3]


BATTERY_PHYS = 0x1fbe_0000
BATTERY_TABLE = 0x100
SCSI_HOST_ID, MONITOR = 235, 240


def settings(at=None):
    """The Indy's 256-byte settings table (chips, platforms/ip22/prom-environment.md): revision 8 at byte 1, `at` ({offset: byte})
    set, and the checksum at byte 0 (seed 0xa5, each byte from 1 xored in, a rotate left after every odd one)."""
    t = bytearray(256)
    t[1] = 8
    for off, v in (at or {}).items():
        t[off] = v
    c = 0xa5
    for i in range(1, 256):
        c ^= t[i]
        if i & 1:
            c = (c << 1 | c >> 7) & 0xff
    t[0] = c
    return bytes(t)


class Newport:
    """REX3 at the first board's address and the chips behind its display bus, as far as the PROM's bring-up reaches them (the
    newport repository's platforms/newport/prom-bringup.md). `log` keeps the order of every REX3 store ("rex", offset, value), every
    display-bus write ("dcb", slave, crs, bytes) and every MC CPUCTRL0 write ("mc", value). `lanes` is the byte-lane rule of the display
    bus, which the page leaves unknown and the PROM has to find out: "fixed" takes a transfer's first byte from bits 31:24 of the word,
    "numeric" from bits 7:0 (the other bytes follow the same way). The board has board revision `cmap0 >> 4 & 7` and monitor ID
    `cmap1 >> 4`; a frame buffer that keeps only `kept` of a host write is a 12-bit one. An Indigo2's board revision is the board
    register's (display-bus address 10) bits 7:5, `board`."""

    def __init__(self, lanes="fixed", present=True, cmap0=0x02, cmap1=0xa2, bt_rev=0xa0, kept=0x0fff_0fff, board=7):
        self.lanes, self.present, self.cmap0, self.cmap1, self.bt_rev, self.kept = lanes, present, cmap0, cmap1, bt_rev, kept
        self.board = board
        self.log, self.regs, self.mode, self.host, self.xstarti = [], {}, 0, 0, 0
        self.vc2, self.vc2_index, self.vc2_ram = {}, 0, {}
        self.bt_addr, self.bt, self.bt_palette = 0, {}, {}
        self.cmap_addr, self.cmap_palette = 0, {}
        self.xmap, self.xmap_modes, self.cursor_msb = {}, {}, 0
        self.clock_bits = []

    def wire(self, word):
        """The same bytes read the other way round under the "numeric" rule; the word as it stands under "fixed"."""
        return word if self.lanes == "fixed" else int.from_bytes(word.to_bytes(4, "big"), "little")

    def stores(self, kind):
        return [e for e in self.log if e[0] == kind]

    def dcb(self, slave, crs=None):
        """The bytes written to a slave (and CRS) in order."""
        return [e[3] for e in self.log if e[0] == "dcb" and e[1] == slave and (crs is None or e[2] == crs)]

    def read(self, uc, off, size, data):
        assert size == 4, f"REX3 access of {size} bytes"
        if not self.present:
            return 0
        if off == 0x100:
            return 0x043b_2800 if self.xstarti == 0x1234_8765 else 0
        if off == 0xa30:
            return self.wire(self.wire(self.host) & self.kept)
        if off == 0x240:
            return self.wire(self.dcb_value())
        return self.regs.get(off, 0)

    def write(self, uc, off, size, value, data):
        assert size == 4, f"REX3 access of {size} bytes"
        if not self.present:
            return
        self.log.append(("rex", off, value))
        if off == 0x238:
            self.mode = value
        elif off == 0x240:
            self.dcb_write(self.wire(value))
        else:
            self.regs[off & ~0x800] = value
            if off == 0x148:
                self.xstarti = value
            if off == 0xa30:
                self.host = value

    def fields(self):
        return self.mode >> 7 & 0xf, self.mode >> 4 & 7, (4, 1, 2, 3)[self.mode & 3]

    def dcb_write(self, transfer):
        slave, crs, n = self.fields()
        data = transfer.to_bytes(4, "big")[:n]
        if self.mode >> 28 & 1 and n == 2:
            data = data[::-1]
        self.log.append(("dcb", slave, crs, data))
        if slave == 0:
            if n == 3:
                self.vc2[data[0]] = data[1] << 8 | data[2]
            elif crs == 0:
                self.vc2_index = data[0]
            elif crs == 3:
                a = self.vc2[7]
                self.vc2_ram[a] = data[0] << 8 | data[1]
                self.vc2[7] = a + 1
        elif slave == 7:
            if crs == 0:
                self.bt_addr = data[0]
            elif crs == 1:
                self.bt_palette[self.bt_addr] = tuple(data)
                self.bt_addr += 1
            else:
                self.bt[crs, self.bt_addr] = data[0]
        elif slave == 1 and crs == 0:
            self.cmap_addr = data[0] | data[1] << 8
        elif slave == 1 and crs == 2:
            self.cmap_palette[self.cmap_addr] = tuple(data)
            self.cmap_addr += 1
        elif slave in (4, 5, 6):
            if crs == 3:
                self.cursor_msb = data[0]
            elif crs == 5:
                self.xmap_modes[data[0]] = int.from_bytes(data[1:], "big")
            elif crs == 0:
                self.xmap[slave] = data[0]
        elif slave == 11:
            self.clock_bits.append(data[0])

    def dcb_value(self):
        """What a read under the current DCBMODE returns, first byte on top."""
        slave, crs, _ = self.fields()
        if slave == 0 and crs == 1:
            return self.vc2.get(self.vc2_index, 0) << 16
        if slave == 7 and crs == 2:
            return (self.bt_rev if self.bt_addr == 1 else 0) << 24
        if slave in (2, 3) and crs == 6:
            return (self.cmap0 if slave == 2 else self.cmap1) << 24
        if slave == 10 and crs == 0:
            return self.board << 29
        if slave == 2 and crs == 4:
            return 0x18 << 24
        if slave == 5 and crs == 2:
            return 2 << 24
        if slave == 5 and crs == 3:
            return self.cursor_msb << 24
        return 0


CHIP = bytes(range(0x11, 0x18))
LINE, FRAME = (0x1111, 0x2222), (0x3333, 0x4444)


def newport_tables(indigo2=False):
    """A stand-in for the span of the user's PROM image that holds the timing records, made up here: 21 records (three lists of seven;
    an Indigo2 image has 18, lists of six, at its own offsets) of 1280 x 1024 whose refresh rate field says which list and entry they
    are (100 + 10 * list + entry) and whose flags say the list too, each with its own two small tables, clock block and clock-chip
    bytes. Not SGI's data."""
    start, lists, end = (0x7_1370, (0x7_2f80, 0x7_2f98, 0x7_2fb0), 0x7_2fc8) if indigo2 else (0x7_5e40, (0x7_7abc, 0x7_7ad8, 0x7_7af4), 0x7_7b50)
    entries = 6 if indigo2 else 7
    blob = bytearray(b"\xff" * (end - start))

    def put(off, data):
        blob[off - start:off - start + len(data)] = data

    ptr = lambda o: struct.pack(">I", 0x9fc0_0000 + o)
    at = start
    for l, lst in enumerate(lists):
        for e in range(entries):
            clock, chip, frame, line, rec = at, at + 8, at + 16, at + 24, at + 32
            put(clock, struct.pack(">3H", 0x12, 0x05, 1))
            put(chip, CHIP)
            put(frame, struct.pack(">2H", *FRAME))
            put(line, struct.pack(">2H", *LINE))
            put(rec, struct.pack(">IHHHH", 0x20 * (l + 1), 1280, 1024, 100 + 10 * l + e, 100) + ptr(frame) + struct.pack(">H2x", 2)
                + ptr(line) + struct.pack(">H2x", 2) + ptr(clock) + ptr(chip))
            put(lst + 4 * e, ptr(rec))
            at += 32 + 0x24
            at = (at + 7) & ~7
    assert at <= lists[0]
    return bytes(blob)


class Eeprom:
    """A 93CS56 behind a pin register: the Indigo2's settings part on the HPC3 (chips, devices/hpc1/README.md) or the CPU board's on the
    MC (chips, platforms/ip22/reset-byte-order.md section 2). Selected, it takes a start bit, a 2-bit opcode and an 8-bit address on
    rising clock edges: READ answers with a dummy zero and the word, most significant bit first, one bit per following rising edge;
    after EWEN, WRITE takes 16 bits and stores them when deselected. `table` is the 256 bytes it holds (erased, all ones, when None).
    `selects` counts selections, `stores` lists the words written. Ours, not the part."""
    CS, SK, DI, DO = 1 << 1, 1 << 2, 1 << 3, 1 << 4

    def __init__(self, table):
        t = table if table is not None else b"\xff" * 256
        self.words = [t[2 * i] << 8 | t[2 * i + 1] for i in range(128)]
        self.cs = self.sk = self.enabled = False
        self.cmd, self.bits, self.sent, self.word, self.pin, self.selects = None, 0, 0, 0, True, 0
        self.data, self.stores = [], []

    def access(self, v):
        if v is None:
            return self.DO if self.pin else 0
        cs, sk = bool(v & self.CS), bool(v & self.SK)
        if not cs:
            if self.bits == 10 and self.cmd >> 8 == 0b01 and len(self.data) == 16 and self.enabled:
                value = int("".join(map(str, self.data)), 2)
                self.words[self.cmd & 0x7f] = value
                self.stores.append((self.cmd & 0x7f, value))
            self.cmd, self.bits, self.word, self.pin, self.data = None, 0, 0, True, []
        elif not self.cs:
            self.selects += 1
            self.sent = 0
        if cs and sk and not self.sk:
            di = bool(v & self.DI)
            if self.cmd is None and self.bits == 0:
                if di:
                    self.cmd = 0
            elif self.cmd is not None and self.bits < 10:
                self.cmd = self.cmd << 1 | di
                self.bits += 1
                if self.bits == 10:
                    op = self.cmd >> 8
                    if op == 0b10:
                        self.word, self.pin = self.words[self.cmd & 0x7f], False
                    elif op == 0b00:
                        self.enabled = self.cmd >> 6 & 3 == 3
            elif self.cmd is not None and self.cmd >> 8 == 0b01:
                self.data.append(int(di))
            else:
                self.pin = bool(self.word >> (15 - self.sent) & 1)
                self.sent += 1
        self.cs, self.sk = cs, sk
        return 0


class Bank:
    """DRAM as fitted: `subs` sub-banks of `mib` MiB whose address decode wraps at that size, and the SIMMs present (bit i for word i
    of a 16-byte line)."""

    def __init__(self, mib, subs=1, simms=0xf):
        self.wrap, self.subs, self.simms = mib * MIB, subs, simms
        self.size = self.wrap * subs
        self.words = {}
        self.buf = mmap.mmap(-1, self.size)
        self.ptr = ctypes.addressof(ctypes.c_char.from_buffer(self.buf))


class Board:
    """A Unicorn MIPS32 little-endian machine with the stand-in devices; RAM answers only where a valid bank decodes it, and any other
    access is listed in `stray`. `banks` are the fitted banks in order (None for an empty
    one) and `rev` the MC revision. `dma_fails` makes the first DMA clear read as not started, and `freeze_after_dma` makes the MC drop
    MEMCFG writes once a clear has run (a controller whose base field is not writable). A word of an absent SIMM or sub-bank reads what
    the bus last carried."""

    def __init__(self, flash, banks=(Bank(64, 2), Bank(64, 2)), rev=3, dma_fails=False, freeze_after_dma=False, newport=None, indigo2=False, table=None, sysid=None, eeprom=None):
        self.banks = list(banks) + [None] * (4 - len(banks))
        self.rev = rev
        self.dma_fails, self.freeze, self.cleared = dma_fails, freeze_after_dma, False
        self.out = bytearray()
        self.writes = []
        self.dma = []
        self.dma_reads = 0
        self.rpss = 0
        self.bus = 0
        self.stray = []
        self.regs = {CPUCTRL0: 0x2000, MEMCFG0: 0, MEMCFG1: 0}
        self.flash = flash
        self.newport = newport or Newport()
        self.sysid = sysid if sysid is not None else 0x11 if indigo2 else 0x26
        self.indigo2 = self.sysid & 1 != 0
        self.port_config = 0xff
        self.eeprom = Eeprom(eeprom)
        self.cpu_eeprom = Eeprom(None)
        self.table, self.battery_reads = table, []
        self.mu = self.build(native=False)

    def build(self, native):
        """A fresh Unicorn MIPS32 little-endian machine on this board's state. RAM is a callback region that answers where a valid bank
        decodes; `native` backs each valid bank with real memory instead, for a stage that runs from RAM (Unicorn cannot fetch from a callback
        region), and then nothing catches RAM touched early."""
        mu = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS32 | unicorn.UC_MODE_LITTLE_ENDIAN)
        mu.mem_map(0x1fc0_0000, 0x10_0000)
        mu.mem_write(0x1fc0_0000, self.flash)
        mu.mmio_map(MC_PHYS, 0x4000, self.mc_read, None, self.mc_write, None)
        mu.mmio_map(SCC_PHYS, 0x1000, self.scc_read, None, self.scc_write, None)
        # The load from 0x1fbb0000 the stock PROM makes and discards (row 4 of the page); the Indigo2's 93CS56 is the word at 0x1fbb0008.
        mu.mmio_map(0x1fbb_0000, 0x1000, self.hpc3_read, None, self.hpc3_write, None)
        mu.mmio_map(REX3_PHYS, 0x2000, self.newport.read, None, self.newport.write, None)
        mu.mmio_map(BATTERY_PHYS, 0x1000, self.battery_read, None, lambda *a: None, None)
        mu.mmio_map(WINDOW, 0x2000_0000, self.win_read, None, self.win_write, None)
        if native:
            for i, bank in enumerate(self.banks):
                s = self.span(i)
                if bank and s:
                    mu.mem_map_ptr(s[0], min(s[1], bank.size), unicorn.UC_PROT_ALL, bank.ptr)
        else:
            mu.mmio_map(0, 0x1f00_0000, self.ram_read, None, self.ram_write, None)
        return mu

    def to_native(self):
        """Carries on in a machine with real RAM, from where the run stopped: the stage the PROM entered sets its own state."""
        pc, a0 = self.pc, self.mu.reg_read(mc.UC_MIPS_REG_4)
        self.mu = self.build(native=True)
        self.mu.reg_write(mc.UC_MIPS_REG_4, a0)
        return pc

    def mc_read(self, uc, off, size, data):
        if off in (EEROM, EEROM + 4):
            return self.cpu_eeprom.access(None)
        if off == CPUCTRL0 + 4:  # the big-endian view
            off = CPUCTRL0
        if off == SYSID:
            return self.rev
        if off == RPSS_CTR:
            self.rpss += 100
            return self.rpss
        if off == DMA_RUN:
            self.dma_reads += 1
            if self.dma_reads == 1:
                return 0 if (self.dma_fails and len(self.dma) == 1) else 0x40
            return 0
        return self.regs.get(off, 0)

    def mc_write(self, uc, off, size, value, data):
        if off in (EEROM, EEROM + 4):
            assert size == 4, f"EEROM register access of {size} bytes"
            self.cpu_eeprom.access(value)
            return
        if off == CPUCTRL0 + 4:
            off = CPUCTRL0
        self.writes.append((off, value))
        if off == CPUCTRL0 and value & 1 << 16:  # WR_ST: the CPU restarts
            uc.emu_stop()
        if off == CPUCTRL0:
            self.newport.log.append(("mc", value))
        if off in (MEMCFG0, MEMCFG1) and self.freeze and self.cleared:
            return
        self.regs[off] = value
        if off == DMA_GIO_ADRS:
            self.dma_fill(self.regs[DMA_MEMADR], (self.regs[DMA_SIZE] >> 16) * 0x8000)

    def half(self, i):
        w = self.regs.get(MEMCFG0 if i < 2 else MEMCFG1, 0)
        return w >> 16 if i % 2 == 0 else w & 0xffff

    def span(self, i):
        """(first byte, bytes) a valid bank decodes, in the revision's units of 4 or 16 MiB."""
        h = self.half(i)
        if not h & VALID:
            return None
        shift = 22 if self.rev < 5 else 24
        return (h & 0xff) << shift, ((h >> 8 & 0x1f) + 1) << shift

    def dma_fill(self, at, nbytes):
        self.dma.append((at, nbytes))
        self.dma_reads = 0
        if self.dma_fails and len(self.dma) == 1:
            return
        self.cleared = True
        for i, bank in enumerate(self.banks):
            s = self.span(i)
            if bank and s:
                lo, hi = max(at, s[0]), min(at + nbytes, s[0] + min(s[1], bank.size))
                if lo < hi:
                    ctypes.memset(bank.ptr + lo - s[0], 0, hi - lo)
            if bank:
                bank.words.clear()

    def ram(self, phys, size):
        """(bank, offset) a RAM access reaches, as a valid bank decodes it; anything else is stray."""
        for i, bank in enumerate(self.banks):
            s = self.span(i)
            if bank and s and s[0] <= phys and phys + size <= s[0] + min(s[1], bank.size):
                return bank, phys - s[0]
        self.stray.append(phys)
        return None, 0

    def ram_read(self, uc, off, size, data):
        bank, at = self.ram(off, size)
        return int.from_bytes(bank.buf[at:at + size], "little") if bank else 0

    def ram_write(self, uc, off, size, value, data):
        bank, at = self.ram(off, size)
        if bank:
            bank.buf[at:at + size] = value.to_bytes(size, "little")

    def decode(self, phys):
        """(bank, sub-bank, index in the sub-bank) the bank window address reaches, or None for nothing fitted there."""
        for i, bank in enumerate(self.banks):
            s = self.span(i)
            if not s or not s[0] <= phys < s[0] + s[1]:
                continue
            rel = phys - s[0]
            sub = 0
            if self.half(i) & 0x4000 and rel >= s[1] // 2:
                sub, rel = 1, rel - s[1] // 2
            if bank is None or sub >= bank.subs:
                return None
            return i, sub, rel % bank.wrap
        return None

    def win_read(self, uc, off, size, data):
        assert size == 4, f"window access of {size} bytes"
        d = self.decode(WINDOW + off)
        if d and self.banks[d[0]].simms >> (d[2] >> 2 & 3) & 1:
            self.bus = self.banks[d[0]].words.get(d[1:], 0xa5a5a5a5)
        return self.bus

    def win_write(self, uc, off, size, value, data):
        assert size == 4, f"window access of {size} bytes"
        self.bus = value
        d = self.decode(WINDOW + off)
        if d and self.banks[d[0]].simms >> (d[2] >> 2 & 3) & 1:
            self.banks[d[0]].words[d[1:]] = value

    def battery_read(self, uc, off, size, data):
        """The DS1386's battery RAM: one byte of the table in the low byte of each 32-bit word from 0x1fbe0100, words only."""
        assert size == 4, f"battery RAM access of {size} bytes"
        i = (off - BATTERY_TABLE) // 4
        self.battery_reads.append(i)
        return self.table[i] if self.table and 0 <= i < 256 else 0

    def hpc3_read(self, uc, off, size, data):
        return self.eeprom.access(None) if off == 8 else 0

    def hpc3_write(self, uc, off, size, value, data):
        if off == 8:
            assert size == 4, f"EEPROM register access of {size} bytes"
            self.eeprom.access(value)

    def scc_read(self, uc, off, size, data):
        return 4 if off in (0x830, 0x833) else self.sysid if off == 0x858 else self.port_config if off == 0x1c else 0

    def scc_write(self, uc, off, size, value, data):
        if off in (0x834, 0x837):
            self.out.append(value & 0xff)
        elif off == 0x1c:
            assert size == 1, f"PORT_CONFIG access of {size} bytes"
            self.port_config = value & 0xff
            self.newport.log.append(("pcon", value & 0xff))

    def read(self, phys, n):
        bank, at = self.ram(phys, n)
        return bytes(bank.buf[at:at + n])

    def write(self, phys, data):
        bank, at = self.ram(phys, len(data))
        bank.buf[at:at + len(data)] = data

    def u32(self, phys, n=1):
        return struct.unpack(f"<{n}I", self.read(phys, 4 * n))

    def run(self, until=0, count=50_000_000):
        self.mu.emu_start(RESET, until, count=count)
        assert not self.stray, f"RAM touched where no bank decodes it: {[hex(a) for a in self.stray[:8]]}"

    @property
    def text(self):
        return bytes(self.out)

    @property
    def pc(self):
        return self.mu.reg_read(mc.UC_MIPS_REG_PC)


@unittest.skipUnless(unicorn and ELF, "needs unicorn and IP24PROM_LE_ELF")
class Smoke(unittest.TestCase):
    layer = bytes((i * 7 + 3) & 0xff for i in range(70_000))

    def image(self, tables=None):
        at = mkflash.TABLES_IP22[0] if tables is not None and len(tables) == mkflash.TABLES_IP22[1] - mkflash.TABLES_IP22[0] else mkflash.TABLES[0]
        with open(ELF, "rb") as f:
            return mkflash.image(f.read(), self.layer, tables, at)

    @staticmethod
    def range(rec, i):
        """(kind, first page, pages) of the record's i-th range, with no registers before it."""
        return (rec[28 + 12 * i], *struct.unpack(">II", rec[32 + 12 * i:40 + 12 * i]))

    def boot(self, tables=None, **kw):
        b = Board(self.image(tables), **kw)
        b.run(LAYER_VA)
        self.assertEqual(b.pc, LAYER_VA, b.text)
        return b

    def halted(self, **kw):
        """A boot that ends on the console with the machine halted, not in the layer."""
        b = Board(self.image(), **kw)
        b.run(0, count=3_000_000)
        self.assertNotEqual(b.pc, LAYER_VA)
        return b

    def test_one_fitted_bank_is_brought_up_placed_at_zero_and_the_layer_entered(self):
        b = self.boot(banks=[Bank(16)])
        self.assertEqual(b.mu.reg_read(mc.UC_MIPS_REG_4), 0xa041_0000)
        self.assertEqual(b.regs[MEMCFG0], 0x2300_0000, "16 MiB (size code 3) at physical 0")
        self.assertEqual(b.dma, [(0x0800_0000, 16 * MIB)])
        self.assertTrue(b.regs[CPUCTRL0] & LITTLE, "the MC is in its little-endian view before the console is used")
        self.assertEqual(b.regs[CPUCTRL0] & 0xf, 2, "no 4 or 8 MiB bank: four-line refresh bursts")
        self.assertEqual(b.read(0x41_1000, len(self.layer)), self.layer)
        rec = b.read(0x41_0000, 0x100)
        self.assertEqual(rec[:6], b"NTCL\x01\x16")
        self.assertEqual((rec[6], rec[7]), (0, 1))
        entry, stack, at, length, total = struct.unpack(">5I", rec[8:28])
        self.assertEqual((entry, stack, at, length, total), (0xa041_1000, 0xa006_0000, 0x41_1000, len(self.layer), sum(self.layer)))
        self.assertEqual(self.range(rec, 0), (7, 0, 0x1000))
        self.assertEqual(sum(rec[:42]) & 0xff, 0)
        self.assertIn(b"handing over", b.text)

    def test_the_registers_are_written_in_the_pages_order_with_its_values(self):
        b = self.boot(banks=[Bank(16)])
        # The first CPUCTRL0 write is the reset path's own LITTLE set; the page's sequence follows it.
        order = [(o, v) for o, v in b.writes[1:] if o not in (MEMCFG0, MEMCFG1)][:8]
        self.assertEqual([o for o, _ in order], [CPU_ERROR_STAT, GIO_ERROR_STAT, CPUCTRL0, CPUCTRL1, GIO64_ARB, CPU_MEMACC, GIO_MEMACC, RPSS_DIVIDER])
        # CPUCTRL0 is the page's 0x3c002014 with the line size in bits 24:20 (16, 32, 64 or 128 byte lines: 6, 8, 12, 20) and LITTLE.
        self.assertIn((order[2][1] >> 20) & 0x1f, (6, 8, 12, 20))
        self.assertEqual(order[2][1] & ~(0x1f << 20), 0x3c04_2014 & ~(0x1f << 20))
        self.assertEqual([v for _, v in order[:2]], [0, 0])
        self.assertEqual([v for _, v in order[3:]], [0x16, 0x401, 0x1145_3433, 0x0003_4322, 0x0104])
        self.assertGreaterEqual(b.rpss, 700, "the 625-tick wait read RPSS until it had advanced")

    def test_the_pages_16_and_32_mib_banks_size_to_memcfg0_23286720_and_are_then_moved_to_zero(self):
        b = self.boot(banks=[Bank(16), Bank(16, 2)])
        self.assertEqual([v for o, v in b.writes if o == MEMCFG0 and v == 0x2328_6720], [0x2328_6720])
        self.assertEqual(b.dma, [(0x0800_0000, 48 * MIB)])
        self.assertEqual((b.regs[MEMCFG0], b.regs[MEMCFG1]), words(place([0x2328, 0x6720, 0, 0])))
        self.assertEqual((b.regs[MEMCFG0], b.regs[MEMCFG1]), (0x2300_6704, 0))
        rec = b.read(0x41_0000, 0x100)
        self.assertEqual((rec[6], rec[7]), (0, 2))
        self.assertEqual(self.range(rec, 0), (7, 0, 0x1000))
        self.assertEqual(self.range(rec, 1), (7, 0x1000, 0x2000))

    def test_two_128_mib_banks_take_the_low_window_and_move_to_zero(self):
        b = self.boot(banks=[Bank(64, 2), Bank(64, 2)])
        self.assertEqual(b.dma, [(0x0800_0000, 256 * MIB)])
        self.assertEqual(b.regs[MEMCFG0], 0x7f00_7f20, "bank 0 is at 0 and bank 1 follows its 128 MiB")

    def test_a_bank_that_would_cross_the_devices_goes_to_the_second_run(self):
        b = self.boot(banks=[Bank(64, 2), Bank(64, 2), Bank(64, 2), Bank(64, 2)])
        self.assertEqual(b.dma, [(0x0800_0000, 256 * MIB), (0x2000_0000, 256 * MIB)])
        want = place([0x7f20, 0x7f40, 0x7f80, 0x7fa0])
        self.assertEqual((b.regs[MEMCFG0], b.regs[MEMCFG1]), words(want))
        self.assertEqual(want[3] & 0xff, 0x80)
        rec = b.read(0x41_0000, 0x100)
        self.assertEqual(rec[7], 4)
        self.assertEqual(self.range(rec, 3), (7, 0x2000_0000 >> 12, 0x8000))

    def test_an_8_mib_bank_keeps_the_eight_line_refresh_burst(self):
        b = self.boot(banks=[None, Bank(4, 2)])
        self.assertEqual(b.regs[CPUCTRL0] & 0xf, 4)
        self.assertEqual(b.regs[MEMCFG0], 0x0000_6100)

    def test_a_high_window_bank_on_revision_5_is_sized_in_16_mib_units_and_cleared_then_refused_by_the_hand_over(self):
        b = self.halted(banks=[Bank(256), Bank(64)], rev=5)
        self.assertEqual([v for o, v in b.writes if o == MEMCFG0 and v == 0x2f20_2308], [0x2f20_2308])
        self.assertEqual(b.dma, [(0x0800_0000, 64 * MIB), (0x2000_0000, 256 * MIB)])
        self.assertEqual(b.regs[CPUCTRL0] & 0xf, 2)
        self.assertIn(b"revision 5 or later", b.text)

    def test_revision_5_with_no_bank_under_256_mib_is_refused(self):
        b = self.halted(banks=[Bank(256)], rev=5)
        self.assertIn(b"less than or equal to 128M", b.text)
        self.assertEqual(b.dma, [])

    def test_no_fitted_bank_is_refused_with_nothing_cleared(self):
        b = self.halted(banks=[])
        self.assertIn(b"no usable memory found", b.text)
        self.assertEqual((b.regs[MEMCFG0], b.regs[MEMCFG1]), (0, 0))
        self.assertEqual(b.dma, [])

    def test_a_bank_missing_one_simm_is_reported_and_dropped(self):
        b = self.halted(banks=[Bank(16, simms=0xb)])
        self.assertIn(b"lanes failed, bank 00000000 flags 00002000", b.text)
        self.assertIn(b"no usable memory found", b.text)

    def test_a_dma_clear_that_does_not_start_runs_the_probe_again(self):
        b = self.boot(banks=[Bank(16)], dma_fails=True)
        self.assertIn(b"VDMA Clear failed to start", b.text)
        self.assertEqual(len(b.dma), 2)
        self.assertEqual(b.regs[MEMCFG0], 0x2300_0000)

    def test_a_controller_that_keeps_the_old_bases_is_refused(self):
        b = self.halted(banks=[Bank(16), Bank(16)], freeze_after_dma=True)
        self.assertIn(b"kept its bank bases", b.text)

    def test_a_flash_with_no_layer_stays_in_the_prom_and_says_so(self):
        flash = bytearray(self.image())
        flash[mkflash.TABLE_FLASH:mkflash.TABLE_FLASH + layerslot.TABLE_BYTES] = b"\xff" * layerslot.TABLE_BYTES
        b = Board(bytes(flash))
        b.run(0, count=3_000_000)
        self.assertIn(b"no ARC layer", b.text)
        self.assertEqual(b.read(0x41_1000, 16), bytes(16))

    def test_a_layer_damaged_in_flash_is_not_entered(self):
        flash = bytearray(self.image())
        flash[mkflash.BLOB_FLASH + layerslot.SLOT_PAGE + 100] ^= 1
        b = Board(bytes(flash))
        b.run(LAYER_VA, count=3_000_000)
        self.assertNotEqual(b.pc, LAYER_VA)
        self.assertIn(b"does not match its record", b.text)

    def test_a_first_entry_sets_the_marker_and_clears_the_seed_and_express_pages(self):
        b = self.boot()
        self.assertEqual(b.u32(0x6_0000, 9), (0x1e11_f00d, 0, 0, 0, 0, 0, 0, 0, 0))
        self.assertEqual(b.read(0x6_2000, 0x1c00), bytes(0x1c00))
        self.assertEqual(b.u32(0x6_4000, 5), (0,) * 5)

    def test_the_scsi_host_id_comes_from_the_settings_table(self):
        b = self.boot(table=settings({SCSI_HOST_ID: ord("5")}))
        self.assertEqual(b.u32(0x6_0000, 9)[8], 5)

    def test_a_table_that_fails_its_checksum_reads_as_the_defaults(self):
        t = bytearray(settings({SCSI_HOST_ID: ord("5")}))
        t[0] ^= 1
        b = self.boot(table=bytes(t))
        self.assertEqual(b.u32(0x6_0000, 9)[8], 0)

    def test_a_table_of_another_layout_revision_reads_as_the_defaults(self):
        t = bytearray(settings({SCSI_HOST_ID: ord("5")}))
        t[1] = 9
        b = self.boot(table=bytes(t))
        self.assertEqual(b.u32(0x6_0000, 9)[8], 0)

    def test_an_indigo2s_settings_come_from_its_93cs56_and_not_the_indys_battery_ram(self):
        b = self.boot(newport_tables(True), table=settings({SCSI_HOST_ID: ord("7")}), eeprom=settings({SCSI_HOST_ID: ord("5")}), indigo2=True)
        self.assertEqual(b.battery_reads, [])
        self.assertEqual(b.eeprom.selects, 256, "all 128 words, for the video set-up and again for the hand-over page")
        self.assertEqual(b.u32(0x6_0000, 9)[8], 5)
        self.assertIn(b"93CS56 settings table valid", b.text)

    def test_an_indy_never_touches_the_eeprom_register(self):
        b = self.boot(newport_tables(), table=settings({SCSI_HOST_ID: ord("5")}), eeprom=settings({SCSI_HOST_ID: ord("7")}))
        self.assertEqual(b.eeprom.selects, 0)
        self.assertEqual(b.u32(0x6_0000, 9)[8], 5)
        self.assertIn(b"battery RAM settings table valid", b.text)

    def test_an_erased_or_damaged_93cs56_reads_as_the_defaults_and_says_so(self):
        bad = bytearray(settings({SCSI_HOST_ID: ord("5")}))
        bad[0] ^= 1
        for eeprom in (None, bytes(bad)):
            with self.subTest(erased=eeprom is None):
                b = self.boot(newport_tables(True), eeprom=eeprom, indigo2=True)
                self.assertEqual(b.u32(0x6_0000, 9)[8], 0)
                self.assertIn(b"93CS56 settings table invalid, defaults used", b.text)

    def marked(self, **kw):
        """A booted machine with the layer's pages filled in, as the layer leaves them before it restarts the CPU."""
        b = self.boot(**kw)
        b.write(0x6_0000, struct.pack("<9I", 0x1e11_f00d, 0xa002_0000, 0, 0, 0, 0xa006_0000, 0x2000_0000, 0, 7))
        b.write(0x6_1000, b"NV-BLOCK")
        b.write(0x6_2000, b"A=1\n")
        b.dma.clear()
        return b

    def test_a_restart_keeps_ram_when_the_banks_and_the_layers_marker_survive(self):
        b = self.marked()
        banks = (b.regs[MEMCFG0], b.regs[MEMCFG1])
        b.run(LAYER_VA)
        self.assertEqual(b.dma, [], "no probe, no address test, no clear")
        self.assertEqual((b.regs[MEMCFG0], b.regs[MEMCFG1]), banks)
        self.assertEqual(b.u32(0x6_0000, 9)[8], 7, "the layer's own hand-off block stays")
        self.assertEqual(b.read(0x6_1000, 8), b"NV-BLOCK")
        self.assertEqual(b.read(0x6_2000, 4), b"A=1\n")
        self.assertTrue(b.regs[CPUCTRL0] & LITTLE)
        self.assertEqual(b.regs[CPUCTRL0] & 0xf, 2, "the refresh burst is set again as after a probe")
        self.assertEqual(b.read(0x41_1000, len(self.layer)), self.layer, "the layer is staged again")

    def test_a_restart_with_banks_but_no_marker_brings_the_memory_up_again(self):
        b = self.marked()
        b.write(0x6_0000, bytes(4))
        b.run(LAYER_VA)
        self.assertEqual(len(b.dma), 1)
        self.assertEqual(b.read(0x6_1000, 8), bytes(8))

    def test_a_start_with_empty_banks_clears_ram_even_with_the_marker_in_it(self):
        b = self.marked()
        b.regs[MEMCFG0] = b.regs[MEMCFG1] = 0
        b.run(LAYER_VA)
        self.assertEqual(len(b.dma), 1, "the whole memory bring-up runs again")
        self.assertEqual(b.u32(0x6_0000, 9)[8], 0, "the host id is read again: the table has none")
        self.assertEqual(b.read(0x6_1000, 8), bytes(8))
        self.assertEqual(b.read(0x6_2000, 4), bytes(4))

    # Newport: the stock PROM's video bring-up (the page's steps), against the stand-in above.
    @staticmethod
    def vc2_writes(n):
        return [(d[0], d[1] << 8 | d[2]) for d in n.dcb(0) if len(d) == 3]

    def up(self, **kw):
        """A boot with the made-up tables; `kw` are the Newport's. Board revision 3 (24 planes, a clock chip) unless given."""
        n = Newport(**{"cmap0": 0x32, **kw})
        return self.boot(newport_tables(), newport=n), n

    def big_start(self, word0, prid=0x0450):
        """A board whose CPU left reset big-endian with `word0` in the CPU-config EEPROM, run until it restarts or gives up. Unicorn
        stays little-endian: the code on this path reads and writes whole words, and Count, PRId and Config are answered by hooks."""
        flash = self.image()
        b = Board(flash)
        b.cpu_eeprom.words[0] = word0
        count = [0]

        def tick():
            count[0] += 150
            return count[0]

        for reg, value in [(9, tick), (15, lambda: prid), (16, lambda: 0x0002_8483)]:
            def answer(uc, address, size, rt, value=value):
                uc.reg_write(mc.UC_MIPS_REG_0 + rt, value())

            for off in range(0, mkflash.TABLE_FLASH, 4):
                word, = struct.unpack_from("<I", flash, off)
                if word & 0xffe0ffff == 0x4000_0000 | reg << 11:
                    at = 0xbfc0_0000 + off + 4
                    b.mu.hook_add(unicorn.UC_HOOK_CODE, answer, begin=at, end=at, user_data=word >> 16 & 31)
        b.run(count=2_000_000)
        return b

    def test_a_big_endian_start_makes_the_cpu_eeprom_little_endian_and_restarts(self):
        for word0 in (0x7fff, 0xffff):  # big-endian, and erased (the two bits disagree)
            b = self.big_start(word0)
            self.assertEqual(b.cpu_eeprom.stores, [(0, 0xfbff)], b.text)
            self.assertFalse(b.cpu_eeprom.enabled, "writing is disabled again")
            # one store: the value read, with WR_ST and LITTLE added
            self.assertEqual([v for off, v in b.writes if off == CPUCTRL0], [0x2000 | 1 << 16 | 1 << 18])
            self.assertIn(b"restarting little-endian", b.text)

    def test_a_restart_that_kept_the_old_byte_order_halts_without_writing(self):
        b = self.big_start(0xfbff)
        self.assertEqual((b.cpu_eeprom.stores, b.writes), ([], []))
        self.assertIn(b"did not reload", b.text)

    def test_a_cpu_that_keeps_its_byte_order_elsewhere_halts_without_writing(self):
        b = self.big_start(0x7fff, prid=0x2321)
        self.assertEqual((b.cpu_eeprom.selects, b.writes), (0, []))
        self.assertIn(b"R4000 or R4400", b.text)

    def test_our_own_timing_table_brings_the_board_up(self):
        b = self.boot(mkflash.own_tables(), newport=Newport(cmap0=0x32))
        self.assertIn(b"1280 x 1024 at 60 Hz, 24 planes", b.text)

    def test_the_graphics_reset_is_pulsed_before_the_board_is_touched(self):
        b, n = self.up()
        pulse = [i for i, e in enumerate(n.log) if e[0] == "mc"][-2:]
        low, high = (n.log[i][1] for i in pulse)
        self.assertEqual((low & 0x400, high & 0x400, low | 0x400), (0, 0x400, high), "bit 10 cleared, then set again")
        self.assertLess(pulse[1], next(i for i, e in enumerate(n.log) if e[0] == "rex"))
        self.assertEqual(n.stores("rex")[0][1:], (0x1330, 0x0002_0000), "the presence probe starts with CONFIG")

    def test_the_sequence_runs_in_the_pages_order_whichever_byte_lanes_the_board_takes(self):
        for lanes in ("fixed", "numeric"):
            with self.subTest(lanes=lanes):
                b, n = self.up(lanes=lanes)
                v = self.vc2_writes(n)
                self.assertEqual(v[:3], [(0x1f, 1), (0x10, 0), (0x1f, 0)], "out of soft reset, then held while the clock is set")
                self.assertEqual(v[-1], (0x10, 0x9f), "display on last of the VC2 writes")
                at = lambda f: next(i for i, e in enumerate(n.log) if f(e))
                order = [
                    at(lambda e: e[0] == "rex" and e[1] == 0x1330),
                    at(lambda e: e[:3] == ("dcb", 0, 0) and e[3] == b"\x1f\x00\x01"),
                    at(lambda e: e[:3] == ("dcb", 0, 0) and e[3] == b"\x1f\x00\x00"),
                    at(lambda e: e[:3] == ("dcb", 0, 3)),
                    at(lambda e: e[:3] == ("dcb", 5, 0)),
                    at(lambda e: e[:3] == ("dcb", 1, 2)),
                    at(lambda e: e[:3] == ("dcb", 0, 0) and e[3] == b"\x10\x00\x9f"),
                    at(lambda e: e[:3] == ("rex", 0x004, 0x326)),
                    at(lambda e: e[0] == "rex" and e[1] == 0x954),
                ]
                self.assertEqual(order, sorted(set(order)), "clock, VC2 tables, XMAP9, colour map, display on, then the plane clears")
                self.assertIn(b"Newport: monitor ID 10, 1280 x 1024 at 112 Hz, 24 planes", b.text)
                self.assertEqual([n.vc2_ram[a] for a in (0, 1, 0x400, 0x401)], [*LINE, *FRAME])
                self.assertEqual({n.vc2_ram[0x600 + i] for i in range(1024)}, {0x1000})
                self.assertEqual([n.vc2_ram[a] for a in (0x600 + 1024, 0x1000, 0x1001)], [0xffff, 0x0000, 0xffe0])
                self.assertEqual((n.vc2[5], n.vc2[6]), (0x600, (2 * 4 + 1280) << 5), "list B's flags give a lead of 4")
                self.assertEqual(n.xmap, {5: 0x01, 6: 0x03})
                self.assertEqual(n.cursor_msb, 0xe7)
                self.assertEqual(sorted(n.xmap_modes), list(range(32)))
                self.assertEqual([n.cmap_palette[0x1d00 + i] for i in (0, 5, 0x2ff)], [(0, 0, 0), (5, 5, 5), (0xff, 0xff, 0xff)])
                self.assertEqual([n.cmap_palette[0x1ce0 + i] for i in range(3)], [(0, 0, 0), (0xff, 0, 0), (0xff, 0xff, 0xff)])
                self.assertEqual([n.bt_palette[i] for i in (0, 77, 255)], [(0, 0, 0), (77, 77, 77), (255, 255, 255)])
                self.assertEqual(n.regs[0x1324], 0x1000_1000 + (4 << 16), "XYWIN as the draw state leaves it")

    def test_the_timing_list_and_entry_follow_the_board_revision_and_the_monitor_id(self):
        # Board revision 0 and Bt445 revision 10 give list A; ID 6 is its entry 0, ID 10 its entry 2, ID 9 its entry 3.
        for cmap1, tag in ((0x62, 100), (0xa2, 102), (0x92, 103)):
            with self.subTest(cmap1=hex(cmap1)):
                b, n = self.up(cmap0=0x02, cmap1=cmap1)
                self.assertIn(f"at {tag} Hz".encode(), b.text)
        b, n = self.up(cmap0=0x42, bt_rev=0xb0)
        self.assertIn(b"at 122 Hz", b.text, "board revision 4 and Bt445 revision 11 give list C")

    def test_the_monitor_variable_picks_the_entry_for_an_id_in_the_default_group(self):
        # Board revision 0 and Bt445 revision 10 give list A; ID 0 is in the default group: entry 1, or 2 for h, or 3 for S on this board.
        for monitor, tag in ((None, 101), (b"h", 102), (b"H", 102), (b"S", 103), (b"x", 101)):
            with self.subTest(monitor=monitor):
                table = settings({MONITOR: monitor[0]} if monitor else {})
                n = Newport(cmap0=0x02, cmap1=0x02)
                b = self.boot(newport_tables(), newport=n, table=table)
                self.assertIn(f"at {tag} Hz".encode(), b.text)

    def test_the_monitor_variable_of_a_table_that_fails_its_checksum_is_ignored(self):
        t = bytearray(settings({MONITOR: ord("h")}))
        t[0] ^= 1
        b = self.boot(newport_tables(), newport=Newport(cmap0=0x02, cmap1=0x02), table=bytes(t))
        self.assertIn(b"at 101 Hz", b.text)

    def test_a_board_without_a_depth_bit_is_probed_for_12_bit_pixels(self):
        b, n = self.up(cmap0=0x02)
        self.assertIn(b"24 planes", b.text)
        self.assertEqual(n.xmap, {5: 0x01, 6: 0x03})
        b, n = self.up(cmap0=0x02, kept=0x00ff_00ff)
        self.assertIn(b"8 planes", b.text)
        self.assertEqual(n.xmap, {5: 0x05, 6: 0x07})

    def test_the_clock_chip_is_sent_its_bytes_a_bit_at_a_time_on_a_board_that_has_one(self):
        b, n = self.up(cmap0=0x32)
        bits = [CHIP[i // 8] >> (i % 8) & 1 | (2 if i == 55 else 0) for i in range(56)]
        self.assertEqual(n.clock_bits, bits)
        b, n = self.up(cmap0=0x02)
        self.assertEqual(n.clock_bits, [], "board revision 0 has none")

    def test_no_timing_tables_in_the_flash_leave_the_board_unprogrammed_and_say_so(self):
        b = self.boot(newport=(n := Newport()))
        self.assertIn(b"no timing tables in the flash", b.text)
        self.assertEqual((n.vc2, n.xmap, n.cmap_palette), ({}, {}, {}))
        self.assertIn(b"handing over", b.text)

    def test_a_board_that_does_not_answer_is_left_alone(self):
        b = self.boot(newport_tables(), newport=(n := Newport(present=False)))
        self.assertIn(b"no REX3 at the first board", b.text)
        self.assertEqual({e[0] for e in n.log}, {"mc"}, "only the MC's reset pulse is on record")

    # An Indigo2: the same bring-up with the slot reset, the board register and its own tables.
    def indigo2(self, sysid=0x11, **kw):
        n = Newport(**{"cmap0": 0x32, **kw})
        return self.boot(newport_tables(True), newport=n, sysid=sysid), n

    def test_an_indigo2_arbitrates_with_the_word_its_board_revision_selects_and_then_the_main_routines(self):
        # System ID bits 4:1 are the board revision: the reset path gives 0x6521 at 0 and 0xc621 above; the main routine 0x6521 below 2.
        for sysid, first, then in ((0x01, 0x6521, 0x6521), (0x03, 0xc621, 0x6521), (0x05, 0xc621, 0xc621), (0x11, 0xc621, 0xc621)):
            with self.subTest(sysid=hex(sysid)):
                b, _ = self.indigo2(sysid)
                arb = [v for o, v in b.writes if o == GIO64_ARB]
                self.assertEqual(arb[:2], [first, then])
        b = self.boot(newport_tables())
        self.assertEqual([v for o, v in b.writes if o == GIO64_ARB][0], 0x401)

    def test_an_indigo2_pulses_the_slot_reset_and_clears_the_retrace_latch_in_the_stock_orders(self):
        b, n = self.indigo2()
        pcon = [i for i, e in enumerate(n.log) if e[0] == "pcon"]
        self.assertEqual([n.log[i][1] for i in pcon], [0xfd, 0xff, 0xe7, 0xff, 0xfd, 0xff], "slot reset, retrace latch, slot reset")
        first_rex = next(i for i, e in enumerate(n.log) if e[0] == "rex")
        self.assertTrue(all(i < first_rex for i in pcon[:4]), "the board is not probed before both pulses")
        board = next(i for i, e in enumerate(n.log) if e[:3] == ("dcb", 10, 0))
        self.assertTrue(first_rex < pcon[4] < pcon[5] < board, "the second slot reset precedes the board register")

    def test_a_system_id_that_asks_for_the_discrete_interrupt_controller_skips_the_latch_clear(self):
        b, n = self.indigo2(0x21)
        self.assertEqual([e[1] for e in n.log if e[0] == "pcon"], [0xfd, 0xff, 0xfd, 0xff])

    def test_an_indy_leaves_port_config_alone(self):
        b, n = self.up()
        self.assertEqual([e for e in n.log if e[0] == "pcon"], [])
        self.assertEqual(n.dcb(10), [])
        self.assertEqual(n.stores("rex")[0][1:], (0x1330, 0x0002_0000))

    def test_an_indigo2_loads_rex3_config_with_the_pages_shadow_and_reads_then_sets_the_board_register(self):
        b, n = self.indigo2()
        self.assertEqual(n.stores("rex")[0][1:], (0x1330, 0x0002_c004))
        self.assertEqual(n.dcb(10), [b"\x04", b"\x07"], "4, a wait, then 7")

    def test_an_indigo2s_board_revision_comes_from_its_board_register_and_picks_the_list(self):
        # Raw 7 is revision 1 and 0 is revision 2 (both list A); 3 is list B; 4 with a Bt445 of revision 11 is list C.
        for raw, bt, tag in ((7, 0xa0, 102), (0, 0xa0, 102), (3, 0xa0, 112), (4, 0xb0, 122)):
            with self.subTest(board=raw):
                b, n = self.indigo2(board=raw, bt_rev=bt, cmap1=0x02)
                self.assertIn(f"at {tag} Hz".encode(), b.text)

    def test_an_indigo2_defaults_to_1280_by_1024_at_60_hz_whatever_the_monitor_variable_says(self):
        for monitor in (None, ord("h"), ord("S")):
            with self.subTest(monitor=monitor):
                n = Newport(cmap0=0x32, cmap1=0x02)
                table = settings({MONITOR: monitor} if monitor else {})
                b = self.boot(newport_tables(True), newport=n, sysid=0x11, eeprom=table)
                self.assertIn(b"1280 x 1024 at 102 Hz, 24 planes", b.text)

    def test_an_indigo2_clock_word_carries_bit_7_only_for_board_register_value_7(self):
        for raw, want in ((7, 0x85), (0, 0x05)):
            with self.subTest(board=raw):
                b, n = self.indigo2(board=raw)
                self.assertEqual(n.dcb(7, 6)[0], bytes([want]), "the first Bt445 setup write")

    def test_an_indigo2_hands_over_under_its_own_name(self):
        b, n = self.indigo2()
        self.assertIn(b"shoji PROM (Indigo2, little-endian): handing over to the ARC layer", b.text)
        b = self.boot()
        self.assertIn(b"shoji PROM (Indy, little-endian): handing over to the ARC layer", b.text)

    def test_a_byte_lane_rule_that_neither_reading_confirms_is_not_guessed(self):
        class Stuck(Newport):
            def dcb_value(self):
                return 0x5a5a_5a5a

        b = self.boot(newport_tables(), newport=(n := Stuck()))
        self.assertIn(b"byte lanes are not known", b.text)
        self.assertEqual(n.vc2, {})



@unittest.skipUnless(unicorn and ELF and LAYER, "needs unicorn, IP24PROM_LE_ELF and IP24PROM_LAYER (devarc's ip22chain layer-ip22.bin)")
class WithTheLayer(unittest.TestCase):
    def test_the_real_layer_reads_the_proms_record_and_its_ram(self):
        """The layer's own parse of the record the PROM wrote: board, layer length and the RAM from physical 0 of the two banks."""
        with open(ELF, "rb") as f, open(LAYER, "rb") as g:
            layer = g.read()
            flash = mkflash.image(f.read(), layer)
        b = Board(flash)

        def stop(uc, access, address, size, value, data):
            if b"from its banks" in b.text:
                uc.emu_stop()

        b.run(LAYER_VA)
        b.to_native()
        b.mu.hook_add(unicorn.UC_HOOK_MEM_WRITE, stop, begin=SCC_PHYS + 0x834, end=SCC_PHYS + 0x834)
        b.mu.emu_start(LAYER_VA, 0, count=60_000_000)
        self.assertIn(f"entered from the PROM: layer {len(layer)} bytes, RAM 256 MiB from its banks".encode(), b.text)


@unittest.skipUnless(unicorn and DUAL, "needs unicorn and IP22_DUAL_FLASH, the Indigo2's one-image flash (tools/pack/ip22dual.py --board indigo2)")
class OneImageIndigo2(unittest.TestCase):
    """The whole one-image flash on an Indigo2 stand-in: the vector's Config.BE test, the little-endian half at its own offset, the layer
    through the slot table, and the user's Newport tables, which stay as SGI stored them and are read lane-swapped."""

    @staticmethod
    def tick_count_reads(b, flash):
        """Unicorn's CP0 Count never advances, so the 93CS56's delays (a wait on Count) would spin: give each `mfc0 rt, $9` in the
        little-endian half a Count that rises 150 a read, set by a hook on the next instruction."""
        count = [0]

        def tick(uc, address, size, rt):
            count[0] += 150
            uc.reg_write(mc.UC_MIPS_REG_0 + rt, count[0])

        for off in range(0x40800, 0x50000, 4):
            word, = struct.unpack_from("<I", flash, off)
            if word & 0xffe0ffff == 0x4000_4800:
                b.mu.hook_add(unicorn.UC_HOOK_CODE, tick, begin=0xbfc0_0000 + off + 4, end=0xbfc0_0000 + off + 4, user_data=word >> 16 & 31)

    def test_a_cold_start_reaches_the_layer_and_programs_newport_from_the_tables_in_the_image(self):
        with open(DUAL, "rb") as f:
            flash = mkflash.flash_order(f.read())
        n = Newport(cmap0=0x32, cmap1=0x02)
        # os_type nt (byte 242): a blank table reads as irix, and the little-endian half would hand back to SGI's
        b = Board(flash, newport=n, indigo2=True, eeprom=settings({242: 1}))
        self.tick_count_reads(b, flash)
        b.run(LAYER_VA)
        self.assertEqual(b.pc, LAYER_VA, b.text)
        self.assertIn(b"1280 x 1024 at", b.text)
        self.assertNotIn(b"no timing tables", b.text)
        self.assertTrue(n.stores("rex"), "Newport was programmed")


if __name__ == "__main__":
    unittest.main()
