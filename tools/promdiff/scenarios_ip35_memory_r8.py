"""Package ip35-memory-r8 of the IP35 PROM rebuild: the address space describers (0x3a71c, 0x3af1c, 0x3b1e8, 0x3b324), the bank list
compare and bank disable (0x54e2c, 0x54ebc) and the directory memory error report (0x55a04) in ip35/prom/src/memory.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub except the string length and byte search of the bank list compare, which run as SGI's code on both sides.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8
ENV_POOL = POOL - 0x8000
PRINT_PTR = 0xC000_0000_1FC6_80CC
SLOTS = {
    -31392: PRINT_PTR, -31400: POOL, -31376: ENV_POOL, -28944: POOL, -32280: 0xFFFF_FF01_FFFF_FFFF, -32272: 0x9200_0000_01FC_0000,
    -30656: 0xC000_0000_1FC1_013C, -30664: 0xC000_0000_1FC1_01B0, -30648: 0xC000_0000_1FC3_AB28, -32264: 0xC000_0000_1FC0_0000,
    -32256: 0xC000_0000_1FE0_0000, -32248: 0x3FFF_FFFF_E1E0_0000, -32240: 0xC000_0000_1300_0000, -32232: 0xC000_0000_1340_0000,
    -32224: 0x3FFF_FFFF_F000_0000, -31280: 0xC000_0000_1FC3_D28C, -32216: 0xC000_0FFF_8000_0000, -30624: 0xC000_0000_1FC3_B1E8,
    -30616: 0xC000_0000_1FC3_B130, -30608: 0xC000_0000_1FC3_ABD4, -30600: 0xC000_0000_1FC3_ABF8, -30592: 0xC000_0000_1FC3_AF1C,
    -32104: 0x9200_0000_01F8_0000, -32016: 0x9200_0000_01E1_0000,
}


def gp_init(*slots):
    return [(GP + s, dword(SLOTS[s])) for s in slots]


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def on_stack(x):
    return STACK_TOP - STACK_SIZE <= x < STACK_TOP


def text_at(m, p, n=64):
    return bytes(m.model.read(p, n)).split(b"\0")[0]


def shown(m, x):
    """A pointer into the stack as the text it holds (the two frames differ by design), anything else as it is."""
    return text_at(m, x) if on_stack(x) else x


def print_stub(arity):
    """The formatted print: a format pool address in `arity` is logged with that many more arguments."""
    def view(m, a):
        return (a[0],) + tuple(shown(m, x) for x in a[1:1 + arity.get(a[0], 0)])
    return Stub(ret=0, args=4, view=view)


# ---- 0x3a71c: the address space of a widget offset
OFFSETS = [0, 0xFFFF, 0x1_0000, 0x1_FFFF, 0x2_0000, 0x2_0FFF, 0x2_1000, 0x2_3ABC, 0x2_2000, 0x2_4000, 0x2_5000, 0x2_6000, 0x2_6FFF, 0x2_7000, 0x2_8000, 0x2_8FFF, 0x2_9000, 0x2_FFFF, 0x3_0000, 0x3_0007,
           0x3_0008, 0x7_FFFF, 0x8_0000, 0xF_FFFF, 0x10_0000, 0x1F_FFFF, 0x20_0000, 0x3F_FFFF, 0x40_0000, 0x5F_FFFF, 0x60_0000, 0x60_0001, 0x6F_FFFF, 0x70_0000,
           0x8F_FFFF, 0x90_0000, 0xAF_FFFF, 0xB0_0000, 0xBF_FFFF, 0xC0_0000, 0xFF_FFFF, 0x100_0000, 0x200_0000, 1 << 63, M64]
for i, a in enumerate(OFFSETS):
    add(Scenario(name="memory.describe_address_space.%d" % i, function=0x3A71C, args=(a,), ram=RAM, regs={"gp": GP}, ret_bits=0, init=gp_init(-31392, -31400),
                 stubs={0x680CC: Stub(ret=0, args=1)},
                 note="one text for the offset: the crossbar's two spaces, the eight config pages, the PCI windows with their gaps, the PCI/GIO windows, flash, else unknown"))

# ---- 0x3af1c: the hub-specific space
HSPEC_PRINT = print_stub({POOL + 2024: 3})


def dir_stub(m, a):
    m.model.write(a[0], b"d%x\0" % (a[1] & 0xFFFF_FFFF_FFFF))
    return 0


def pairs_stub(m, a):
    m.model.write(a[0], b"p%x.%x\0" % (a[1] & 0xFFFF_FFFF_FFFF, a[2] & 0xFFFF))
    return 0


def hspec(name, node, off, arg, flag, note):
    addr = (node << 33) | off
    return add(Scenario(name=name, function=0x3AF1C, args=(addr, arg), ram=RAM, regs={"gp": GP}, ret_bits=0, init=gp_init(-31392, -31400, -31376, -32280, -32272, -30656, -30664),
                        dev={0x9200_0000_01FC_0000 + (node << 33): flag},
                        stubs={0x680CC: HSPEC_PRINT, 0x1013C: Stub(ret=dir_stub, args=2, view=lambda m, a: a[1:]),
                               0x101B0: Stub(ret=pairs_stub, args=3, view=lambda m, a: a[1:])}, note=note))


n = 0
for off in [0, 0x0FFF_FFFF, 0x1000_0000, 0x17FF_FFFF, 0x1800_0000, 0x1FFF_FFFF, 0x2000_0000, 0x2FFF_FFFF, 0x3000_0000, 0x37FF_FFFF, 0x3800_0000, 0x3FFF_FFFF,
            0x4000_0000, 0xFFFF_FFFF, 0x1_0000_0000, 0x1_7FFF_FFFF]:
    for node in (0, 5):
        hspec("memory.describe_hspec_address.range.%d" % n, node, off, 0x1234 + n, 0,
              "the heading, then one text by the offset without the node bits: node 0 has its own four below 768 MB, the rest a fixed ladder")
        n += 1
for k, (node, off, flag, arg) in enumerate([(0, 0x1_8000_0000, 0, 7), (0, 0x1_8000_0000, 1, 7), (3, 0x1_8000_1234, 0, M64), (3, 0x1_FFFF_FFF8, 1, 5), (0x7F, 0x1_A000_0000, 6, 0),
                                            (0x7F, 0x1_A000_0000, 7, 1 << 40), (9, 0x1_8000_0000, 0x1_0000_0000, 3), (9, 0x1_8000_0000, M64, 3)]):
    hspec("memory.describe_hspec_address.directory.%d" % k, node, off, arg, flag, "the directory space: bit 0 of the node's register picks the standard or premium entry formatter and the text")
hspec("memory.describe_hspec_address.high.0", 2, 1 << 40, 5, 0, "an offset beyond 8 GB prints only the heading")
hspec("memory.describe_hspec_address.high.1", 0, (0x3F << 40) | 0x2_0000_0000, 5, 0, "bits 63:40 are part of the offset")
hspec("memory.describe_hspec_address.high.2", 0x45, 0x2_0000_0000 + 8, 5, 1, "bit 33 is a node bit, so the offset is 8 and the node 0x46 prints the node 0 text")

# ---- 0x3b1e8: the PROM and cached memory windows
PROM_LO, PROM_HI = 0xC000_0000_1FC0_0000, 0xC000_0000_1FE0_0000
MEM_LO, MEM_HI = 0xC000_0000_1300_0000, 0xC000_0000_1340_0000


ODD = {-32248: 0x0000_0007_9ABC_DEF0, -32224: 0x0000_0007_7654_3210}


def dimm_stub(m, a):
    m.model.write(a[0], b"D%x.%x\0" % (a[1], a[2] & 0xFFFF))
    return 0


PROM_PRINT = print_stub({POOL + 1424: 2, POOL + 1488: 2})
n = 0
for addr in [PROM_LO, PROM_LO + 0x1234, PROM_HI - 1, PROM_HI, PROM_LO - 1, MEM_LO, MEM_LO + 0x1_0000, MEM_HI - 1, MEM_HI, MEM_LO - 1, 0, M64, 1 << 63]:
    for bit in (0, 5, M64, 0x1_0000_0003):
        if n % 3 == 2 and bit == 5:
            continue
        add(Scenario(name="memory.describe_prom_address.%d" % n, function=0x3B1E8, args=(addr, bit), ram=RAM, regs={"gp": GP}, ret_bits=0,
                     init=gp_init(-31392, -31400, -30648, -32264, -32256, -32248, -32240, -32232, -32224) + ([(GP + k, dword(v)) for k, v in ODD.items()] if n % 4 == 3 else []),
                     stubs={0x680CC: PROM_PRINT, 0x3AB28: Stub(ret=dimm_stub, args=3, view=lambda m, a: a[1:])},
                     note="the PROM window, the cached memory window or neither; each window names the DIMM of the bit for the address less its base"))
        n += 1

# ---- 0x3b324: the node address command
NODE_PRINT = print_stub({POOL + 3760: 1, POOL + 3808: 1})
SPACES = {
    "prom": [0xFFFF_FFFF_BFC0_0000, 0xFFFF_FFFF_BFFF_FFFF, 0xFFFF_FFFF_C000_0000, 0xFFFF_FFFF_BFBF_FFFF, 0xFFFF_FFFF_BFC0_0001],
    "window": [0xC000_0000_0000_0000, 0xC000_0000_1FC0_1234, 0xC000_0FFF_8000_0000, 0xC000_0FFF_8000_0001, 0xBFFF_FFFF_FFFF_FFFF],
    "spaces": [0xA800_0000_1234_5678, 0xA800_00FF_FFFF_FFFF, 0x9000_0000_0000_0010, 0x9200_00AB_CDEF_0123, 0x9400_0000_8000_0000, 0x9600_0001_2345_6789,
               0x9800_0000_0000_0000, 0x9000_0100_0000_0000, 0x9200_0100_0000_0000, 0xA900_0000_0000_0000, 0, M64, 0x8000_0000_0000_0000],
}
n = 0
for kind, addrs in SPACES.items():
    for addr in addrs:
        for count, bit in [(1, 0), (2, 7), (0, 3), (M64, 0x1_8000_0003)] if n % 2 == 0 else [(5, M64), (1, 9)]:
            rets = [bit, addr] if count >= 2 else [addr]
            add(Scenario(name="memory.describe_node_address.%s.%d" % (kind, n), function=0x3B324, args=(BUF + 0x300, count), ram=RAM, regs={"gp": GP}, ret_bits=0,
                         init=gp_init(-31392, -31400, -31280, -32216, -30624, -30616, -30608, -30600, -30592),
                         stubs={0x3D28C: Stub(ret=rets, args=1), 0x680CC: NODE_PRINT, 0x3B1E8: Stub(ret=0, args=2), 0x3B130: Stub(ret=0, args=3), 0x3AF1C: Stub(ret=0, args=2),
                                0x3ABF8: Stub(ret=0, args=1), 0x3ABD4: Stub(ret=0, args=1)},
                         note="a bit number popped first when the count is two or more, then the address; the CPU PROM text, the PROM and mapped windows, or the space of bits 63:40"))
            n += 1

# ---- 0x54e2c: do two bank lists differ
A_STR, B_STR = BUF + 0x100, BUF + 0x200
LISTS = [(b"", b""), (b"0", b"0"), (b"5", b"6"), (b"0123", b"3210"), (b"0123", b"321"), (b"0123", b"32105"), (b"0123", b"3215"), (b"01", b"0"), (b"0", b"01"),
         (b"7", b"7"), (b"0000", b"0"), (b"1100", b"0011"), (b"1234567", b"7654321"), (b"1234567", b"7654322"), (b"abc", b"cba"), (b"", b"0"), (b"0", b"")]
for i, (a, b) in enumerate(LISTS):
    add(Scenario(name="memory.bank_lists_differ.%d" % i, function=0x54E2C, args=(A_STR, B_STR), ram=RAM, real=(0x675A0, 0x57264),
                 init=[(A_STR, a + b"\0"), (B_STR, b + b"\0")],
                 note="1 for lengths that differ or a byte of the first list the second lacks (the second may hold more repeats), else 0"))

# ---- 0x54ebc: disable a bank
n = 0
for node, bank, local, reg in [(0, 0, 0, 0), (0, 1, 0, 0x0123_4567_89AB_CDEF), (5, 2, 0, M64), (0x7F, 3, 0, 1 << 58), (3, 4, 0, 0x0700_0000_0000_0000), (1, 5, 0, 0xFFFF_FFFF),
                               (2, 6, 0, 0x5555_5555_5555_5555), (4, 7, 0, 0xAAAA_AAAA_AAAA_AAAA), (1, 8, 0, M64), (1, 9, 0, 0), (0x40, M64, 0, M64),
                               (M64, 3, 5, M64), (M64, 6, 0x7F, 0x0F0F), (-(1 << 63) & M64, 1, 0x1_0003, 0x1111), (1 << 63, 0, 0xFFFF_8003, M64), (M64 - 1, 7, 2, 0),
                               (0x1_0000_0000, 2, 0, M64)]:
    sn = node - (1 << 64) if node >> 63 else node
    use = (local & 0xFFFF) - ((local & 0x8000) << 1) if sn < 0 else sn
    add(Scenario(name="memory.disable_bank.%d" % n, function=0x54EBC, args=(node, bank), ram=RAM, regs={"gp": GP}, ret_bits=0, init=gp_init(-32104),
                 dev={((0x9200_0000_01F8_0008 + (use << 33)) & M64): reg}, stubs={0x6B5D0: Stub(ret=local, args=0)},
                 note="a negative node asks 0x6b5d0 for this node's number (16 bits, signed); bit bank&1 of byte (bank>>1)&3 of the register at +8 is cleared and bits 58:56 set"))
    n += 1

# ---- 0x55a04: the directory memory error report
REC = BUF + 0x400
OUT = BUF + 0x800


def hex_stub(m, a):
    m.model.write(a[0], b"\0" if a[2] == 0x0BAD_0BAD_0BAD_0BAD else b"%016x\0" % a[2])
    return 0


def report_stub(rets):
    def view(m, a):
        sp = m.r(29)
        s = [int.from_bytes(bytes(m.model.read(sp + 8 * i, 8)), "big") for i in range(3)]
        return (a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], s[0], s[1], shown(m, s[2]))
    return Stub(ret=rets, args=8, view=view)


r = random.Random(5504)
CASES = [(0x9000_0001_C000_0000, 0xFFFF, 0xFFFF_0000, 0x1234_5678, 0x42, 0, 1, 2, 3, 0, 0),
         (0x1, 0, 0, 0, 0x9, 1, 0x7FFF_FFFF, 5, 0x10, 0x8000, 5),
         (0, M64, M64, M64, 0, 0, 0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF_FFFF, 0x7FFF, 0),
         (0x55, 0x0F0F_0F0F_0F0F_0F0F, M64, 0x0F0F_0F0F_0F0F_0F0F, 0x77, 0x8000_0000, 0x4000_0000, 0x7FFF_FFFF, 9, 0xFFFF, 1),
         (0x77, 0x10, 0x30, 0x20, 0x5, 7, 0, 0, 0, 5, 0)]
CASES.append((0, 0x0BAD_0BAD_0BAD_0BAD, M64, 0, 0, 0, 5, 6, 0, 2, 0))
for k in range(8):
    CASES.append(tuple(r.getrandbits(64) if i < 5 else r.getrandbits(32) if i < 10 else r.getrandbits(16) for i in range(11)))
for i, (a, w8, w16, w24, w32, w44, w48, w52, _w56, h56, _sel) in enumerate(CASES):
    node = h56 - ((h56 & 0x8000) << 1)
    regaddr = (0x9200_0000_01E1_0000 - 0x7FF8 + (node << 33)) & M64
    regval = [0, M64, 1 << 43, (1 << 59) - (1 << 43), 0x0123_4567_89AB_CDEF, 1 << 58][i % 6] if i < 6 else r.getrandbits(64)
    for j, ret in enumerate([5, -1 & M64]):
        if j == 1 and i % 3:
            continue
        add(Scenario(name="memory.print_directory_memory_error.%d.%d" % (i, j), function=0x55A04, args=(OUT, REC), ram=RAM, regs={"gp": GP}, init=gp_init(-28944, -32016) + [
            (REC, dword(a) + dword(w8) + dword(w16) + dword(w24) + dword(w32)), (REC + 44, word(w44) + word(w48) + word(w52) + (h56 & 0xFFFF).to_bytes(2, "big"))],
            dev={regaddr: regval},
            stubs={0x675F4: Stub(ret=hex_stub, args=3, view=lambda m, a: (a[1], a[2])),
                   0x55940: report_stub(ret), 0x5573C: Stub(ret=0, args=5)},
            note="the hex text of the expected XOR actual under the mask with zeros as dots, the kind from the word at +44, the node register's bits 58:43, doubled word at +48 and one more; "
                 "a negative print result is returned and ends the report, else the short location follows"))
