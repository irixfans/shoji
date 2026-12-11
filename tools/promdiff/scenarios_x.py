"""Seeded random scenarios for package x: the link wait and the discovery records of slice 4."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import Scenario
from scenarios import GP, NODE_RAM, add
from scenarios_w import REC, NODE, TREC, catcher

TBL = FZ + 0x9000
A = FZ + 0xA000
B = FZ + 0xA800


def memset_stub(m, args):
    """A stand-in for 0x47364 (clear or fill `len` bytes): does it, gives the pointer."""
    m.model.write(args[0], bytes([args[1] & 0xFF]) * args[2])
    return args[0]


def clock(step, first=0x1000):
    """A stand-in for the real-time counter's read, 0x5ad4c: a value that grows by `step` a call."""
    def stub(m, args):
        n = m.state["t"] = m.state.get("t", 0) + 1
        return first + n * step
    return stub


# 0x2df18: bit 29 of the network-interface status. The rebuild is SGI's instructions.
for v in (0, 1 << 29, (1 << 29) | 0x10020030, 0x10020030):
    add(Scenario("x.fn_2df18.link_is_up_%x" % v, 0x2DF18, regs={"gp": GP}, dev={0x9200000001600000: v}, ret_bits=64,
                 note="the status register's bit 29, shifted down and masked"))

# 0x47308: unsigned comparison of two arrays of doublewords.


def words(r, n, diff):
    base = [r.getrandbits(64) for _ in range(n)]
    other = list(base)
    if diff is not None and n:
        k = r.randrange(n)
        other[k] = r.choice((0, 1 << 63, base[k] ^ 1, base[k] + 1 & (2 ** 64 - 1), 2 ** 64 - 1))
    return base, other


def cmp_init(r, a):
    n = a[2] // 8
    x, y = words(r, n, r.choice((None, 1)))
    return [(A, b"".join(struct.pack(">Q", v) for v in x)), (B, b"".join(struct.pack(">Q", v) for v in y))]


fuzz("x.fn_47308.compare_words", 0x47308, 40, lambda r: (A, B, r.choice((0, 7, 8, 16, 24, 31, 64))),
     {}, init=cmp_init, ret_bits=64, note="equal arrays, a word below or above in each position, and under one word")

# 0x23504: the link status word into the record.
fuzz("x.fn_23504.decode_link_status", 0x23504, 60, lambda r: (REC, r.getrandbits(64)), {0x3F80: (0, "a")},
     init=lambda r, a: [(REC, rand_bytes(r, 64))], ret_bits=0, out=[(REC, 32)],
     note="each flag bit of the status word and the router test")

# 0x23664: the table entry.
fuzz("x.fn_23664.add_table_entry", 0x23664, 30, lambda r: (TBL, r.choice((0, 0xDEADBEEF00000001))),
     {0x47364: ("call", 3, memset_stub)},
     init=lambda r, a: [(TBL, rand_bytes(r, 32 + 512 * 4)), (TBL + 4, struct.pack(">I", r.choice((1, 3, 4))) + struct.pack(">I", r.choice((0, 1, 2, 3, 4))))],
     ret_bits=64, out=[(TBL, 32 + 512 * 4)], note="a full table, the first and later entries, and a zero value")

# 0x50320: the first entry of a kind.
fuzz("x.fn_50320.first_entry", 0x50320, 4, lambda r: (REC, r.randrange(4)), {0x474A8: (3, "a")}, ret_bits=64, note="0x474a8 with no starting entry")

# 0x50910: copies the configuration blocks.
fuzz("x.fn_50910.copy_config_blocks", 0x50910, 30, lambda r: (0x9200000000000000 + (r.choice((0, 2)) << 32),),
     {0x5AC1C: (0, "p", (0, 2)), 0x474A8: (3, "q", (TREC, 0)), 0x549DC: (3, "z"), 0x57844: "printf"},
     init=lambda r, a: [(TREC, bytes(48) + struct.pack(">I", r.choice((0x1000, 0x2000))) + bytes(300)),
                        (NODE_RAM + 0x1BD0000, rand_bytes(r, 16)), (NODE_RAM + (2 << 32) + 0x1BD0000, rand_bytes(r, 16)),
                        (NODE_RAM + 0x1000 + 788, struct.pack(">I", 0x3000)), (NODE_RAM + 0x2000 + 788, struct.pack(">I", 0x3000)),
                        (NODE_RAM + (2 << 32) + 0x1000 + 788, struct.pack(">I", 0x3000)), (NODE_RAM + (2 << 32) + 0x2000 + 788, struct.pack(">I", 0x3000))],
     ret_bits=0, out=[(NODE_RAM + 0x1000, 8), (NODE_RAM + (2 << 32) + 0x1000, 8)],
     note="the flag word, the five copies, and a node with no configuration table")

# 0x23740: the discovery record.


def disc_init(r, a):
    return [(REC, rand_bytes(r, 128))]


fuzz("x.fn_23740.start_discovery", 0x23740, 60, lambda r: (REC, r.getrandbits(64) & 0xFFFFFFFFFFFF, r.choice((0, 1, 4))),
     {0x47364: ("call", 3, memset_stub), 0x23664: (2, "g"), 0x23504: (2, "z"), 0x2DF18: (0, "b"), 0x3F80: (0, "a"),
      0x234F8: (1, "z"), 0x23388: (6, "g"), 0x2326C: (3, "g"), 0x569CC: "printf", 0x57844: "printf"},
     init=disc_init, ret_bits=64, out=[(REC, 64)], patch=lambda r, a: [(0xDDDD0, bytes(4))] * r.choice((0, 1)),
     note="a full table, link down, discovery switched off, and each failing step")

# 0x47174: the link wait and the discovery run.
fuzz("x.fn_47174.discover_neighbours", 0x47174, 40, lambda r: (r.choice((0, 1)),),
     {0x5AD4C: ("callrng", 0, lambda r: clock(r.choice((10, 5000, 400000)))), 0x2DF18: (0, "p", (0, 0, 1)), 0x5AC1C: (0, "p", (0, 2)),
      0x23740: (3, "g"), 0x58AC4: (1, "s"), 0x58A40: (3, "z"), 0x569CC: "printf", 0x57844: "printf"},
     ret_bits=64, budget=2000000, note="the link up at once, after a few polls, never, and a failing discovery")

# 0x507f4: the CPU clock fields of one slot.
fuzz("x.fn_507f4.fill_cpu_clock", 0x507F4, 40, lambda r: (r.choice((0xFFFFFFFFFFFFFFFF, 0, 2)), r.choice((0, 1))),
     {0x5AC1C: (0, "p", (0, 2)), 0x45884: (2, "q", (TREC, 0)), 0x50320: (2, "q", (TREC + 0x400, 0)), 0x474A8: (3, "q", (TREC + 0x400, TREC + 0x500, 0)),
      0x456C4: (2, "z"), 0x57844: "printf"},
     init=lambda r, a: [(TREC + 0x400 + 24, bytes([r.choice((0, 1))])), (TREC + 0x500 + 24, bytes([r.choice((0, 1))]))],
     ret_bits=64, note="this node's board and CPU, the slot found on the first or second entry, and each missing record")

# 0x50340: the local network-link diagnostic.
fuzz("x.fn_50340.local_link_diag", 0x50340, 40, lambda r: (r.choice((0, 1, 2, 3, 4)),),
     {0x2DF18: (0, "b"), 0x53954: (4, "p", (0, 0, 0, 5)), 0x2DE9C: (1, "s"), 0x537D8: (2, "s"), 0x569A8: (0, "a"), 0x5AA80: (0, "s"),
      0x53744: (3, "z"), 0x58AC4: (1, "s"), 0x58A40: (3, "z"), 0x548B0: (2, "z"), 0x2DAB8: (0, "b"), 0x57844: "printf"},
     dev=lambda r, a: {0x9200000001608008: r.choice((0, 0x500, 0x600, 0x1234, 0x3_0000))}, ret_bits=64,
     note="mode 2, the link down in mode 3, a failing read of the interface, the link register short or long")

# 0x504f4: the block transfer engine diagnostic.
fuzz("x.fn_504f4.bte_diag", 0x504F4, 50, lambda r: (r.choice((0, 1, 2, 3)),),
     {0x47364: (3, "z"), 0x5AD4C: ("callrng", 0, lambda r: clock(r.choice((400000, 2000000, 20000000)))), 0x537D8: (2, "s"),
      0x569A8: (0, "a"), 0x5AA80: (0, "s"), 0x53744: (3, "z"), 0x58AC4: (1, "s"), 0x58A40: (3, "z"), 0x548B0: (2, "z"),
      0x47308: (3, "p", (0, 0, 1)), 0x57844: "printf"},
     dev=lambda r, a: {0x9200000001000098: r.choice((0, 1 << 63, (1 << 63) | (1 << 62), 1 << 62))}, ret_bits=64, budget=2000000,
     note="the transfers finishing at once, never, and with a mismatch in either pair of blocks")

# 0x4fe4c: the connectivity discovery. A table of up to three hubs; a stand-in for 0x5a7a0 gives each its object count right, wrong or not ready.
BLK = FZ + 0xB000


def blk_init(r, a):
    count = r.choice((1, 2, 3, 4))
    out = [(BLK, rand_bytes(r, 32)), (BLK + 8, struct.pack(">I", count))]
    for j in range(1, 4):
        base = BLK + 512 * (j - 1)
        out += [(base + 544, bytes([r.choice((1, 1, 1, 0))])), (base + 548, struct.pack(">I", r.choice((0, 0x10000, 0x10000000, 0x40010000, 0x40000000, 0x10000))
                 | r.choice((0, 0x10000))), ), (base + 555, bytes([r.choice((0, 3))])), (base + 556, bytes([r.randrange(8)])),
                (base + 576, struct.pack(">Q", r.choice((0, 0x1234, 0xFEDCBA98))))]
    out += [(BLK + 43, bytes([2, 3]))]
    return out


def remote_reg(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["n"] = m.state.get("n", 0) + 1
        h = (seed * 2654435761 + k * 40503) & 0xFFFFFFFF
        count = int.from_bytes(m.model.read(args[0] + 8, 4), "big")
        if args[2] == 0x600108:
            val = (count + (h % 5 == 0)) | (0 if h % 7 == 0 else 0x400000) | ((h & 1) << 53 if (h >> 3) & 1 else 0) | ((h >> 4 & 1) << 51)
        else:
            val = h | ((h >> 9) << 16)
        m.model.write(args[3], val.to_bytes(8, "big"))
        return 0 if h % 11 else (-1) & (2 ** 64 - 1)
    return stub


fuzz("x.fn_4fe4c.discover_connectivity", 0x4FE4C, 80, lambda r: (BLK, r.choice((0, 1))),
     {0x5AD4C: ("callrng", 0, lambda r: clock(r.choice((100000, 500000, 3000000, 130000000)))), 0x47174: (1, "g"), 0x5AD88: (1, "z"),
      0x4D61C: (1, "p", (0, 0, 0, 0, 1)), 0x470A0: (1, "p", (0, 0, 0, 1)), 0x5AC1C: (0, "z"), 0x5A7A0: ("callrng", 4, remote_reg),
      0x569CC: "printf", 0x57844: "printf"},
     init=blk_init, ret_bits=64, budget=4000000, out=[(BLK, 64)], noise=False,
     note="every hub agreeing at once, a peer not ready, a wrong object count, a hub gone, the reruns, the timeout and the link-error list")
