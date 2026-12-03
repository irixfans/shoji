"""Seeded scenarios for the crossbow master-link selection (0x44dcc), the per-record LLAddr store (0x4793c) and the console node search (0x479f8).
Callees are stubbed except the board list search, which runs as SGI's code over node lists built in the model's RAM."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import GP, add  # noqa: F401

HUB = lambda node: 0x9200000000000000 + (node << 32)
NODE = lambda node: 0x9600000000000000 + (node << 32)      # the node's memory through the cached window
LINK = lambda node, port: HUB(node) + 0x11C + ((port & 7) << 6)
W = lambda v: struct.pack(">I", v & 0xFFFFFFFF)
H = lambda v: struct.pack(">H", v & 0xFFFF)


def me_stub(vals):
    return lambda rng: (lambda me: lambda m, a: me)(rng.choice(vals))


def clock(rng):
    """0x5ad4c: microseconds that jump by a large step per call, so the 15 s wait ends in a few polls."""
    step = rng.choice((3_000_000, 9_000_000, 20_000_000))
    return lambda m, a: step * (m.state.__setitem__("clk", m.state.get("clk", 0) + 1) or m.state["clk"])


def link_words(rng, nasid):
    """Each port's flag word as a list of reads: bit 0 link up, bit 1 NUMAlink, bit 2 master; the last value repeats."""
    pick = (0, 1, 1, 3, 3, 5, 7, 2, 4, 0x20)
    return {LINK(nasid, p): [rng.choice(pick) for _ in range(rng.choice((1, 2, 4, 8)))] for p in range(8, 16)}


def dev_44dcc(rng, a):
    d = link_words(rng, a[0])
    d[HUB(a[0]) + 4] = rng.getrandbits(32)
    d[HUB(a[0]) + 0x1E00000] = rng.choice((0, 1 << 29, rng.getrandbits(64)))
    return d


# 0x44dcc: my link 9 and not, the neighbour wait taken or skipped, then every mix of up, NUMAlink and master flags (a master by either, none, my own marked).
fuzz("ip27hub_h2.fn_44dcc.select_xbow_master_link", 0x44DCC, 60, lambda r: (r.choice((0, 1, 2)),),
     {0x44C94: ("callrng", 1, me_stub((0, 8, 9, 9, 10, 11, 12, 15))), 0x45350: (1, "z"), 0x44BBC: (2, "b"), 0x5AD4C: ("callrng", 0, clock),
      0x569CC: "printf", 0x57844: "printf"},
     dev=dev_44dcc, ret_bits=64, noise=False,
     note="my link 9 and not, the neighbour wait taken, skipped and timed out, masters by NUMAlink and by the master bit, none, my own link flagged")

TABLE = FZ + 0x2000
OUT = FZ + 0x100


def recs_4793c(r, a):
    n = r.choice((0, 1, 2, 3, 4, -1 & 0xFFFFFFFF))
    out = [(a[0] + 8, W(n))]
    for i in range(4):
        out.append((a[0] + 512 * i + 32, bytes([r.choice((1, 1, 2, 0))])))
        out.append((a[0] + 512 * i + 34, H(r.choice((0, 1, 2, 0x10, -1, 0x7FF0)))))
    return out


# 0x4793c: the count at +8 (none, negative, several), the record types, and each node's window getting LLAddr.
fuzz("ip27hub_h2.fn_4793c.store_lladdr_per_cpu_record", 0x4793C, 8, lambda r: (TABLE,), {0x5AE34: (0, "a")}, init=recs_4793c, ret_bits=0, noise=False,
     note="no records, a negative count, type 1 and other records, node ids positive and negative")

IDS = (0, 1, 2)
LIST = 0x3000


def nodes_479f8(r, a):
    out = []
    for nd in IDS:
        out.append((NODE(nd) + 0x2048, struct.pack(">Q", (r.choice((0, 0xAB)) << 48) | 0x1000)))
        out.append((NODE(nd) + 0x1000 + 20, W(r.choice((0, LIST, LIST, LIST)))))
        n = r.choice((1, 2, 3, 4, 5))
        for j in range(n):
            e = LIST + 0x40 * j
            out.append((NODE(nd) + e, W(0 if j == n - 1 else e + 0x40)))
            out.append((NODE(nd) + e + 5, bytes([r.choice((0x21, 0x21, 0x11, 0x11, 0x20))])))
            out.append((NODE(nd) + e + 10, bytes([r.getrandbits(8)])))
            out.append((NODE(nd) + e + 14, H(r.choice((0, 5, 5, 100, 254, 255, 255, 256, 300, -1)))))
            out.append((NODE(nd) + e + 32, H(r.getrandbits(16))))
    count = r.choice((0, 1, 2, 3, 4, 4))
    out.append((TABLE + 8, W(count)))
    out.append((TABLE + 40, bytes([r.getrandbits(8)])))
    for i in range(4):
        rec = TABLE + 512 * i
        out.append((rec + 32, bytes([r.choice((1, 1, 1, 1, 2))])))
        out.append((rec + 34, H(r.choice(IDS))))
        out.append((rec + 36, W(r.choice((0, 0, 0, 0, 0x10000000, 0x80000000, 0x10000, 0x20000)))))
        if i:
            out.append((rec + 40, bytes([TABLE_MODULE(r)])))
    out.append((OUT, b"\xAA" * 16))
    return out


TABLE_MODULE = lambda r: r.choice((0, 0, 0, 1))


def table_module_fix(r, a):
    """The module byte of the table is the one every record's byte 40 is compared with: 0 most of the time, so records match."""
    return [(TABLE + 40, b"\0")]


hub_windows = [(NODE(nd) + 0x1000, NODE(nd) + 0x4000) for nd in IDS]


def init_479f8(r, a):
    w = nodes_479f8(r, a)
    return [x for x in w if x[0] != TABLE + 40] + table_module_fix(r, a)


# 0x479f8: no records, records filtered by type, flags and module, a node missing an entry type (the message), and each way the word at +14 and the nibble compare.
fuzz("ip27hub_h2.fn_479f8.find_next_console_node", 0x479F8, 60, lambda r: (TABLE, OUT, OUT + 4, OUT + 8),
     {0x57844: "printf"}, ram=[(FZ, FZ + 0x10000)] + hub_windows, init=init_479f8, real=(0x45884,), ret_bits=64, out=((OUT, 16),), noise=False,
     note="empty table, filtered records, a node with a missing entry type, the word at +14 lower, equal and higher, the priority nibble lower along a list")


def vanishing_list(rng):
    """0x45884 stubbed: the first search finds an entry and empties the node's list head, so the second search starts from none."""
    def f(m, a):
        n = m.state["n"] = m.state.get("n", 0) + 1
        nd = (a[0] >> 32) & 0xFF
        if n % 2:
            m.model.write(NODE(nd) + 0x1014, W(0))
            return NODE(nd) + LIST
        return 0
    return f


# 0x479f8: the node's list head read a second time comes back empty, so the type 0x11 search gets no list and the message is printed.
fuzz("ip27hub_h2.fn_479f8.find_next_console_node_head_gone", 0x479F8, 3, lambda r: (TABLE, OUT, OUT + 4, OUT + 8),
     {0x57844: "printf", 0x45884: ("callrng", 2, vanishing_list)}, ram=[(FZ, FZ + 0x10000)] + hub_windows, init=init_479f8, ret_bits=64, out=((OUT, 16),),
     noise=False, note="the list head word is zero when read the second time")
