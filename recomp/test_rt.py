"""Run by build.sh: the built probe's primitives are one instruction each, and the exception entry gives every register back."""
import os
import struct
import subprocess
import sys
import unittest

import unicorn
from unicorn import mips_const as mc

ELF = os.environ["RECOMP_PROBE_ELF"]
BINUTILS = "mips-linux-gnu-"
WIDE = "64" in os.environ["RECOMP_TARGET"]
LE = "mipsel" in os.environ["RECOMP_TARGET"] or "64el" in os.environ["RECOMP_TARGET"]

WANT = {
    "p_mfc0": "mfc0 v0,c0_status", "p_mtc0": "mtc0 a0,c0_status",
    "p_cache": "cache 0x15,0(a0)", "p_tlbr": "tlbr", "p_tlbwi": "tlbwi", "p_tlbwr": "tlbwr", "p_tlbp": "tlbp", "p_sync": "sync", "p_mfc1": "mfc1 v0,$f12", "p_mtc1": "mtc1 a0,$f12", "p_cfc1": "cfc1 v0,c1_fcsr", "p_ctc1": "ctc1 a0,c1_fcsr", "p_trap": "break 0x0,0x7", "p_divide": "break 0x7",
}
if WIDE:
    WANT.update({"p_dmfc0": "dmfc0 v0,c0_epc", "p_dmtc0": "dmtc0 a0,c0_epc", "p_dmfc1": "dmfc1 v0,$f14", "p_dmtc1": "dmtc1 a0,$f14"})


def run(*cmd):
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout


def symbols():
    return {f[2]: int(f[0], 16) for f in (l.split() for l in run(BINUTILS + "nm", ELF).splitlines()) if len(f) == 3}


def body(name):
    """The instructions of a function, without the return, the nops around it and the ABI's 32-bit sign extensions."""
    out = run(BINUTILS + "objdump", "-d", "-m", "mips:isa64", "-M", "cp0-names=mips64", "--no-show-raw-insn", "--disassemble=" + name, ELF)
    insns = [" ".join(l.split("\t")[1:]).strip() for l in out.splitlines() if "\t" in l]
    return [i for i in insns if i not in ("nop", "jr ra") and not (i.startswith("sll ") and i.endswith(",0x0"))]


class Primitives(unittest.TestCase):
    def test_each_is_its_one_instruction(self):
        for name, want in WANT.items():
            with self.subTest(name):
                self.assertEqual(body(name), [want])


def segments():
    with open(ELF, "rb") as f:
        data = f.read()
    e = "<" if data[5] == 1 else ">"
    if data[4] == 2:
        phoff, phentsize, phnum = struct.unpack_from(e + "Q", data, 32)[0], *struct.unpack_from(e + "HH", data, 54)
        heads = (struct.unpack_from(e + "IIQQQQQ", data, phoff + k * phentsize) for k in range(phnum))
        return [(v, data[off:off + size]) for t, _, off, v, _, size, _ in heads if t == 1]
    phoff, phentsize, phnum = struct.unpack_from(e + "I", data, 28)[0], *struct.unpack_from(e + "HH", data, 42)
    heads = (struct.unpack_from(e + "IIIIII", data, phoff + k * phentsize) for k in range(phnum))
    return [(v, data[off:off + size]) for t, off, v, _, size, _ in heads if t == 1]


class ExceptionEntry(unittest.TestCase):
    def test_a_handler_can_hand_the_registers_to_a_hook(self):
        uc, sym, ext = self.enter(hook=0x80300100)
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, 0x80300100)
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_0 + 4) & 0xFFFFFFFF, 0x04040404)
        # no eret: the exception level stays
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_CP0_STATUS) & 2, 2)

    def enter(self, hook=0):
        mode = (unicorn.UC_MODE_MIPS64 if WIDE else unicorn.UC_MODE_MIPS32) | (unicorn.UC_MODE_LITTLE_ENDIAN if LE else unicorn.UC_MODE_BIG_ENDIAN)
        uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, mode)
        if WIDE:
            uc.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        uc.mem_map(0, 0x400000)
        for v, data in segments():
            uc.mem_write(v & 0x1FFFFFFF, data)
        sym = symbols()
        mask = (1 << (64 if WIDE else 32)) - 1
        ext = lambda v: (v | 0xFFFFFFFF00000000) if WIDE and v & 0x80000000 else v
        # set EPC, then jump to the entry: mtc0 k0,$14; j entry; nop
        start, resume = 0x80200000, 0x80300000
        entry = sym["exception_entry"] & mask
        uc.mem_write(0x280000, struct.pack("<I" if LE else ">I", hook))
        words = [0x409A7000, 0x08000000 | (entry >> 2) & 0x3FFFFFF, 0]
        uc.mem_write(start & 0x1FFFFFFF, b"".join(struct.pack("<I" if LE else ">I", w) for w in words))
        regs = {n: 0x01010101 * n for n in range(1, 32)}
        regs[26] = ext(resume)
        for n, v in regs.items():
            uc.reg_write(mc.UC_MIPS_REG_0 + n, v)
        uc.reg_write(mc.UC_MIPS_REG_HI, 0x1234)
        uc.reg_write(mc.UC_MIPS_REG_LO, 0x5678)
        # as an exception leaves it: EXL, not the reset's ERL, which would send eret to ErrorEPC
        uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 2)
        uc.emu_start(ext(start), ext(hook or resume + 4), count=2000)
        return uc, sym, ext

    def test_every_register_survives_and_the_handler_decides_the_rest(self):
        uc, sym, ext = self.enter()
        mask = (1 << (64 if WIDE else 32)) - 1
        resume = 0x80300000
        regs = {n: 0x01010101 * n for n in range(1, 32)}
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_PC) & mask, ext(resume + 4) & mask)
        got = {n: uc.reg_read(mc.UC_MIPS_REG_0 + n) for n in range(1, 32) if n not in (2, 3, 26, 27)}
        self.assertEqual(got, {n: v for n, v in regs.items() if n not in (2, 3, 26, 27)})
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_0 + 2), regs[4] + regs[5])
        self.assertEqual((uc.reg_read(mc.UC_MIPS_REG_HI), uc.reg_read(mc.UC_MIPS_REG_LO)), (0x1234, 0x5678))


def call(name, *args, at=0x280000):
    """Runs one probe function on a MIPS IV core over 8 device bytes 00112233 44556677; returns (v0, the 16 bytes there)."""
    uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | (unicorn.UC_MODE_LITTLE_ENDIAN if LE else unicorn.UC_MODE_BIG_ENDIAN))
    uc.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    uc.mem_map(0, 0x400000)
    for v, data in segments():
        uc.mem_write(v & 0x1FFFFFFF, data)
    if at >= 0x400000:
        uc.mem_map(at, 0x1000)
    uc.mem_write(at, bytes.fromhex("0011223344556677"))
    ext = lambda v: v | 0xFFFFFFFF00000000 if v >> 31 == 1 else v  # o32 and addresses; a doubleword passes as is
    for n, v in enumerate(args):
        uc.reg_write(mc.UC_MIPS_REG_0 + 4 + n, ext(v))
    uc.reg_write(mc.UC_MIPS_REG_29, ext(0x80300000))
    uc.reg_write(mc.UC_MIPS_REG_31, ext(0x80310000))
    uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 2)
    uc.emu_start(ext(symbols()[name] & 0xFFFFFFFF), ext(0x80310000), count=200)
    return uc.reg_read(mc.UC_MIPS_REG_0 + 2) & 0xFFFFFFFF, bytes(uc.mem_read(at, 16))


@unittest.skipIf(WIDE, "the O2 firmware's stack routines are o32")
class Stacks(unittest.TestCase):
    def machine(self):
        uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS32 | (unicorn.UC_MODE_LITTLE_ENDIAN if LE else unicorn.UC_MODE_BIG_ENDIAN))
        uc.mem_map(0, 0x400000)
        for v, data in segments():
            uc.mem_write(v & 0x1FFFFFFF, data)
        return uc

    def run_probe(self, uc, name, *args):
        for n, v in enumerate(args):
            uc.reg_write(mc.UC_MIPS_REG_0 + 4 + n, v)
        uc.reg_write(mc.UC_MIPS_REG_29, 0x80300000)
        uc.reg_write(mc.UC_MIPS_REG_31, 0x80310000)
        # CU1, for the floating-point pair
        uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000002)
        uc.emu_start(symbols()[name] & 0xFFFFFFFF, 0x80310000, count=2000)
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, 0x80310000)
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_29) & 0xFFFFFFFF, 0x80300000)
        return uc.reg_read(mc.UC_MIPS_REG_0 + 2) & 0xFFFFFFFF

    def words(self, uc, at, n):
        return list(struct.unpack(("<" if LE else ">") + str(n) + "I", bytes(uc.mem_read(at & 0x1FFFFFFF, 4 * n))))

    def test_setjmp_returns_again_with_the_value_or_one(self):
        for value, want in [(7, 7), (0, 1)]:
            uc = self.machine()
            uc.mem_write(0x280000 + 52, struct.pack("<I" if LE else ">I", value))
            saved = [16, 17, 18, 19, 20, 21, 22, 23, 30]
            for n in saved + [25]:
                uc.reg_write(mc.UC_MIPS_REG_0 + n, 0x1000 + n)
            self.assertEqual(self.run_probe(uc, "p_setjmp_twice", 0x80280000), want)
            self.assertEqual([uc.reg_read(mc.UC_MIPS_REG_0 + n) for n in saved], [0x1000 + n for n in saved])

    def test_the_jump_buffer_is_sgi_s(self):
        uc = self.machine()
        for n in range(16, 31):
            if n != 29:
                uc.reg_write(mc.UC_MIPS_REG_0 + n, 0x1000 + n)
        uc.reg_write(mc.UC_MIPS_REG_0 + 25, 0x1019)
        self.run_probe(uc, "recomp_setjmp", 0x80280000)
        want = [0x80310000, 0x80300000, 0x101E] + [0x1000 + n for n in range(16, 24)] + [0x101E, 0x1019]
        self.assertEqual(self.words(uc, 0x280000, 13), want)

    def test_a_call_runs_on_the_stack_asked_for_or_the_current_one(self):
        for top in (0x80200000, 0):
            uc = self.machine()
            function = symbols()["p_seen"] & 0xFFFFFFFF
            uc.reg_write(mc.UC_MIPS_REG_0 + 16, 0x1234)
            self.assertEqual(self.run_probe(uc, "p_call_on_stack", function, top), 0x51)
            a, b, c, d, local = self.words(uc, 0x280100, 5)
            self.assertEqual((a, b, c, d), (1, 2, 3, function))
            under = top or 0x80300000
            self.assertTrue(under - 0x200 < local < under - 32 + 16, hex(local))
            self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_0 + 16), 0x1234)

    def test_floating_point_registers_go_out_and_back(self):
        uc = self.machine()
        for n in range(32):
            uc.reg_write(mc.UC_MIPS_REG_F0 + n, 0x3000 + n)
        self.run_probe(uc, "p_save_fp", 0x80280000)
        self.assertEqual(self.words(uc, 0x280000, 32), [0x3000 + n for n in range(32)])
        for n in range(32):
            uc.reg_write(mc.UC_MIPS_REG_F0 + n, 0)
        self.run_probe(uc, "p_restore_fp", 0x80280000)
        self.assertEqual([uc.reg_read(mc.UC_MIPS_REG_F0 + n) for n in range(32)], [0x3000 + n for n in range(32)])


class Windows(unittest.TestCase):
    """A device and SGI's tables are big-endian: both builds see and store the same bytes."""

    def test_reads(self):
        for name, off, want in [("p_read8", 1, 0x11), ("p_read16", 2, 0x2233), ("p_read32", 4, 0x44556677),
                                ("p_read64_high", 0, 0x00112233), ("p_read64_low", 0, 0x44556677), ("p_be_read32", 0, 0x00112233)]:
            with self.subTest(name):
                self.assertEqual(call(name, off)[0], want)

    def test_writes(self):
        for name, args, want in [("p_write8", (8, 0xAB), "ab00000000000000"), ("p_write16", (8, 0xABCD), "abcd000000000000"),
                                 ("p_write32", (8, 0x89ABCDEF), "89abcdef00000000"), ("p_write64", (8, 0x01234567, 0x89ABCDEF), "0123456789abcdef")]:
            with self.subTest(name):
                self.assertEqual(call(name, *args)[1][8:].hex(), want)

    @unittest.skipUnless(WIDE, "per-node devices are on the 64-bit machines")
    def test_a_node_term_moves_the_window(self):
        self.assertEqual(call("p_node_read32", 0x100000, 4)[0], 0x44556677)
        self.assertEqual(call("p_node_write64", 0x100000, 8, 0x0123456789ABCDEF)[1][8:].hex(), "0123456789abcdef")

    def test_a_doubleword_is_one_access(self):
        pointers = [] if WIDE else [("p_load64_low", "ld"), ("p_store64", "sd")]
        for name, op in [("p_read64_low", "ld"), ("p_write64", "sd"), ("p_mem_read64_low", "ld"), ("p_mem_write64", "sd")] + pointers:
            with self.subTest(name):
                accesses = [i.split()[0] for i in body(name) if i.split()[0] in ("lw", "sw", "ld", "sd", "lwl", "lwr", "swl", "swr") and "(sp)" not in i]
                self.assertEqual(accesses, [op])


class DeviceMemory(unittest.TestCase):
    """rt::bus reaches a big-endian image through a plain pointer, the same in both byte orders."""

    AT = 0x80280000

    def test_reads(self):
        for name, off, want in [("p_mem_read8", 1, 0x11), ("p_mem_read16", 2, 0x2233), ("p_mem_read32", 4, 0x44556677),
                                ("p_mem_read64_high", -8, 0x00112233), ("p_mem_read64_low", -8, 0x44556677)]:
            with self.subTest(name):
                self.assertEqual(call(name, self.AT + off)[0], want)

    def test_writes(self):
        for name, off, args, want in [("p_mem_write8", 8, (0xAB,), "ab00000000000000"), ("p_mem_write16", 8, (0xABCD,), "abcd000000000000"),
                                      ("p_mem_write32", 8, (0x89ABCDEF,), "89abcdef00000000"), ("p_mem_write64", 0, (0x01234567, 0x89ABCDEF), "0123456789abcdef")]:
            with self.subTest(name):
                self.assertEqual(call(name, self.AT + off, *args)[1][8:].hex(), want)


@unittest.skipIf(WIDE, "the O2's translated routines are o32")
class Bus(unittest.TestCase):
    """A translated access to a device sees SGI's big-endian value; one to RAM stays in the CPU's order."""

    CRIME = 0xB4000000

    def test_a_device_reads_and_writes_big_endian(self):
        for name, off, want in [("p_bus_read8", 1, 0x11), ("p_bus_read16", 2, 0x2233), ("p_bus_read32", 4, 0x44556677)]:
            with self.subTest(name):
                self.assertEqual(call(name, self.CRIME + off, at=0x14000000)[0], want)
        for shift, want in [(32, 0x00112233), (0, 0x44556677)]:
            self.assertEqual(call("p_bus_load64", self.CRIME, shift, at=0x14000000)[0], want)
        for name, args, want in [("p_bus_write16", (0xABCD,), "abcd000000000000"), ("p_bus_write32", (0x89ABCDEF,), "89abcdef00000000"),
                                 ("p_bus_store64", (0x89ABCDEF, 0x01234567), "0123456789abcdef")]:
            with self.subTest(name):
                self.assertEqual(call(name, self.CRIME + 8, *args, at=0x14000000)[1][8:].hex(), want)

    def test_ram_and_the_pci_i_o_window_keep_the_cpu_s_order(self):
        order = "little" if LE else "big"
        ports = int.from_bytes(bytes.fromhex("44556677"), order)
        self.assertEqual(call("p_bus_read32", 0xB8000004, at=0x18000000)[0], ports)
        word = int.from_bytes(bytes.fromhex("44556677"), order)
        self.assertEqual(call("p_bus_read32", 0x80280004)[0], word)
        double = int.from_bytes(bytes.fromhex("0011223344556677"), order)
        self.assertEqual(call("p_bus_load64", 0x80280000, 0)[0], double & 0xFFFFFFFF)

    def test_two_halfword_loads_put_the_first_high_at_a_halfword_address(self):
        order = "little" if LE else "big"
        high, low = (int.from_bytes(bytes.fromhex(h), order) for h in ("2233", "4455"))
        self.assertEqual(call("p_read_halves", 0x80280002)[0], high << 16 | low)


if __name__ == "__main__":
    unittest.main()
