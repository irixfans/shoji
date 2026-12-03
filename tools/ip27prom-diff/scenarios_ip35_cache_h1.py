"""Package ip35-cache-h1 of the IP35 PROM rebuild: the cache routines left from earlier rounds (0x35fd4, 0x38744, 0x5010, 0x56f0).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; each print is logged with as many arguments as its format takes, so unused registers never differ.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
A = WINDOW + 0x76FA8
B = WINDOW + 0x6EFA8
TABLE = WINDOW + 0x8A958
MODULE_REG = 0x9200000001608008
R = random.Random(0x35FD4)

FORMATS = {A + 18492: 0, A + 25696: 2, A + 25168: 2, A + 25200: 3, B + 1092: 0, A + 25824: 1, A + 25880: 5, A + 25248: 1, A + 25936: 1, A + 25960: 1}
PRINT, CPU, IDREAD, NOTE, DSIZE, DSET, DALL = 0x680CC, 0x6B530, 0x3A20, 0x37C5C, 0x2B34, 0x3868C, 0x38744
STATUS, BLOCK = BUF + 0x2000, BUF + 0x3000
OUT = (BLOCK + 30056, 20)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def slots(table):
    return [(GP + slot, dword(value if value > 0xFFFFFFFF else WINDOW + value)) for slot, value in table.items()]


def printed(m, a):
    return tuple(a[:1 + FORMATS[a[0]]]) if a[0] in FORMATS else tuple(a[:8])


# ---- 0x35fd4: the secondary cache data failure report
BASE = slots({-31392: PRINT, -31400: A, -31376: B, -31384: TABLE, -32488: MODULE_REG, -31424: CPU, -31408: IDREAD, -31368: NOTE,
              -32624: STATUS, -31416: BLOCK})
FLAGS_ALL = (0, 1, 2, 3, 4, 5, 6, 7)
for i in range(18):
    index = R.choice((0x1000, 0x1008, 0x2345678, 0xFFFFFFFF, R.getrandbits(40)))
    index = (index & ~8) | (8 if i % 2 else 0)
    want = R.getrandbits(64)
    got = want ^ (R.getrandbits(64) if i % 5 else 0)
    chk_w, chk_g = R.getrandbits(11), R.getrandbits(11)
    flags = FLAGS_ALL[i % 8] | (R.getrandbits(8) << 3 if i > 11 else 0)
    status = (0x8000, 0x4000, 0x1234, 0xFFFF, 0, 0x0F000)[i % 6]
    ids = ([0x0E30, 0x0E3F, 0xFFFFFFFFFFFF0E30, 0x0E20], [0x0F00, 0x0E00, 0x1F00, 0xFFFFFFFFFFFF0F00, 0xFFFFFFFF80000F00])[(i // 2) % 2]
    ids = [R.choice(ids), R.choice(ids)]
    rec = (dword(index) + dword(want) + dword(chk_w) + dword(got) + dword(chk_g) + dword(R.getrandbits(64)) + word(R.randrange(0, 12)) + word(flags))
    add(Scenario(name="cache_h1.report_scache_data_failure.%d" % i, function=0x35FD4, args=(BUF + 0x4000,), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=BASE + [(BUF + 0x4000, rec), (STATUS, dword(status)), (BLOCK + 30056, word(R.getrandbits(32)) * 3 + word(R.getrandbits(32)))],
                 dev={MODULE_REG: R.choice([0, M64, 0x1234 << 43, 0x8000 << 43, R.getrandbits(64)])}, out=[OUT],
                 stubs={PRINT: Stub(ret=0, args=7, view=printed), CPU: Stub(ret=R.choice([0, 1, 3]), args=0),
                        IDREAD: Stub(ret=ids, args=0), NOTE: Stub(ret=0, args=2)},
                 note="the status word picks which pair of words records the CPU type; the three flags select the failing parts shown; "
                      "bit 3 of the index swaps the halves of each row; one line per set bit of the three differences"))

# ---- 0x38744: every set of the primary data cache
for i, (size, flag) in enumerate([(0x8000, 1), (0x8000, 0), (0x40, 1), (0x3F, 1), (0, 1), (0xFFFFFFFF80000000, 1), (0xFFFFFFFF80000040, 0), (0x100, 1), (0x2000, 5)]):
    add(Scenario(name="cache_h1.print_dcache_all_sets.%d" % i, function=DALL, args=(flag,), ram=RAM, regs={"gp": GP}, ret_bits=0, budget=2000000,
                 init=slots({-31232: DSIZE, -31080: DSET}),
                 stubs={DSIZE: Stub(ret=size, args=0), DSET: Stub(ret=0, args=3, view=lambda m, a: (a[0], a[1], a[2]))},
                 note="size over 32 over 2 sets, the size signed 32 bits; both ways of each with the flag; none for a size under 64"))

# ---- 0x5010 and 0x56f0: the stack set-up, which moves $sp; the stubs log it
CPUNUM, TABLE0, NODEREG = 0x9200000001000020, 0x90000000100000C0, 0x9200000001600000
MAP, ICLR, DCLR, SCLR, TAGS, SETF5, SETUP, NEXT = 0x5C54, 0x2EF0, 0x2F80, 0x2FFC, 0x30E8, 0x3AC8, 0x68F48, 0x43D70
SP = 29


def logs_sp(args):
    return Stub(ret=0, args=args, view=lambda m, a: (*a[:args], m.r(SP)))


def fregs():
    return {"f%d" % n: R.getrandbits(64) for n in (0, 5, 6)}


for i, (cpu, node, f) in enumerate([(0, 0, None), (1, 0xFF00000000, None), (3, 0x1234_5678_9ABC_DEF0, None), (0x1F, M64, None), (0, 0xFF_0000_0000, None),
                                    (2, 0x00FF_FFFF_FFFF, None), (5, R.getrandbits(64), None), (4, R.getrandbits(64), None)]):
    f = fregs()
    add(Scenario(name="cache_h1.set_up_cached_stack.%d" % i, function=0x5010, args=(), ram=RAM, ret_bits=0, regs=dict(f),
                 dev={CPUNUM: cpu, NODEREG: node}, fout=(0, 5, 6),
                 stubs={MAP: Stub(ret=0, args=0), ICLR: Stub(ret=0, args=0), DCLR: Stub(ret=0, args=0),
                        TAGS: logs_sp(3), SETF5: logs_sp(1), SETUP: logs_sp(2)},
                 note="progress codes 0xa, 0xb and 0x2a stored at the table entry the processor number picks; $f6 bit 4 cleared, $f0 bit 1 set and bit 18 cleared; "
                      "the stack and 0x68f48's node argument as the register gives them"))

for i, (top, node) in enumerate([(0xA800000000200000, 0), (0xA8000000003FF000, 0xFF00000000), (0x1000, 0x1234_5678_9ABC_DEF0), (0x800, M64), (M64, 0xFF_0000_0000),
                                 (0xFFFFFFFFA0010000, R.getrandbits(64)), (R.getrandbits(64), R.getrandbits(64))]):
    add(Scenario(name="cache_h1.switch_stack_and_continue.%d" % i, function=0x56F0, args=(top,), ram=RAM, ret_bits=0, dev={NODEREG: node}, fout=(5,),
                 regs={"f5": R.getrandbits(64)},
                 stubs={ICLR: Stub(ret=0, args=0), DCLR: Stub(ret=0, args=0), SCLR: Stub(ret=0, args=0), SETF5: logs_sp(1), SETUP: logs_sp(2),
                        NEXT: Stub(ret=0, args=4, stop=True, view=lambda m, a: (*a, m.r(SP)))},
                 note="the stack 2048 bytes below the argument, handed to 0x3ac8 and 0x68f48 with the register's node field, then 0x43d70 entered with 0xfd and the pool address"))
