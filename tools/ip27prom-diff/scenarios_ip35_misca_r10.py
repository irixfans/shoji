"""Package ip35-misca-r10 of the IP35 PROM rebuild: seven routines in cache.rs (0x38a08), reset.rs (0x2dbec, 0x50c34),
memory.rs (0x56d94), klconfig.rs (0x60510), environment.rs (0x68784) and decompress.rs (0x2fd9c).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. 0x68784
reaches timed waits (0x40e0, a stub here); its count differs from SGI's and that is flagged in the commit. Callees are
stubs and a stack address is shown as "stk", because the two frames differ by design.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
POOL = 0xC000_0000_1FC7_6FA8
KSEG = 0x9600_0000_0000_0000
R = random.Random(0x1135)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def stk(x):
    return "stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x


def gp_slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


def gp_values(table):
    return [(GP + slot, dword(v)) for slot, v in table.items()]


# ---- 0x38a08: the flush-by-index command: clears the TLB with no argument, else says it is not implemented and pops one value
POP, PRINT, TLB = 0x3D28C, 0x680CC, 0x5C20
for i, (dev, argc) in enumerate([(BUF + 0x100, 0), (BUF + 0x100, 1), (M64, 2), (0, 0x100000000), (0x1234, M64)]):
    add(Scenario(name="misca_r10.flush_by_index.%d" % i, function=0x38A08, args=(dev, argc), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=gp_slots({-31392: PRINT, -31280: POP, -31024: TLB}) + [(GP - 31400, dword(POOL))],
                 stubs={POP: Stub(ret=0, args=1, view=lambda m, a: (a[0],)), PRINT: Stub(ret=0, args=1, view=lambda m, a: (a[0],)), TLB: Stub(ret=0, args=0)},
                 note="argc zero reaches the TLB clear with nothing else; else the not-implemented text and one pop of the same device argument"))

# ---- 0x60510: an entry of a node's table cleared: the tag word, a zero, all ones, a zero
TAG = 0x0048414D4D455201
for i, (node, index, start, stride) in enumerate([(0, 0, 0x1000, 0x40), (1, 3, 0x2000, 0x80), (5, 7, 0xFFFFFFFFF0, 0x10), (0x7F, 1, 0x10_0000, 0x1_0000),
                                                  (2, 0xFFFF, 0x120, 0x1_0000_0008), (3, 0, M64 - 7, 5), (0, 2, 0, 0)]):
    tbl = ((node << 33) + KSEG) & M64 | 0x2000
    add(Scenario(name="misca_r10.init_table_entry.%d" % i, function=0x60510, args=(node, index), regs={"gp": GP}, ret_bits=0, ram=RAM,
                 init=gp_values({-31720: TAG}), dev={tbl + 0x88: start, tbl + 0xA8: stride}, dev_default=lambda m, a, w: 0,
                 note="the entry at start plus index strides, masked to 40 bits, and its four doublewords"))

# ---- 0x2dbec: the address a trapped load or store used
CTX = BUF + 0x3000
CODE = BUF + 0x4000
SETJMP, RESTORE = 0x6B934, 0x6B99C


def saved(m, a):
    m.model.write(a[1], dword(0x5A5A0000_1234))
    return 0


for i, (fault, cause, word_at, regs, epc_at) in enumerate([
        (0, 0, 0x8C650010, {5: 0x1000}, 0),                 # lw $5-based: base register 5, offset 16
        (0, 1 << 31, 0xAC84FFF0, {4: 0x2000}, 4),           # delay slot: EPC + 4, negative offset, base register 4
        (0, 0, 0x24650010, {5: 0x1000}, 0),                 # opcode below 26: nothing
        (0, 0, 0x6BE20008, {31: M64}, 0),                   # opcode 26 or above: base register 31 plus 8
        (1, 0, 0x8C650010, {5: 0x1000}, 0),                 # the read of the instruction faulted
        (0, 1 << 31, 0xFCA20000, {5: 0x7FFFFFFFFFFFFFF0}, 4),
        (0, (1 << 31) | 0x7FFF, 0xDC030000, {0: 0x77}, 0)]):
    init = [(CTX, bytes(272 + 8)), (CODE, word(word_at) + word(word_at) + word(0))]
    init += [(CTX + 8 * r, dword(v)) for r, v in regs.items()]
    init += [(CTX + 264, dword(cause)), (CTX + 272, dword(CODE + epc_at - (4 if cause >> 31 & 1 else 0)))]
    add(Scenario(name="misca_r10.trap_address.%d" % i, function=0x2DBEC, args=(CTX,), ram=RAM, init=init,
                 stubs={SETJMP: Stub(ret=fault, args=2, view=lambda m, a: (stk(a[0]), stk(a[1]))),
                        RESTORE: Stub(ret=0, args=1, view=lambda m, a: (a[0],))},
                 note="the instruction at EPC (+4 in a delay slot) decoded under the fault catcher, register rs plus the signed offset; 0 for a low opcode or a fault"))

# ---- 0x50c34: this processor's slice bit cleared in the enable register, then reported
CPU_ENABLE = 0x9200000001400150
SLICE_REG = 0x9200000001000020
for i, (slice_, enable) in enumerate([(0, M64), (1, 0xF0), (2, 0), (3, 0x55AA55AA), (27, M64), (28, M64), (31, 0xFFFFFFFF80000000), (35, 0x12345678)]):
    add(Scenario(name="misca_r10.disable_local_cpu_permanently.%d" % i, function=0x50C34, ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=gp_values({-32072: CPU_ENABLE, -32688: SLICE_REG, -28944: POOL}), dev={SLICE_REG: slice_, CPU_ENABLE: enable},
                 stubs={0x680CC: Stub(ret=0, args=1, view=lambda m, a: (a[0],)), 0x6B5D0: Stub(ret=9, args=0), 0x6B530: Stub(ret=3, args=0),
                        0x50BE4: Stub(ret=0, args=2)},
                 note="the 32-bit shifted bit 0x10 << slice cleared (wrapping past 28), the text, then the local byte and slice number handed on"))

# ---- 0x56d94: bank 0 swapped with another bank
BANK_REG, MODULE_REG = 0x9200000001F80000, 0x9200000001E10000
for i, (node, bank, old, mod) in enumerate([(0, 1, 0, 0x1234), (1, 3, M64, 0xFFFF), (3, 0, 0x0123456789ABCDEF, 0x8000), (2, 0xFFFF, 0xF0F0F0F0F0F0F0F0, 7),
                                            (0x7F, 2, 0x0000000300000000, 0), (5, 0x1_0000_0001, 0x7FFFFFFFFFFFFFFF, 0xA5A5)]):
    reg = BANK_REG + (node << 33) + 8
    mreg = MODULE_REG + (node << 33) - 0x7FF8
    add(Scenario(name="misca_r10.swap_banks.%d" % i, function=0x56D94, args=(node, bank), ram=RAM, regs={"gp": GP},
                 init=gp_values({-32104: BANK_REG, -32016: MODULE_REG, -32008: 0xFFFFFFFCFFFFFFFF, -28944: POOL}),
                 dev={reg: old, mreg: mod << 43}, dev_default=lambda m, a, w: 0,
                 stubs={0x680CC: Stub(ret=0, args=4, view=lambda m, a: a[:4])},
                 note="the module from bits 58:43, the report, then the bank register's old value with bits 33:32 cleared, the bank in 63:32 and 7 in 58:56"))

# ---- 0x68784: the processor disable variables
SLOT = 0x9200000001000108
for i, (slice_, vals, left, pair) in enumerate([
        (0, (0, -1, -1, -1), 0, 0), (1, (-1, 5, -1, -1), 1, 1), (2, (-1, -1, 0, -1), 0, 0), (3, (-1, -1, -1, 9), 2, 1),
        (1, (3, -1, 4, 5), 0, 0), (4, (0, 0, 0, 0), 0, 0), (2, (1, 1, -1, 1), 3, 1), (3, (-1, -1, -1, -1), 0, 0), (0, (-1, 0, 0, 0), 0, 0)]):
    add(Scenario(name="misca_r10.read_disable_variables.%d" % i, function=0x68784, ram=RAM, regs={"gp": GP}, ret_bits=0,
                 dev={0x9200000001000020: pair, 0x9200000001400150: M64}, dev_default=lambda m, a, w: 0,
                 stubs={0x6B530: Stub(ret=slice_, args=0), 0x6B5D0: Stub(ret=7, args=0),
                        0x697EC: Stub(ret=[v & M64 for v in vals], args=5, view=lambda m, a: (a[0], a[1], stk(a[2]), a[3], a[4])),
                        0x68FE0: Stub(ret=0, args=0), 0x40E0: Stub(ret=0, args=1, view=lambda m, a: (a[0],)),
                        0x6B54C: Stub(ret=0, args=1, view=lambda m, a: (a[0],)), 0x647C8: Stub(ret=left, args=0)},
                 note="four named reads; only the variable of this slice not negative waits, stores 0x9a, clears the slice bit and zeroes registers by the count left"))

# ---- 0x2fd9c: a section copied or inflated, then its byte sum checked
G = 0xC000_0000_1FD6_86A8
TABLE = BUF + 0x4000
SRC = BUF + 0x6000
DST = BUF + 0x7000
MARK = 0xC0DE0000
CASES = [("stored", 0, 0, 0, 0x21, 0x21), ("stored_given", 0, SRC, DST, 0x10, 0x10), ("stored_bad_sum", 0, 0, 0, 0x21, 0x99),
         ("inflate", 3, 0, 0, 100, 100), ("inflate_given", 3, SRC + 8, DST + 8, 100, 7), ("unknown_method", 5, 0, 0, 8, 8), ("method_with_high_bits", 0xB, 0, 0, 8, 8)]
for i, (name, method, src, dst, size, want) in enumerate(CASES):
    ent = TABLE + 2 * 128
    init = [(TABLE, bytes(0x400)), (ent + 0x90, dword(method)), (ent + 0x98, dword(0x300)), (ent + 0xA8, dword(DST)),
            (ent + 0xB0, dword(size)), (ent + 0xC0, dword(want))]
    for fail in (0, 1):
        if fail and method != 3:
            continue
        got = (M64 - 2) if fail else 0
        add(Scenario(name="misca_r10.copy_in_and_verify.%s.%d" % (name, fail), function=0x2FD9C, args=(TABLE, 2, src, dst, 0x1111, 0x1_0000_0003), ram=RAM + [(G + 23300, G + 23400)],
                     init=init, out=[(G + 23312, 32)],
                     stubs={0x64BE8: Stub(ret=0, args=3, view=lambda m, a: (stk(a[0]), a[1], a[2])),
                            0x2F974: Stub(ret=got, args=4, view=lambda m, a: a[:4]), 0x2F864: Stub(ret=POOL + 0x100, args=1, view=lambda m, a: (a[0],)),
                            0x2F744: Stub(ret=0x21, args=2, view=lambda m, a: a[:2]), 0x680CC: Stub(ret=0, args=3, view=lambda m, a: a[:3] if a[0] == WINDOW + 0x74F18 else a[:1])},
                     note="source and destination defaulted from the entry when zero; stored copy in doublewords or inflate (error text on failure); the sum checked"))
