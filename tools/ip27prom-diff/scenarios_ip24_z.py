"""Scenarios for package z of the Indy and Indigo2 PROM rebuild: 25 leaf routines no slice runs.

Imported at the end of scenarios_ip24.py, so the helpers below are already defined. Inputs are synthetic, from
docs/research/specs/spec-ip24prom-z.md.
"""
from harness import Scenario, Stub
from scenarios_ip24 import A8, BLK, BUF, MC, R32, RAMJ, add, at, be, ps, sx, word

BASEP = BUF + 0x2000                        # the block the word at 0xa8740d60 points to
PORT = 0xFFFFFFFFBFBD9000                   # a device word the check routines write and read back
EEP = MC + 0x34                             # the EEPROM pin word
HOOK = 0xFFFFFFFFA0001014                   # the word the hook routines save and set


def z(name, off, bits=R32, **kw):
    return add(Scenario(name="z.%s" % name, function=off, ret_bits=bits, ram=kw.pop("ram", RAMJ), **kw))


for off in (0x0665C, 0x07268, 0x08224, 0x08414, 0x08704):
    z("pad.%05x" % off, off, bits=0, note="padding words that fall into the next routine")

for i, (a, e, m, k, s) in enumerate(((0x1234, 0x0F, 0xFF, 4, 0xF0), (0x1234, 0x0F, 0xFF, 4, 0xF1), (0x55, 0xFFFF0003, 0xFF, 0, 3), (0x66, 0x80000001, 0xFFFFFFFF, 31, 0x80000000),
                                      (0x77, 0x80000001, 0xFFFFFFFF, 31, 0), (0x88, 0xAB, 0, 5, 0), (0x99, 0xAB, 0x0F, 8, 0xB00), (0x99, 0xAB, 0x0F, 8, 0xB01))):
    z("write_and_check_field.%d" % i, 0x089F8, args=(a, BLK, BLK + 0x10, 0xC3C3), init=[word(0x0D60, BASEP), (BLK + 0x10, be(s)), (BLK, b"\xEE" * 4), (BASEP + 0x804, b"\xEE" * 4)] + ps(0, 0, 0, 0, e, m, k),
      out=[(BLK, 4), (BASEP + 0x804, 4)], note="the value is stored and the second word compared with the masked, shifted value")


def sign_magnitude(v, n):
    bit = 1 << ((n + 31) & 31)
    mask = bit - 1
    return (bit | (-v & mask)) & 0xFFFFFFFF if v & 0x80000000 else (~bit & (v & mask)) & 0xFFFFFFFF


for i, (v, n, off) in enumerate(((5, 8, 0), (0xFFFFFFFB, 8, 0), (0xFFFFFFFB, 8, 1), (0x80000000, 32, 0), (0x80000001, 32, 0), (0x7FFFFFFF, 32, 0), (0x1FF, 8, 0), (0x1FF, 8, 1), (3, 1, 0), (0xFFFFFFFF, 12, 0), (0xFFFFFFFF, 12, 1))):
    z("write_and_check_sign_magnitude.%d" % i, 0x08A54, args=(0xA5A5, PORT, 0xC4C4, v), dev={PORT: (sign_magnitude(v, n) + off) & 0xFFFFFFFF}, init=[word(0x0D60, BASEP), (BASEP + 0x804, b"\xEE" * 4)] + ps(0, 0, 0, 0, n),
      out=[(BASEP + 0x804, 4)], note="the value goes out and the read-back is compared with its sign-and-magnitude form")


def parsed(v):
    def stub(m, a):
        if v is not None:
            m.model.write(a[1], be(v))
        return 0
    return stub


for i, (argc, v) in enumerate(((1, 0), (3, 0), (0, 0), (2, None), (2, 0), (2, 1), (2, 2), (2, 3), (2, 4), (2, 0xFFFFFFFF), (2, 0x80000000), (2, 0x7FFFFFFF))):
    z("led_command.%d" % i, 0x09994, args=(argc, BLK), init=[(BLK + 4, be(BLK + 0x40)), word(0x0C60, 0x1234)], out=[(A8 + 0x0C60, 4)],
      stubs={0x3CAC0: Stub(0, 1), 0x42710: Stub(parsed(v), 2), 0x0ADF4: Stub(0, 1)}, note="the usage text, or the mode: below 2 it also clears a word")

VD = {MC + 0x2034: 0x2222, MC + 0x2044: 0x1111}
for i, run in enumerate(([0], [0x40, 0], [0x40, 0x40, 0x40, 0], [0x3F], [0xFF, 0x00], [0x40] * 7 + [0])):
    z("wait_vdma_idle.%d" % i, 0x09D28, dev={**VD, MC + 0x204C: run}, stubs={0x10AB8: Stub(0, 1), 0x3CAC0: Stub(0, 3)}, note="the delay between reads of the status bit")
z("wait_vdma_idle.timeout", 0x09D28, dev={**VD, MC + 0x204C: [0x40, 0x7F]}, stubs={0x10AB8: Stub(0, 1, quiet=True), 0x3CAC0: Stub(0, 3)}, budget=12000000,
  note="500,000 passes with the bit set: the message, a cleared word and 1")

for i, (hook, old, st) in enumerate(((0x5555, 0x1111, 0x30400000), (0, 0xFFFFFFFF, 0), (0x12345678, 0, 0xFFFFFFFF), (1, 2, 0x400), (1, 2, 0x401))):
    z("hook_exceptions_on.%d" % i, 0x0A098, bits=0, init=[(HOOK, be(hook)), word(0x0D74, old), word(0x0D78, old)], out=[(A8 + 0x0D74, 8), (HOOK, 4)],
      stubs={0x3E240: Stub(sx(st), 0), 0x3E250: Stub(0, 1)}, note="the hook word and Status are saved, the hook set and Status or-ed with 0x401")
    z("hook_exceptions_off.%d" % i, 0x0A0FC, bits=0, init=[(HOOK, be(0x9999)), word(0x0D74, hook), word(0x0D78, st)], out=[(HOOK, 4)],
      stubs={0x3E250: Stub(0, 1)}, note="the hook word is put back and Status restored from the saved word")

z("const_17", 0x0BF1C, note="returns 17")
z("set_flag_0d70", 0x0A134, bits=0, init=[word(0x0D70, 0x77)], out=[(A8 + 0x0D70, 4)], note="a word set to 1")

TAB = BUF + 0x3000
SPANS = ((0x00401800, 0x1000, 0x10), (0x00400000, 0x4000, 0x20), (0x00400FFF, 2, 0x30), (0x00000000, 0x400000, 0x40), (0x00000000, 0x401000, 0x50), (0x003FF000, 0x2000, 0x60),
         (0x00001234, 0x100, 0x70), (0x00800000, 0x3000, 0x80), (0x00BFF000, 1, 0xFF))
for mode in (0, 1, 2, 3, 4, 5, 6, 0xFFFFFFFF):
    for j, (va, ln, pg) in enumerate(SPANS):
        if mode not in (0, 3) and j > 5:
            continue
        z("build_vdma_page_table.m%x.%d" % (mode & 0xFF, j), 0x0A144, args=(va, ln, pg, TAB), init=[(TAB, b"\xEE" * 4096)] + ps(0, 0, 0, 0, mode), out=[(TAB, 4096)],
          stubs={0x3DF58: Stub(0, 2)}, note="entries of (page << 6) | flags, the flags from the mode; a span or table that does not fit gives 1")
for j, tb in enumerate((TAB + 4, TAB + 0x800, TAB + 0xFFF)):
    z("build_vdma_page_table.unaligned.%d" % j, 0x0A144, args=(0x1000, 0x1000, 1, tb), init=[(TAB, b"\xEE" * 8192)] + ps(0, 0, 0, 0, 3), out=[(TAB, 8192)], stubs={0x3DF58: Stub(0, 2)},
      note="a table that is not page aligned is refused before anything is cleared")

z("clear_translation_entries", 0x0A450, bits=0, note="eight words cleared, 8 bytes apart")

for i, (x, tag, addr, flag) in enumerate(((0x1111, 0xFFFFFFFF, 0xFFFFFFFF, 0), (0x2222, 0xFFFFFFFF, 0xFFFFFFFF, 1), (0, 0x12345678, 0x1FFFF000, 0), (0, 0x12345678, 0x1FFFF000, 5), (7, 0x00200000, 0xE0001234, 1),
                                          (7, 0x001FFFFF, 0x00001FFF, 0), (7, 0x80100000, 0x20000000, 2))):
    z("set_translation_entry.%d" % i, 0x0A494, bits=0, args=(x, tag, addr, flag), note="the masked tag and the page number of the address, 2 added when the flag is set")

for i, v in enumerate((0, 1, 0x12345678, 0xFFFFFFFF)):
    z("write_context.%d" % i, 0x0A5B8, bits=0, args=(v,), note="Context written from the argument")
    z("write_entrylo0_random.%d" % i, 0x0A5CC, bits=0, args=(v,), note="EntryLo0 written from the argument, then a random TLB write")

z("eeprom_select", 0x0A83C, bits=0, note="the pin word written 0, 2 and 6")
for i, v in enumerate((0, 0xFFFFFFFF, 0x1A, 0x5A5A5A5A, 6, 0x10)):
    z("eeprom_deselect.%d" % i, 0x0A864, bits=0, dev={EEP: v}, note="the pin word read once and written with bit 2, then bit 1 clear and bit 2 set")
for i, (a, b, v) in enumerate(((0x8000, 0, 0), (0x0000, 0, 0xFFFFFFFF), (0x5AA5, 3, 0x1C), (0xFFFF, 0x7FF, 0), (0xFFFF0000, 0x1234, 0x8), (0x0020, 1, 0xFFFFFFF7), (0x7FFF, 0, 4), (0xC1, 0x6, 0x10))):
    z("eeprom_shift_out.%d" % i, 0x0A89C, bits=0, args=(a, b), dev={EEP: v}, note="11 bits from bit 15 down, each with a clock pulse; the data bit cleared at the end")

SIZES = {0: 0x00100000, 1: 0x00200000, 2: 0x00400000}
BASES = {0: 0x08000000, 1: 0x08100000, 2: 0x08300000}
for i, (x, sizes, bases) in enumerate(((0x08000000, SIZES, BASES), (0x080FFFFF, SIZES, BASES), (0x08100000, SIZES, BASES), (0x082FFFFF, SIZES, BASES), (0x08300000, SIZES, BASES), (0x086FFFFF, SIZES, BASES),
                                       (0x08700000, SIZES, BASES), (0x07FFFFFF, SIZES, BASES), (0x08100000, {0: 0, 1: 0, 2: 0x400000}, BASES), (0x08100000, {0: 0, 1: 0x200000, 2: 0}, BASES),
                                       (0x08000000, {0: 0x100000, 1: 0, 2: 0}, {0: 0x08000001, 1: 0, 2: 0}), (0xFFFFFFFF, SIZES, {0: 0xFFFFFFF0, 1: 0, 2: 0}))):
    z("find_bank_for_address.%d" % i, 0x0AF44, args=(x,), stubs={0x0AEA4: Stub(lambda m, a, s=sizes: s[a[0] & 0xFF], 1), 0x0AF00: Stub(lambda m, a, b=bases: b[a[0] & 0xFF], 1)},
      note="the first bank of three whose size is not zero and range holds the address; -1 when none does")

z("reset_and_hang", 0x0B594, bits=0, stubs={0x0EA90: Stub(0, 0, stop=True)}, note="512 stored in the memory controller word, then the flushing read; the loop after it is not run")

for flags in range(16):
    for s in (0, 1):
        for n in ((0, 1, 2) if flags in (1, 15) else (1,)):
            z("print_option_flags.f%x.s%d.n%d" % (flags, s, n), 0x0B5D0, args=(flags, n), stubs={0x0AFE4: Stub(s, 0), 0x3CAC0: Stub(0, 2)},
              note="one line for each bit of the flags that is set, the column chosen by the strap bit")

for i, text in enumerate((b"", b"a", b"hi!", b"\xFF\x80A")):
    z("put_string.%d" % i, 0x0BE38, bits=0, args=(BLK,), init=[(BLK, text + b"\0")], stubs={0x20388: Stub(0, 1)}, note="every byte of the string handed on, a pass for each")
