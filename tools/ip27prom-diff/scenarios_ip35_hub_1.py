"""Package hub-1 of the IP35 PROM rebuild: ten hub routines in ip35/prom/src/hub.rs.

Rebuilt routines retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees are
stubs, except the string routines that 0x35760 builds its variable names with.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, COUNTER, CPU_NUM, GP, M64, RAM, dword, mix, word

NODE_BASE = 0x9200000001C00000      # node n's register window at +(n << 33)
PI_BASE = 0x9200000001800000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def cstr(m, p):
    """The zero-terminated text at `p`, so a stub logs a frame buffer by its contents and not its address."""
    out = bytearray()
    while len(out) < 64:
        b = m.model.read(p + len(out), 1)[0]
        if not b:
            break
        out.append(b)
    return bytes(out)


# ---- 0x42cc: bits 23:12 of the counter register, CP0 Random's low 6 bits above them, exclusive-or the real-time counter
RAND_REG = 0x92000000017A0000
for i, (reg, rnd, cnt) in enumerate([(0, 0, 0), (M64, 0x3F, M64), (0x123456789ABCDEF0, 0x15, 0x0FEDCBA987654321), (0x1000, 0xFFFFFFC1, 1),
                                     (0xFFF000, 0x40, 0x55AA), (1 << 63, 0x80000007, 1 << 63)]):
    add(Scenario(name="hub1.random_mix.%d" % i, function=0x42CC, dev={RAND_REG: reg, COUNTER: cnt}, cp0={(1, 0): rnd},
                 note="register bits 23:12 or-ed with Random's low 6 bits shifted up 12, then exclusive-or the counter"))

# ---- 0x4438: the node number in bits 38:32 of a local register and the CPU number register, handed on to 0x43f0
for i, (reg, cpu) in enumerate([(0, 0), (0x7F << 32, 3), (0xFF << 32, 1), (0x12_3456_789A, 0xFFFF), (M64, M64), (0x5 << 32 | 0xFFFFFFFF, 2)]):
    add(Scenario(name="hub1.local_block_addr.%d" % i, function=0x4438, dev={0x9200000001600000: reg, CPU_NUM: cpu},
                 stubs={0x43F0: Stub(ret=0x1111_2222_3333_4444 + i, args=2)},
                 note="0x43f0 gets the node number (7 bits) and the CPU number register, and its answer comes back"))

# ---- 0x1728c: all-ones low word stored at +504 of the node's window
for i, node in enumerate([0, 1, 5, 0x7F, 0x80, M64, 1 << 31, (1 << 31) + 3]):
    add(Scenario(name="hub1.set_node_word_ones.%d" % i, function=0x1728C, args=(node,), ret_bits=0,
                 note="0xffffffff stored as a doubleword at the node window plus 504; the node number is shifted left 33"))

# ---- 0x58218: bit 8 set in the doubleword at +296, written twice with a wait after each
for i, (node, v) in enumerate([(0, 0), (1, M64), (3, 0x100), (0x7F, 0x1234_5678_9ABC_DEF0), (M64, 0x80)]):
    add(Scenario(name="hub1.set_node_link_bit8.%d" % i, function=0x58218, args=(node,), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 32432, dword(NODE_BASE))], dev={(NODE_BASE + (node << 33) + 296) & M64: v},
                 stubs={0x40E0: Stub(ret=0, args=1)},
                 note="the value read with bit 8 set is written twice, 10000 counts waited after each"))

# ---- 0x3999c: the processor interface register address, or the message for one outside the window
PI_MASK = 0xFFFFFF01FFC00000
MSG = BUF + 0x2000
for i, (off, node, second) in enumerate([(0x1000, 0, 0), (0x1000, 0, 1), (0x20, 5, 0), (0x3F_FFFF, 0x7F, 1), (0x40_0000, 0, 0), (0x40_0000, 1, 7),
                                         (0x0, 0x80, 0), (0x8, 0x80, 1), (1 << 40, 0, 0), (0x123, 2, 0xFFFF_FFFF_0000_0001), (M64, 0, 0)]):
    add(Scenario(name="hub1.check_pi_register.%d" % i, function=0x3999C, args=(off, node, second), ram=RAM, regs={"gp": GP},
                 init=[(GP - 32680, dword(PI_BASE)), (GP - 32296, dword(PI_MASK)), (GP - 31400, dword(MSG)), (GP - 31392, dword(0xC00000001FC680CC))],
                 stubs={0x680CC: Stub(ret=0, args=2)},
                 note="the sum inside the window comes back (0x200000 more for a non-zero `second`); outside it the message is printed and the sum comes back"))

# ---- 0x172b4: the eight table entries of a node, those valid with the key's tag cleared and flushed
WIN = lambda node: (NODE_BASE + (node << 33)) & M64


def entry(valid, tag, junk=0):
    return (valid << 63) | (tag << 24) | (junk & ~((1 << 63) | (0xFF << 24)) & M64)


rng = random.Random(7)
for i, (node, key, tags, flush) in enumerate([
        (0, 5, [5, 5, 5, 5, 5, 5, 5, 5], [0x10, 0]), (1, 5, [0, 1, 2, 3, 4, 5, 6, 7], [0x10, 0x10, 0x10, 0]), (2, 0xFF, [0xFF, 0, 0xFF, 1, 0xFE, 0xFF, 2, 0xFF], [0]),
        (3, 0, [0] * 8, [0x10, 0]), (0x7F, 0x80, [0x80, 0x7F, 0x80, 0x00, 0x81, 0x80, 0x01, 0x80], [0x10, 0x10, 0])]):
    dev = {WIN(node) + 776 + 8 * k: entry(1 if (k + i) % 3 != 1 else 0, t, rng.getrandbits(64)) for k, t in enumerate(tags)}
    dev[WIN(node) + 904] = flush
    add(Scenario(name="hub1.clear_node_entries_with_tag.%d" % i, function=0x172B4, args=(node, key), ret_bits=0, dev=dev, budget=2000,
                 note="valid entries whose bits 31:24 equal the key are zeroed, their index with bit 4 is written at +904 and bit 4 polled until clear"))
add(Scenario(name="hub1.clear_node_entries_with_tag.high", function=0x172B4, args=(1, 0x1_05), ret_bits=0, budget=2000,
             dev={WIN(1) + 776 + 8 * k: entry(1, 5 if k == 4 else 6) for k in range(8)} | {WIN(1) + 904: [0]},
             note="the key is compared whole: a key above 8 bits matches nothing"))

# ---- 0x2c1ec: poll the pending register of the running processor's interrupt block until it reads zero
for i, (node, cpu, pend) in enumerate([
        (0, 0, [0]), (0, 1, [0]), (0, 2, [0]), (0, 3, [0]), (1, 0, [1, 0]), (1, 1, [1, 0]), (1, 2, [3, 1, 0]), (1, 3, [3, 1, 0]), (2, 4, [7, 7, 0]),
        (0x8001, 1, [9, 0]), (0xFFFF, 2, [4, 0]), (0x12, 0x103, [4, 4, 4, 0]), (5, 0xFFFF, [1, 2, 0])]):
    base = (PI_BASE + (((node & 0xFFFF) ^ 0x8000) - 0x8000 << 33)) & M64
    if cpu & 2:
        base += 0x200000
    pending = base + (0x450 if cpu & 1 else 0x430)
    add(Scenario(name="hub1.drain_pending_bits.%d" % i, function=0x2C1EC, ret_bits=0, ram=RAM, regs={"gp": GP}, budget=5000,
                 init=[(GP - 32680, dword(PI_BASE))], dev={pending: pend}, dev_default=lambda m, a, w, s=i: mix(s, a, w),
                 stubs={0x6B5D0: Stub(ret=node, args=0), 0x17268: Stub(ret=cpu, args=0)},
                 note="bit 0 of the CPU number picks the pending register, bit 1 the second block; ones are written until it reads zero"))

# ---- 0xb700: the hub register blocks of a node into a record
REC = BUF + 0x1000
CTX = BUF + 0x3000
BLOCKS = {0x63810: 2, 0x636B0: 2, 0x63598: 2, 0x634C0: 2, 0x632C0: 2, 0x63114: 2, 0x633C4: 2, 0x58948: 3}
for i, (node, flag, cpu, w1268) in enumerate([
        (M64, 0, 0, 0), (M64, 1, 2, 0x1234), (M64, 0, 3, 0xFFFFFFF0), (M64, 1, 1, 0x80000000), (0, 0, 0, 5), (3, 1, 0, 0x7FFFFFFF),
        (0x7F, 0, 2, 0x100), (0x20, 1, 0, 0xFFFFFFFF), (0xFFFF_FFFF, 0, 2, 3)]):
    add(Scenario(name="hub1.read_hub_blocks.%d" % i, function=0xB700, args=(node, REC, CTX), ret_bits=0, ram=RAM,
                 init=[(CTX + 12, word(flag)), (REC + 1268, word(w1268))], dev={CPU_NUM: cpu},
                 stubs={a: Stub(ret=0, args=n) for a, n in BLOCKS.items()},
                 note="the local block (or its second block when bit 1 of the CPU number register is set) or the node's two blocks, then five more blocks and the counters"))

# ---- 0x35760: the PLL statistics table, the numbers read from variables by name


def var_lookup(totals, warns, disables):
    def f(m, a):
        name = cstr(m, a[1])
        letter = name[-1:]
        k = b"ABCD".find(letter)
        if name.startswith(b"PLLTotal"):
            text = totals[k]
        elif name.startswith(b"PLLWARCnt"):
            text = warns[k]
        else:
            text = disables[k]
        if text is not None:
            m.model.write(a[2], text + b"\0")
        return 0
    return f


def frame_view(m, a):
    """The arguments the format takes, a frame buffer by its text: the registers after them hold whatever the caller left."""
    args = a[:1 + cstr(m, a[0]).count(b"%")]
    return tuple(cstr(m, v) if v >= STACK_TOP - STACK_SIZE else v for v in args)


for i, (totals, warns, disables) in enumerate([
        ([b"0"] * 4, [b"0"] * 4, [None] * 4),
        ([b"12", b"345", b"6789", b"-1"], [b"1", b"22", b"x3", b"40"], [None, b"1", None, b"yes"]),
        ([None, b"7", None, b"77"], [None] * 4, [b"0", b"0", b"1", None]),
        ([b"2147483647", b"4294967296", b"  9", b"9z"], [b"-5", b"", b"0", b"1"], [b"", None, b"x", b"disabled"])]):
    add(Scenario(name="hub1.report_pll_status.%d" % i, function=0x35760, ret_bits=0, budget=20000,
                 real=(0x675C8, 0x675A0, 0x64198, 0x58948, 0x67518),
                 stubs={0x680CC: Stub(ret=0, args=6, view=frame_view), 0x6B5D0: Stub(ret=0x42 + i, args=0),
                        0x697EC: Stub(ret=var_lookup(totals, warns, disables), args=5, view=lambda m, a: (a[0], cstr(m, a[1]), a[3], a[4]))},
                 note="four rows A to D: the total and warning counts parsed from the variables and ENABLED or DISABLED by the disable variable's first byte"))

def format_view(m, a):
    """Only the arguments the format takes: the registers after them hold whatever the caller left."""
    return a[:2 + cstr(m, a[1]).count(b"%")]


# ---- 0x15b0c: a directory entry printed in the premium or standard layout
rng = random.Random(15)
ENTRIES = []
for premium in (0, 1):
    for kind in range(4):
        for k in range(10):
            w = rng.getrandbits(64) & ~3 | kind
            if k == 0:
                w |= 1 << 39 | 1 << 23
            elif k == 1:
                w &= ~(1 << 39 | 1 << 23)
            elif k == 2:
                w = kind | (7 << 2)
            elif k == 3:
                w = M64 & ~3 | kind
            ENTRIES.append((premium, w))
for i, (premium, w) in enumerate(ENTRIES):
    add(Scenario(name="hub1.print_directory_entry.%d" % i, function=0x15B0C, args=(BUF + 0x3800, premium, w), ret_bits=0, ram=RAM,
                 stubs={0x675F4: Stub(ret=0, args=8, view=format_view)},
                 note="premium or standard layout by bits 1:0 and the flag bits; the state name from the table, the fields as the format takes them"))
for i, w in enumerate([0, 2, 1, 3, 1 | 5 << 2, 1 | 6 << 2, 1 | 7 << 2, 1 | 3 << 2]):
    add(Scenario(name="hub1.print_directory_entry.state%d" % i, function=0x15B0C, args=(BUF + 0x3800, i & 1, w), ret_bits=0, ram=RAM,
                 stubs={0x675F4: Stub(ret=0, args=8, view=format_view)}, note="the state index for each low-bit pattern, including bits 4:2 above 5 for layout 1"))
