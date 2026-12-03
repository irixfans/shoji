"""Package ip35-router-h2 of the IP35 PROM rebuild: the hub readiness check of a record's links (0x52188), the record order
(0x52784), the single-bit test (0x528a0), the links-reach-different-records check (0x52b58, an overflow function), the
partition notice (0x52d80), the route hop add (0x58268) and the local-node register write and read (0x58714, 0x5875c), in
ip35/prom/src/router.rs.

Counts are required where the Rust retires SGI's. The order compare and the two hub scans retire one or more instructions
different from SGI's on some paths, and 0x52b58 runs through a jump, so those scenarios do not require the same count. Callees are stubs that log their arguments.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn, same_count=True):
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


TBL = BUF + 0x1000
POOL = 0xC000_0000_1FC7_6FA8


def record(out, index, kind=None, flags=None, part=None, ident=None, links=None, byte161=None, count=None):
    o = index * 1024
    if kind is not None:
        out[o + 32] = kind
    if flags is not None:
        out[o + 36:o + 40] = word(flags)
    if part is not None:
        out[o + 40] = part
    if ident is not None:
        out[o + 34:o + 36] = half(ident)
    for port, far in (links or {}).items():
        out[o + 64 + 16 * port:o + 66 + 16 * port] = half(far)
    if byte161 is not None:
        out[o + 161] = byte161
    if count is not None:
        out[o + 8:o + 12] = word(count)


READY = 0x8001_0000

# ---- 0x52188: every hub behind a link has bits 31 and 16 of its flag word set (links is the record address + 32)


def ready_case(tag, links, hubs, skip=0, kinds=None):
    recs = bytearray(1024 * 10)
    record(recs, 0, kind=2)
    for i, flags in hubs.items():
        record(recs, i, kind=(kinds or {}).get(i, 1), flags=flags)
    far = {p: (i if i != -1 else -1) for p, i in links.items()}
    record(recs, 0, links=far)
    for p in range(8):
        if p not in far:
            record(recs, 0, links={p: -1})
    add(Scenario(name="router_h2.hubs_ready.%s" % tag, function=0x52188, args=(TBL, TBL + 32, skip), ram=RAM,
                 init=[(TBL, bytes(recs))],
                 note="each linked hub's bits 31 and 16: an unused link, another kind or a skip count passes it, a clear bit answers 0"),
        same_count=False)


ready_case("unused", {}, {})
ready_case("all_ready", {0: 1, 3: 2, 7: 3}, {1: READY, 2: READY, 3: READY | 0xFF})
ready_case("bit31_clear", {1: 4, 2: 5}, {4: READY, 5: 0x0001_0000})
ready_case("bit16_clear", {0: 6}, {6: 0x8000_0000})
ready_case("last_bad", {7: 8, 0: 1}, {1: READY, 8: 0})
ready_case("other_kind", {2: 1}, {1: 0}, kinds={1: 2})
ready_case("skip", {2: 1}, {1: 0}, skip=7)

# ---- 0x52784: the order of two records: the signed byte at +10, then the unsigned doubleword at +0


def order_case(tag, a, b):
    ra, rb = bytearray(16), bytearray(16)
    ra[10], rb[10] = a[0] & 0xFF, b[0] & 0xFF
    ra[0:8], rb[0:8] = a[1].to_bytes(8, "big"), b[1].to_bytes(8, "big")
    add(Scenario(name="router_h2.compare_record_order.%s" % tag, function=0x52784, args=(BUF, BUF + 0x100), ram=RAM,
                 init=[(BUF, bytes(ra)), (BUF + 0x100, bytes(rb))],
                 note="the signed byte decides first, then the doubleword as unsigned"),
        same_count=False)


order_case("byte_less", (1, 9), (2, 0))
order_case("byte_greater", (3, 0), (2, 9))
order_case("byte_signed", (-1, 0), (1, 0))
order_case("word_less", (4, 1), (4, 2))
order_case("word_greater", (4, 2), (4, 1))
order_case("word_high_bit", (4, 1 << 63), (4, 1))
order_case("equal", (-5, 0x1234_5678_9ABC_DEF0), (-5, 0x1234_5678_9ABC_DEF0))

# ---- 0x528a0: exactly one bit set

for i, v in enumerate([0, 1, 2, 3, 1 << 63, (1 << 63) | 1, 0x100, M64, 0x8000_0000, 6]):
    add(Scenario(name="router_h2.has_single_bit.%d" % i, function=0x528A0, args=(v,),
                 note="1 for one set bit anywhere in the doubleword, else 0"),
        same_count=False)

# ---- 0x52b58: the links named by a mask all reach one record (the mask comes from 0x52abc)


def reach_case(tag, byte161=0xFF, found=1, mask=0, far=None, want=5):
    recs = bytearray(1024)
    record(recs, 0, byte161=byte161, links={p: f for p, f in (far or {}).items()})
    # the halfwords of the links are at +32 of the record's port entries as the code reads them
    for p, f in (far or {}).items():
        recs[32 + 16 * p:34 + 16 * p] = half(f)

    def probe(m, a):
        m.model.write(a[3], dword(mask))
        return found
    add(Scenario(name="router_h2.links_reach_different_records.%s" % tag, function=0x52B58, args=(TBL, TBL, want), ram=RAM,
                 init=[(TBL, bytes(recs))], stubs={0x52ABC: Stub(ret=probe, args=4, view=lambda m, a: a[:3])},
                 note="the byte at +161 must be -1, the probe must accept, then the mask's links are compared with the first one"),
        same_count=False)


reach_case("byte_set", byte161=0)
reach_case("probe_rejects", found=0, mask=0xFF, far={0: 1})
reach_case("empty_mask", mask=0)
reach_case("same", mask=0b1000_0101, far={0: 4, 2: 4, 7: 4})
reach_case("differ", mask=0b0000_0110, far={1: 4, 2: 9})
reach_case("single_high", mask=0x80, far={7: 6})
reach_case("unused_first", mask=0b111, far={0: -1, 1: 5, 2: 7})
reach_case("unused_all", mask=0b11, far={0: -1, 1: -1})
reach_case("last_differs", mask=0xFF, far={0: 3, 1: 3, 2: 3, 3: 3, 4: 3, 5: 3, 6: 3, 7: 2})

# ---- 0x52d80: the first hub record of a table with bit 28 set and a given partition byte is named in a notice


def partition_case(tag, layout, want, count=None):
    recs = bytearray(1024 * max(len(layout), 1))
    for i, (kind, flags, part, ident) in enumerate(layout):
        record(recs, i, kind=kind, flags=flags, part=part, ident=ident)
    record(recs, 0, count=len(layout) if count is None else count)
    add(Scenario(name="router_h2.report_hub_with_partition.%s" % tag, function=0x52D80, args=(TBL, want), ram=RAM, regs={"gp": GP},
                 init=[(TBL, bytes(recs)), (GP - 28944, dword(POOL))],
                 stubs={0x680CC: Stub(ret=0x77, args=2, view=lambda m, a: a[:2])},
                 note="the first record of kind 1 with bit 28 and the partition byte gets the notice with its halfword at +34"),
        same_count=False)


partition_case("empty", [], 3, count=0)
partition_case("negative_count", [(1, 0x1000_0000, 3, 5)], 3, count=-1)
partition_case("first", [(1, 0x1000_0000, 3, 5), (1, 0x1000_0000, 3, 6)], 3)
partition_case("third", [(2, 0x1000_0000, 3, 5), (1, 0, 3, 6), (1, 0x1000_0000 | 0xFF, 3, 0x7F)], 3)
partition_case("wrong_partition", [(1, 0x1000_0000, 4, 5), (1, 0x1000_0000, 2, 6)], 3)
partition_case("wide_want", [(1, 0x1000_0000, 1, 5)], 0x101)
partition_case("negative_id", [(1, 0x1000_0000, 0, 0x8001)], 0)
partition_case("kind_two", [(2, 0x1000_0000, 3, 5)], 3)

# ---- 0x58268: add a hop (a port nibble) to a route after its last nibble

def nibbles(m, a):
    n, v = 0, a[0]
    while v & 0xF:
        v >>= 4
        n += 1
    return n


for i, (route, port) in enumerate([(0, 3), (0x21, 5), (0xF, 0), (0x1234_5678, 0xA), (0xFFFF_FFFF_FFFF_FFF, 7), (M64, 2), (0x0F0, 9),
                                   (0x1, 0x1F)]):
    add(Scenario(name="router_h2.add_route_hop.%d" % i, function=0x58268, args=(route, port), stubs={0x27484: Stub(ret=nibbles, args=1)},
                 note="the port shifted to the nibble after the route's last, ORed in (a route of 16 nonzero nibbles shifts by 64, which wraps to 0)"))

# ---- 0x58714 and 0x5875c: the vector register accesses through the local node (0x6b5d0)

NODE = 0x41


def vec_read(code, value):
    def f(m, a):
        if not code:
            m.model.write(a[4], dword(value))
        return code & M64
    return f


for i, (route, space, reg, value, code) in enumerate([(0x21, 0, 0x30, 0x1122, 0), (0x5, 1, 0x600000, M64, -3), (0, 2, 0x100, 0, -7),
                                                      (M64, 0xFFFF, 0xFF_FFF8, 1 << 63, 0)]):
    add(Scenario(name="router_h2.write_local_router_register.%d" % i, function=0x58714, args=(route, space, reg, value),
                 stubs={0x6B5D0: Stub(ret=NODE, args=0), 0x163A4: Stub(ret=code & M64, args=5)},
                 note="route, node, space, register and value in order, the answer returned"))
    add(Scenario(name="router_h2.read_local_router_register.%d" % i, function=0x5875C, args=(route, space, reg, BUF + 0x40), ram=RAM,
                 stubs={0x6B5D0: Stub(ret=NODE, args=0),
                        0x1663C: Stub(ret=vec_read(code, value ^ 0x55), args=5, view=lambda m, a: a[:4])},
                 out=[(BUF + 0x40, 8)],
                 note="route, node, space and register in order, the data stored at the pointer, the answer returned"))
