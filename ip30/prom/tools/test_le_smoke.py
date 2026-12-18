"""Runs the little-endian image (ip30prom-le.elf, named by IP30PROM_LE_ELF) from its reset vector in Unicorn against a stand-in
machine: flash with the layer slot (mkflash.py), RAM, HEART's bank words and processor ID, a Bridge whose UART is always ready.
The stand-in is ours, not the model's: it shows the PROM's code does what its host tests say, not how HEART or the Bridge answer.
Run: IP30PROM_LE_ELF=... python3 -m unittest test_le_smoke (from this directory). Skipped without the ELF or Unicorn."""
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

ELF = os.environ.get("IP30PROM_LE_ELF")
RESET = mkflash.RESET_VECTOR
UART_THR = 0x1f00_0000 + 0x60_0000 + 0x2_0178 + 3
UART_LSR = 0x1f00_0000 + 0x60_0000 + 0x2_0178 + 6
LAYER_VA = 0xffff_ffff_a041_1000
HEART = 0x0ff0_0000
DS_ADDRESS = 0x1f00_0000 + 0x60_0000 + 0x0a_0000
DS_DATA = 0x1f00_0000 + 0x60_0000 + 0x0c_0000


class Ds1687:
    """The DS1687's NVRAM behind the IOC3's address and data ports, as the chips page lays it out: store offset n is register 0x0e + n below
    114, else the extended RAM that registers 0x50 (index) and 0x53 (data) reach while Control A's bank bit is set. `writes` lists the store
    offsets written."""

    def __init__(self, mu, store=None):
        self.regs = {0x0a: 0x20}
        self.ext = [0] * 128
        self.sel = 0
        self.index = 0
        self.writes = []
        for off, b in enumerate(store or b""):
            self.put(off, b)
        mu.hook_add(unicorn.UC_HOOK_MEM_WRITE, self.write, begin=DS_ADDRESS, end=DS_DATA)
        mu.hook_add(unicorn.UC_HOOK_MEM_READ, self.read, begin=DS_DATA, end=DS_DATA)

    def put(self, off, b):
        if off < 114:
            self.regs[0x0e + off] = b
        else:
            self.ext[off - 114] = b

    def store(self):
        return bytes(self.regs.get(0x0e + o, 0) if o < 114 else self.ext[o - 114] for o in range(242))

    def write(self, uc, access, address, size, value, data):
        if address == DS_ADDRESS:
            self.sel = value & 0xff
        elif self.sel == 0x50:
            self.index = value & 0x7f
        elif self.sel == 0x53:
            self.ext[self.index] = value & 0xff
            self.writes.append(114 + self.index)
        else:
            self.regs[self.sel] = value & 0xff
            if self.sel >= 0x0e:
                self.writes.append(self.sel - 0x0e)

    def read(self, uc, access, address, size, value, data):
        v = self.ext[self.index] if self.sel == 0x53 else self.regs.get(self.sel, 0)
        uc.mem_write(address, bytes([v]))


def checksum(store):
    s = 0xa5
    for b in store[2:]:
        s ^= b
        s = (s << 1 | s >> 7) & 0xff
    return s


def machine(flash, banks=(0x8147_0000, 0, 0, 0), cpu=0):
    """A Unicorn MIPS64 little-endian machine with the stand-in devices; returns (uc, bytes the UART sent)."""
    mu = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | unicorn.UC_MODE_LITTLE_ENDIAN)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    mu.mem_map(0, 0x100_0000)
    mu.mem_map(HEART, 0x10_0000)
    for i, b in enumerate(banks):
        mu.mem_write(HEART + 0x20 + 4 * i, struct.pack(">I", b))
    mu.mem_write(HEART + 0x50000, struct.pack(">Q", cpu))
    mu.mem_map(0x1f00_0000, 0x80_0000)
    mu.mem_write(UART_LSR & ~0xfff, b"\x20" * 0x1000)
    mu.mem_map(0x1fc0_0000, 0x10_0000)
    mu.mem_write(0x1fc0_0000, flash)
    out = bytearray()
    mu.hook_add(unicorn.UC_HOOK_MEM_WRITE, lambda uc, access, address, size, value, data: out.append(value & 0xff), begin=UART_THR, end=UART_THR)
    return mu, out


@unittest.skipUnless(unicorn and ELF, "needs unicorn and IP30PROM_LE_ELF")
class Smoke(unittest.TestCase):
    layer = bytes((i * 7 + 3) & 0xff for i in range(70_000))

    def image(self):
        with open(ELF, "rb") as f:
            return mkflash.image(f.read(), self.layer)

    def test_the_boot_processor_stages_the_layer_and_enters_it(self):
        mu, out = machine(self.image())
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_4), 0xffff_ffff_a041_0000)
        self.assertEqual(bytes(mu.mem_read(0x41_1000, len(self.layer))), self.layer)
        rec = bytes(mu.mem_read(0x41_0000, 0x100))
        self.assertEqual(rec[:6], b"NTCL\x01\x1e")
        regs, ranges = rec[6], rec[7]
        self.assertEqual((regs, ranges), (0, 1))
        entry, stack, at, length, total = struct.unpack(">5I", rec[8:28])
        self.assertEqual((entry, stack, at, length, total), (0xa041_1000, 0xa006_0000, 0x41_1000, len(self.layer), sum(self.layer)))
        kind, first, pages = rec[28], *struct.unpack(">II", rec[32:40])
        self.assertEqual((kind, first, pages), (7, 0, 0x1_0000), "the wrapped 256 MiB bank starts at page 0")
        self.assertEqual(sum(rec[:42]) & 0xff, 0)
        self.assertIn(b"handing over", bytes(out))
        # the reset path wrapped the bank descriptor: base 0x1f0 added
        self.assertEqual(struct.unpack(">I", bytes(mu.mem_read(HEART + 0x20, 4)))[0], 0x8147_01f0)

    def test_a_flash_with_no_layer_stays_in_the_prom_and_says_so(self):
        flash = bytearray(self.image())
        flash[mkflash.TABLE_FLASH:mkflash.TABLE_FLASH + layerslot.TABLE_BYTES] = b"\xff" * layerslot.TABLE_BYTES
        mu, out = machine(bytes(flash))
        mu.emu_start(RESET, 0, count=2_000_000)
        self.assertIn(b"no ARC layer", bytes(out))
        self.assertLess(mu.reg_read(mc.UC_MIPS_REG_PC) & 0xffff_ffff, 0xbfc0_2000)
        self.assertEqual(bytes(mu.mem_read(0x41_1000, 16)), bytes(16), "nothing was staged")

    def test_a_layer_damaged_in_flash_is_not_entered(self):
        flash = bytearray(self.image())
        flash[mkflash.BLOB_FLASH + layerslot.SLOT_PAGE + 100] ^= 1
        mu, out = machine(bytes(flash))
        mu.emu_start(RESET, 0, count=20_000_000)
        self.assertNotEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        self.assertIn(b"does not match its record", bytes(out))

    def test_no_ram_where_the_descriptors_point_refuses_before_staging(self):
        mu, out = machine(self.image(), banks=(0, 0, 0, 0))
        mu.emu_start(RESET, 0, count=2_000_000)
        self.assertIn(b"no RAM under the staging area", bytes(out))
        self.assertEqual(bytes(mu.mem_read(0x41_1000, 16)), bytes(16))

    def test_a_blank_nvram_is_reinitialised_before_the_hand_over(self):
        mu, out = machine(self.image())
        ds = Ds1687(mu)
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        store = ds.store()
        self.assertIn(b"NVRAM checksum is incorrect: reinitializing.", bytes(out))
        self.assertLess(bytes(out).index(b"NVRAM checksum"), bytes(out).index(b"handing over"))
        self.assertEqual((store[1], store[2]), (0x9e, 7), "the chips page's blank store: revision 7, checksum 0x9e")
        self.assertEqual(store[1], checksum(store))
        self.assertEqual((store[3:5], store[11:15], store[20], store[101:103]), (b"g\0", b"9600", ord("Y"), b"\xb2\x10"))
        self.assertEqual(ds.writes[-1], 1, "the checksum is written last")
        self.assertEqual(ds.regs[0x0a], 0x20, "Control A is put back as found")

    def test_a_store_that_passes_its_check_is_left_alone(self):
        good = bytearray(242)
        good[2], good[3] = 7, ord("d")
        good[1] = checksum(good)
        mu, out = machine(self.image())
        ds = Ds1687(mu, bytes(good))
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertNotIn(b"NVRAM", bytes(out))
        self.assertEqual((ds.writes, ds.store()), ([], bytes(good)))

    def test_the_second_processor_parks_and_touches_nothing(self):
        mu, out = machine(self.image(), cpu=1)
        mu.emu_start(RESET, 0, count=5_000)
        self.assertEqual(bytes(out), b"")
        self.assertEqual(struct.unpack(">I", bytes(mu.mem_read(HEART + 0x20, 4)))[0], 0x8147_0000)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_24), 1)


if __name__ == "__main__":
    unittest.main()
