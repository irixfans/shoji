"""Package n of the IP35 PROM rebuild: 23 routines of slice 4 (docs/research/specs/spec-ip35prom-n.md).

All are SGI's bytes, so a scenario shows that the stock run reaches the code. Arguments, callee results and unwritten RAM come from the seed;
the seeds below are the ones that reached the most of each routine, and a few pinned scenarios drive the paths a seed does not pick.
"""
import itertools

from scenarios_ip35 import (BUF, GP, JPOOL, M64, OBJ, PTR, REAL_GP, Scenario, Stub, add, args_view, dword, j_scenario, mix, word)

TAGS = 0x4980          # the cache walk the tag tests call first
PRINTF = 0x680CC
MASK36 = 0xF_FFFF_CDFF  # the bits of a secondary-cache tag that read back


def group(label, function, callees, seeds, **kw):
    for s in seeds:
        add(j_scenario(function, s, callees, name="pkn.%s.s%d" % (label, s), **kw))


# ---- the two secondary-cache walks (0x3464 over the tags, 0x36b0 over the data check bits). The model has no cache, so the register reads are
# scripted: what each phase of the walk expects, in order; `bad` changes one of them.

def walk(function, name, size, pat, bad=None, per_read=16, wide=False, ecc_bad=None):
    n = size // per_read
    if wide:
        exp = [pat] * n + [~pat & M64] * n + [pat] * n
    else:
        exp = [pat & MASK36] * n + [~pat & MASK36] * n + [pat & MASK36] * n
    got = list(exp)
    if bad is not None:
        got[bad] ^= 0x10
    s = j_scenario(function, 0, (TAGS,), args=walk_args(size, pat), name=name, nres=1)
    if wide:
        ecc = [e & 0x3FF for e in exp]
        if ecc_bad is not None:
            ecc[ecc_bad] ^= 1
        s.cp0 = {(28, 0): [g >> 32 for g in got], (29, 0): [g & 0xFFFFFFFF for g in got], (26, 0): ecc}
    else:
        s.cp0 = {(28, 0): [g & 0xFFFFFFFF for g in got], (29, 0): [(g >> 32) & 0xF for g in got]}
    s.cp0_keep = tuple(s.cp0)
    add(s)


def walk_args(size, pattern):
    return lambda r: (size, pattern, OBJ + 0x100)


for size, pat, bad in ((0x100, 0x5 << 32 | 0x5A5A5A5A, None), (0x200, 0xA << 32 | 0x155, None), (0x100, 0, None), (0x100, MASK36, None),
                       (0x100, 0x5 << 32 | 0x5A5A5A5A, 0), (0x100, 0x5 << 32 | 0x5A5A5A5A, 1), (0x100, 0x5 << 32 | 0x5A5A5A5A, 2),
                       (0x100, 0x5 << 32 | 0x5A5A5A5A, 3), (0x100, 0x5 << 32 | 0x5A5A5A5A, 4), (0x100, 0x5 << 32 | 0x5A5A5A5A, 5),
                       (0x200, 0x3 << 32 | 0x9, 7), (0x200, 0x3 << 32 | 0x9, 11)):
    walk(0x3464, "pkn.3464.%x.%x.%s" % (size, pat & 0xFFFF, bad), size, pat, bad, per_read=128)

for size, pat, bad in ((0x100, 0x7 << 32 | 0x155, None), (0x200, 0x1234_5678_0000_0200, None), (0x100, 0x3FF, None), (0x100, 0, None),
                       (0x100, 0x7 << 32 | 0x155, 0), (0x100, 0x7 << 32 | 0x155, 15), (0x100, 0x7 << 32 | 0x155, 16), (0x100, 0x7 << 32 | 0x155, 31),
                       (0x100, 0x7 << 32 | 0x155, 32), (0x100, 0x7 << 32 | 0x155, 47)):
    walk(0x36B0, "pkn.36b0.%x.%x.%s" % (size, pat & 0xFFFF, bad), size, pat, bad, per_read=16, wide=True)
for j in (0, 16, 40):
    walk(0x36B0, "pkn.36b0.ecc.%d" % j, 0x100, 0x7 << 32 | 0x155, per_read=16, wide=True, ecc_bad=j)

# ---- two reads of the floating-point and CPU number registers, a sync, the node register readers
for i, v in enumerate((0x123456789ABCDEF0, 0, M64)):
    s = j_scenario(0x3AD4, i, (), name="pkn.3ad4.%d" % i, args=lambda r: ())
    s.regs["f5"] = v
    add(s)
add(j_scenario(0x40F8, 0, (), name="pkn.40f8.sync", args=lambda r: ()))
add(j_scenario(0xF2E8, 0, (), name="pkn.f2e8.0", dev={0x9200000001000020: 0x1_0000_0003}))
add(j_scenario(0xF2E8, 1, (), name="pkn.f2e8.1", dev={0x9200000001000020: 0x80000000}))
for i, v in enumerate((0, 1, 2, 3, 0xFFFF_FFFF_FFFF_FFFF)):
    add(j_scenario(0x34B50, i, (), name="pkn.34b50.%d" % i, dev={0x9200000001680000: v}))


# ---- the lazily filled entries of a table of per-node records and the pointer fetch that wraps them (0xd7e8, 0xd840, 0xd9dc)

def fills(offset, per_entry):
    """A stub for 0xded0 that fills the word the routine checks afterwards."""
    return lambda m, a: (m.model.write(a[0] + a[1] * per_entry + offset, word(7)), 0)[1]


CTX = BUF + 0x400
for label, fn, off, per in (("d7e8", 0xD7E8, 336, 24), ("d840", 0xD840, 432, 0)):
    a1 = (lambda r: 1) if per else (lambda r: 0)
    for fill_it, seeds in ((False, range(3)), (True, range(3))):
        for s in seeds:
            add(j_scenario(fn, s, (0xDED0,), args=lambda r, a1=a1: (CTX, a1(r)), init=lambda r, off=off, per=per: [(CTX + per + off, word(r.choice((0, 0, 5))))],
                           over={0xDED0: fills(off, per)} if fill_it else None, name="pkn.%s.%s.%d" % (label, "fill" if fill_it else "empty", s)))

group("d9dc", 0xD9DC, (0x3AD4, 0xD7E8, 0xD840, 0xF2E8), (0, 1), args=lambda r: (CTX, 0), init=lambda r: [(CTX + 320, word(r.choice((0, 1, 2))))])
group("d9dc.b", 0xD9DC, (0x3AD4, 0xD7E8, 0xD840, 0xF2E8), (0,), entry=0xDA34, over={0x3AD4: CTX})

# ---- a bump allocator over a cursor word (0x2338c)
for i, (size, cur, limit) in enumerate(((0x100, 0x1000, 0x2000), (0x2000, 0x1000, 0x2000), (0, 0x2000, 0x2000), (1, 0x2000, 0x2000), (M64, 8, 0x2000), (0x1000, 0x1000, 0x2000))):
    add(j_scenario(0x2338C, i, (PRINTF,), args=lambda r, s=size: (s, BUF + 0x200),
                   init=lambda r, c=cur, l=limit: [(BUF + 0x200, dword(c)), (GP - 32504, dword(l)), (GP - 31608, dword(0xC00000001FC76FA8))], name="pkn.2338c.%d" % i))


# ---- the port flag decoder, the table entry allocator and the discovery routine that uses them (0x270b8, 0x27210, 0x272dc)
group("270b8", 0x270B8, (0x3A20,), (0, 1, 2, 3), args=lambda r: (OBJ, r.getrandbits(64) if r.random() < 0.8 else r.choice(JPOOL)))


def alloc_init(r):
    n = r.choice((0, 1, 2))
    return [(BUF + 0x1004, word(r.choice((n, n + 4)))), (BUF + 0x1008, word(n)), (BUF + 0x1010, word(r.choice((0, 5))))]


group("27210", 0x27210, (0x58948,), (0, 3), args=lambda r: (BUF + 0x1000, r.choice((0, 0x1234, BUF))), init=alloc_init)
group("272dc", 0x272DC, (0x3A20, 0x26E18, 0x26F34, 0x270AC, 0x270B8, 0x27210, 0x34B50, 0x58948, 0x67D4C, PRINTF), (0, 2, 5, 15, 20), gp=REAL_GP,
      args=lambda r: (BUF + 0x1000, r.choice((0, 1, BUF)), r.choice((0, 1, 2))))

# ---- the port name formatter and the topology dump (0x28bb4 with its second entry at 0x28c4c, 0x5e160)
DUMP = (0x3C7A4, 0x3D28C, 0x57264, 0x5E160, 0x675F4, PRINTF, 0x6B5D0)
group("28bb4", 0x28BB4, DUMP, (0, 1), gp=REAL_GP, args=lambda r: (BUF + 0x1000, BUF + 0x300, BUF + 0x400),
      init=lambda r: [(BUF + 0x300, (r.choice((0, 1, 2, 0xFFFF)) .to_bytes(2, "big") + bytes([0, r.choice((0, 1, 2))]))), (BUF + 0x1020 + 1024, bytes([r.choice((0, 1, 2))]))])
add(j_scenario(0x28BB4, 100, DUMP, gp=REAL_GP, args=lambda r: (BUF + 0x1000, BUF + 0x300, BUF + 0x400), init=lambda r: [(BUF + 0x300, bytes([0, 1, 0, 0])), (BUF + 0x1420, bytes([1]))], name="pkn.28bb4.hub"))
group("28c4c", 0x28BB4, DUMP, (0, 1, 5), entry=0x28C4C, gp=REAL_GP, args=lambda r: (BUF + 0x1000, r.choice((0, 1, 2, 3))))


def dump_init(r):
    n = r.choice((1, 2, 3))
    out = [(BUF + 0x2008, word(n))]
    for i in range(n):
        out.append((BUF + 0x2020 + 1024 * i, bytes([r.choice((0, 1, 1, 2))])))
        out.append((BUF + 0x2000 + 1024 * i + 0x2A, bytes(r.getrandbits(8) for _ in range(8))))
    return out


group("5e160", 0x5E160, (0x28BB4, 0x5306C), (0, 1, 2, 3, 4), gp=REAL_GP, over={0x300000: 0}, args=lambda r: (BUF + 0x2000, PTR, r.choice((0, 1))), init=dump_init)

# ---- the board and CPU description printer, its table lookup and tag check recorder (0x35b84, entries 0x35cb0 and 0x35ebc)
group("35b84", 0x35B84, (PRINTF,), (0, 2, 3, 6, 11), args=lambda r: (r.choice((0, 1, 2)), r.choice((0, 1, 2, 3, 4))))
CONF = 0x9000000014000000
for i, (v, res) in enumerate(((0x2000, (0xE30, 0)), (0x8000, (0,)), (0x4000, (0,)), (0x1000, (0xE30,)), (0x1000, (0x0F00, 0xF00)), (0x1000, (0x100, 0x100)), (0x0, (0xE31, 0)))):
    add(j_scenario(0x35B84, i, (PRINTF, 0x39F8), entry=0x35CB0, args=lambda r: (r.choice((0, 1, 2, 3)), r.choice((0, 1))), dev={CONF: v}, over={0x39F8: list(res)}, name="pkn.35cb0.%d" % i))
group("35ebc", 0x35B84, (), (0, 3), entry=0x35EBC, gp=REAL_GP, over={0x3654: 0, 0x35FD4: 0}, args=lambda r: (r.choice((0, 1, 5)), r.choice((0, 3, 0x3FF, 0x400)), OBJ + 0x40),
      init=lambda r: [(OBJ + 0x40 + 24, dword(r.choice((0, 3, 0x3FF, 0x400)))), (OBJ + 0x40 + 32, dword(r.choice((0, 3, 0x3FF)))), (OBJ + 0x40 + 40, dword(r.choice((0, 1))))])

# ---- the secondary-cache data and tag tests (0x36824, 0x36f28): the cache routines they call through the global pointer table are stubs
SLOTS = (PRINTF, 0x2AF0, 0x68F64, 0x67D4C, 0x4980, 0xDACC, 0x3630, 0x35EBC, 0xDAD4, 0x35F68, 0x3D28C, 0x3C40, 0x3D68, 0x649A0, 0x69728, 0x2FFC, 0x2B34, 0x2D30, 0x2F80,
         0x2B10, 0x2B54, 0x2EF0, 0x33CC)
def bits(k):
    """Results for every table-called routine: a number from 0 to 3 for each call, taken from the bits of `k` in turn, so a run takes both sides of each test."""
    def one(off):
        return lambda m, a: (k >> (2 * (m.state.__setitem__(off, m.state.get(off, 0) + 1) or (m.state[off] - 1) % 16))) & 3
    return {off: one(off) for off in SLOTS}


MODES = (0, 1, 3, 2, 4, 0x11, 0x13)
CONFIG_REG = 0x9000000014000000
# (mode, address mask, result bits): the combinations that reached the most of each test
for i, (mode, mask, k) in enumerate(((0, 0, 0x52E6B439), (0, 0, 0x269E0D37), (0, 0, 0x6513270F), (0, 0, 0xD23F0825), (0, 0, 0x9531985D), (0, 0, 1), (0, 0, 2),
                                     (1, 0, 0x52E6B439), (1, 0, 0x892F902B), (3, 0, 0x52E6B439), (3, 0, 0x6513270F))):
    add(j_scenario(0x36824, i, (), gp=REAL_GP, over=bits(k), budget=40000, args=lambda r, m=mode, a=mask: (m, a), name="pkn.36824.%d" % i))
for i, (mode, mask, k) in enumerate(((0, 0, 0x52E6B439), (0, 0, 0xF2A74DE5), (0, 0, 0x269E0D37), (0, 0, 0x6513270F), (0, 0, 0xD23F0825), (0, 0, 0x1600A35B),
                                     (0, 0, 0x6CAD4A27), (0, 0, 1), (0, 0, 2), (1, 0, 0x52E6B439), (3, 0, 0x52E6B439))):
    add(j_scenario(0x36F28, i, (), gp=REAL_GP, over=bits(k), budget=40000, args=lambda r, m=mode, a=mask: (m, a), name="pkn.36f28.%d" % i))
# Five more routines lie inside 0x36f28's range (cache tests the monitor's commands reach through a table); each is entered at its own first word.
for i, (entry, a0, a1, conf, k) in enumerate(((0x37538, 0, 0, 0x2000, 0x73CF256D), (0x37538, 0, 1, 0x2000, 0x73CF256D), (0x37538, BUF + 0x100, 0, 0x4000, 0x73CF256D),
                                              (0x377EC, 0, 0, 0x2000, 0x73CF256D), (0x377EC, 0, 0, 0x2000, 0x8F4D3E27), (0x37914, 0, 1, 0x2000, 0x73CF256D),
                                              (0x37914, BUF + 0x100, 0, 0x2000, 0x73CF256D), (0x37AD0, 0, 0, 0x2000, 0x73CF256D), (0x37BA8, 0, 0, 0x2000, 0x73CF256D))):
    add(j_scenario(0x36F28, i, (), gp=REAL_GP, over=bits(k), budget=40000, entry=entry, args=lambda r, x=a0, y=a1: (x, y), dev={CONFIG_REG: conf}, name="pkn.%x.%d" % (entry, i)))

# ---- a record chain walk, a size bump of a node's heap, an address classifier, a table check and the node address reader (0x44b34 to 0x458d8)
def chain(seed):
    """Records whose link word is 0 or a small multiple of 16, and whose byte at +5 is seeded: a walk that follows a few links and stops."""
    def read(m, ea, w):
        x = mix(seed, ea, w)
        return (x & 0x30 if x & 0x300 else 0) if w == 4 else x & 0xFF
    return read


for i in (0, 1, 5):
    s = j_scenario(0x44B34, i, (), args=lambda r: (r.choice((0, 0x9200000000001000, 0x9200000200001000)), r.choice((0x10, 0x20, 0x30, 0xF0, 0x1F))), name="pkn.44b34.s%d" % i)
    s.dev_default = chain(i)
    add(s)

group("44d08", 0x44D08, (), (0,), args=lambda r: (r.choice((0, 1, 2, 5)), r.choice((0, 1, 7, 8, 100, 0x1000))))
for i, a0 in enumerate((0xC00000001FC00100, 0xC00000001FC00000, 0xC00000001FDFFFFF, 0xC00000001FE00000, 0xC000000013000010, 0xC000000013400000, 0xC000000013123456, 0xC000000001000000, 0xC000000020000000, 0, M64)):
    add(j_scenario(0x45470, i, (PRINTF,), gp=REAL_GP, args=lambda r, a=a0: (a,), name="pkn.45470.%d" % i))
group("4572c", 0x4572C, (PRINTF,), (0, 1, 4), gp=REAL_GP, args=lambda r: (r.choice((0, 1)), r.choice((0, 1)), BUF + 0x1000, r.choice((0, 1, 2)), r.choice((0, 3, 70))))
group("458d8", 0x458D8, (0x45470,), (0, 10), gp=REAL_GP, args=lambda r: (OBJ, r.choice((0, 0xC000000013000010))))
