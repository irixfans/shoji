"""Package ip35-cpu-r8 of the IP35 PROM rebuild: register saves, parking and the monitor's register and TLB printers in ip35/prom/src/cpu.rs.

The register routines are hand assembly and retire SGI's count; 0x5e70 and the printers are Rust and retire fewer.
Callees are stubs; each print is logged with as many arguments as its format takes, so unused registers never differ.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

CODE = 0xC000_0000_1FC0_0000
POOL_A = CODE + 0x76FA8          # global pointer slot -31400
POOL_B = CODE + 0x6EFA8          # global pointer slot -31376
POOL_CONFIG = CODE + 0x7EFA8     # the Config printer's own base
TABLE = BUF + 0x2000 - 0xA1638   # global pointer slot -31384: the name table sits at +0xa1638
R = random.Random(0xC0F18)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def add_same(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


def slots(table):
    return [(GP + slot, dword(value)) for slot, value in table.items()]


PRINT, POP, READ_HI, READ_LO, TLB, READ_FP = 0x680CC, 0x3D28C, 0x5B90, 0x5BD0, 0x38838, 0x3E90
BASE = slots({-31392: CODE + PRINT, -31400: POOL_A, -31376: POOL_B, -31384: TABLE, -31280: CODE + POP, -31056: CODE + READ_HI,
              -31048: CODE + READ_LO, -31040: CODE + TLB, -30584: CODE + READ_FP})


def case(name, function, args, stubs, init=(), note="", same=False, **kw):
    regs = {"gp": GP, **kw.pop("regs", {})}
    scn = Scenario(name="cpu_r8." + name, function=function, args=args, ram=RAM, regs=regs, ret_bits=kw.pop("ret_bits", 0),
                   init=BASE + list(init), stubs=stubs, note=note, **kw)
    return add_same(scn) if same else add(scn)


def printer(table, pool, stack=0):
    """A print stub that logs as many arguments as the format at pool + key takes."""
    def view(m, a):
        k = a[0] - pool
        n = table.get(k, 1)
        out = (k,) + tuple(a[1:n + 1])
        if stack and k in stack:
            sp = m.r(29)
            raw = bytes(m.model.read(sp, 32))
            out += (int.from_bytes(raw[0:8], "big"),) + tuple(int.from_bytes(raw[o:o + 4], "big") for o in (12, 20, 28))
        return out
    return Stub(ret=0, args=8, view=view)


# ---- 0x41f8, 0x4224, 0x4250: saved-register stores and loads
PAT = [0x5A5A000000000000 | n for n in range(32)]
for i, (buf, regs) in enumerate([(BUF + 0x100, {}), (BUF + 0x108, {16: 0x1122334455667788, 30: M64}), (BUF + 0x200, {16: 0, 30: 1 << 63})]):
    names = {**{16 + k: R.getrandbits(64) for k in range(8)}, **regs}
    case("save_callee_regs.%d" % i, 0x41F8, (buf,), {}, same=True, init=[(buf - 8, dword(M64)), (buf + 72, dword(M64))],
         out=[(buf - 8, 88)], regs={"gp": GP, **names},
         note="s0 to s7 and s8 stored at +0 to +64, nothing else written")
for i, buf in enumerate((BUF + 0x300, BUF + 0x340)):
    case("load_callee_regs.%d" % i, 0x4224, (buf,), {}, same=True, init=[(buf + 8 * k, dword(R.getrandbits(64))) for k in range(10)],
         note="s0 to s7 and s8 loaded from +0 to +64, a write there unseen")
for i, buf in enumerate((BUF + 0x400, BUF + 0x408, BUF + 0x800)):
    case("save_other_regs.%d" % i, 0x4250, (buf,), {}, same=True,
         regs={"gp": GP, "at": R.getrandbits(64), "v0": R.getrandbits(64), "v1": M64, "k0": 0x1234, "k1": 1 << 63, "t0": 9, "t3": R.getrandbits(64),
               "t8": 5, "a1": R.getrandbits(64), "a7": R.getrandbits(64)},
         init=[(buf - 8, dword(M64)), (buf + 248, dword(M64))], out=[(buf - 8, 264)],
         note="29 registers stored at their number times 8; zero, a0 and ra are not, the doublewords either side untouched")

# ---- 0x5390, 0x5404, 0x5764: registers parked in floating-point registers and dumped
for i in range(3):
    vals = {n: R.getrandbits(64) for n in ("at", "v0", "v1", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "t0", "t1", "t2", "t3", "t8", "t9")}
    vals.update({16: M64, 17: 0, 18: R.getrandbits(64), 19: R.getrandbits(64), 20: 1 << 63, 21: 7})
    case("park_regs.%d" % i, 0x5390, (R.getrandbits(64), vals["a1"]), {}, same=True, fout=tuple(range(32)),
         regs={"gp": GP, **vals},
         note="23 general registers into $f6 to $f29 (not $f26), the others untouched")
for i in range(3):
    f = {"f%d" % n: R.getrandbits(64) for n in range(32)}
    case("unpark_regs.%d" % i, 0x5404, (), {}, same=True, regs={"gp": GP, **f}, fout=tuple(range(32)),
         note="$f6 to $f25, $f27 to $f29 read back into the general registers; v0 comes from $f10")
for i in range(4):
    f = {"f%d" % n: R.getrandbits(64) for n in range(32)}
    buf = BUF + 0x600 + 0x40 * i
    case("dump_parked_regs.%d" % i, 0x5764, (buf,), {}, same=True, regs={"gp": GP, "a3": R.getrandbits(64), 23: R.getrandbits(64), "k0": 3, "k1": M64, **f},
         cp0={(12, 0): R.getrandbits(32), (17, 0): R.getrandbits(32), (13, 0): R.getrandbits(32), (8, 0): R.getrandbits(64),
              (30, 0): R.getrandbits(64), (14, 0): R.getrandbits(64), (27, 0): R.getrandbits(32)},
         init=[(buf - 8, dword(M64)), (buf + 312, dword(M64))], out=[(buf - 8, 328)],
         note="40 doublewords: the general registers at their numbers (parked ones from $f), then seven coprocessor 0 registers at +256 to +304")

# ---- 0x5824: a call with gp changed
for i, (target, newgp, ret) in enumerate([(0x3A14, GP + 0x100, 5), (0x3A14, 0, M64), (0x3A20, M64, 1 << 40), (0x3A14, GP, 0)]):
    case("call_with_gp.%d" % i, 0x5824, (1, 2, 3, 4, CODE + target, newgp), {target: Stub(ret=ret, args=3, view=lambda m, a: (m.r(28),) + a)},
         same=True, ret_bits=64, note="the routine run with gp set to the sixth argument; gp, ra and the frame restored, its result returned")

# ---- 0x5dd8: a TLB entry for the node's flash window, written from the uncached alias
for i, node in enumerate((0, 1, 7, 0x7F, 0x1_0000_0003, M64)):
    case("enter_uncached_node.%d" % i, 0x5DD8, (node,), {0x5B30: Stub(ret=0, args=5)}, same=True, budget=1000,
         note="a jump through the uncached alias, one TLB entry write (index 59) with words from the node shifted up 33 bits, a return through the mapped alias")

# ---- 0x5e70: the address in the uncached window when the ASID is 1
for i, (asid, addr) in enumerate([(1, 0x1234), (0, 0x1234), (2, 0x80000000), (0x101, 0x1000), (0xFFFFFFFFFFFFFF01, 0x9000000000000000), (0x1FF, M64), (0x100, 5)]):
    case("uncached_if_asid1.%d" % i, 0x5E70, (addr,), {}, regs={"gp": GP}, ret_bits=64, cp0={(10, 0): asid},
         note="bits 7:0 of EntryHi compared with 1; the address or'd with 0xffffffffa0000000 only then")

# ---- 0x1dc74: the Config register's fields
CONFIG_FORMATS = {24784: 1, 24808: 1, 24832: 1, 24864: 1, 24896: 1, 24928: 2, 24960: 2, 24992: 1, 25016: 1, 25040: 2, 25072: 2, 25104: 1, 25128: 1, 25160: 1, 25192: 1}
CONFIGS = [0, M64, 0x9000000018000060, (5 << 9) | (3 << 16) | (6 << 19), (1 << 13) | (1 << 22) | (9 << 25), 0xFFFF_FFFF_8000_0000, 7 << 16, 0x1234_5678_9ABC_DEF0,
           (0xF << 9) | (7 << 19) | (1 << 30) | (1 << 31)]
for i, config in enumerate(CONFIGS):
    for brief in (0, 1):
        case("print_config_fields.%d.%d" % (i, brief), 0x1DC74, (config, brief), {PRINT: printer(CONFIG_FORMATS, POOL_CONFIG)},
             note="one line per field; bit 13 picks 16 or 32, the size field 1 << (n - 1) as a 32-bit shift, the last three lines only with brief zero")

# ---- 0x38838, 0x38948: TLB entry printers
TLB_FORMATS = {11624: 3, 11664: 7, 11728: 0}
for i, (hi, lo0, lo1) in enumerate([(0, 0, 0), (0xFFFFFFFFFFFFFFFF, 0xFFFFFFFFFFFFFFFF, M64), (0x12345678_9ABC_D0A5, 0x7, 0x0), (0x2000 | 0x1F, 0x2, 0x4),
                                    (0xC000000000004001, 0x1, 0x3F), (0xFFFFFFFF_FFFFE0FF, 0x4 | (0x123456 << 6), 0x2 | (0x654321 << 6))]):
    case("print_tlb_entry.%d" % i, 0x38838, (R.choice([0, 5, 63]),),
         {READ_HI: Stub(ret=hi, args=1, view=lambda m, a: (a[0],)), READ_LO: Stub(ret=lambda m, a: lo0 if a[1] == 0 else lo1, args=2),
          PRINT: printer(TLB_FORMATS, POOL_B, stack={11664})},
         note="EntryHi and both EntryLo words, then ASID, VPN, frame numbers and D, V, G as letters or spaces")
for i, slot in enumerate([0, 1, 33, 63, 64, 65, 1 << 40, M64, 1 << 63, (1 << 63) | 5]):
    case("print_tlb_slot.%d" % i, 0x38948, (slot,), {TLB: Stub(ret=0, args=1), PRINT: printer(TLB_FORMATS, POOL_B)},
         note="one slot below 64 printed; all 64 for a negative number; 64 or more only a message")

# ---- 0x3b5c0: the floating-point register display
FP_FORMATS = {1216: 0, 1264: 2, 1280: 4}
for i, (one, n) in enumerate([(1, 0), (1, 5), (1, 31), (1, 32), (1, 1 << 40), (1, M64), (0, 9), (2, 3)]):
    case("print_fp_registers.%d" % i, 0x3B5C0, (BUF + 0x40, one),
         {POP: Stub(ret=n, args=1, view=lambda m, a: (a[0] - BUF,)), READ_FP: Stub(ret=lambda m, a: (a[0] * 0x1111_2222_3333) & M64 ^ 5, args=1),
          PRINT: printer(FP_FORMATS, POOL_A)},
         note="one register number popped and printed with its value, or a message at 32 and above; none popped, all 32 two to a line")

# ---- 0x3bc18, 0x3bcd4: the general register display
SET = BUF + 0x500
PTR = BUF + 0x480
NAMES = BUF + 0x2000
REG_FORMATS = {1072: 6, 1056: 3, 1024: 0}
REG_INIT = [(PTR, dword(SET))] + [(SET + 8 * k, dword(R.getrandbits(64))) for k in range(32)] + [(NAMES + 8 * k, dword(CODE + 0x70000 + 8 * k)) for k in range(34)]
for i in range(3):
    case("print_general_registers.%d" % i, 0x3BC18, (PTR,), {PRINT: printer(REG_FORMATS, POOL_A)}, init=REG_INIT + [(SET + 8 * k, dword(R.getrandbits(64))) for k in range(32)],
         note="16 lines of two registers, each number, name and value")
for i, (n, pop) in enumerate([(0, 0), (5, 0), (31, 0), (32, 0), (33, 0), (1 << 40, 0), (M64, 4), (M64, 32), (M64, 33), (M64, M64 - 1)]):
    case("print_general_register.%d" % i, 0x3BCD4, (PTR, n), {POP: Stub(ret=pop, args=1, view=lambda m, a: (a[0] - BUF,)), PRINT: printer(REG_FORMATS, POOL_A)},
         init=REG_INIT, note="the number or one popped when -1; 32 shows register 31; above 32 a message")
