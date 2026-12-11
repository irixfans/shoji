"""Scenarios for package ip27-router-r7: the one-bit check (0x3cb68), the hub neighbour check (0x3c248), the router port connection (0x3b564), the vector
transaction (0x25ea0), the vector read and word print commands (0x2614c, 0x261ac), the remote node ID (0x24128) and the table programming (0x23910).
The nibble routines run as SGI's code; every other callee is a stub."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_bd import BUF, PRINTF, TOPO
from scenarios_nw06 import run_index, seq

NI = 0x9200_0000_0160_0000
ENT = FZ + 0x3000
PORTS = FZ + 0x2000

# 0x3cb68: (mask).
for nm, mask in (("empty", 0), ("one_low", 1), ("one_top", 1 << 63), ("two_adjacent", 3), ("low_and_top", 1 << 63 | 1), ("many", 0xFFFF_FFFF_FFFF_FFFF), ("one_middle", 1 << 31)):
    fuzz("ip27_router_r7.fn_3cb68." + nm, 0x3CB68, 1, lambda r, m=mask: (m,), {}, ret_bits=64, noise=False, note="no bit, one bit, two or more bits of the mask")


def hubs(r, recs):
    """Six random 512-byte records; `recs` maps an index to (kind, flag word)."""
    b = bytearray(rand_bytes(r, 6 * 512))
    for i, (kind, word) in recs.items():
        b[512 * i + 32] = kind
        struct.pack_into(">I", b, 512 * i + 36, word)
    return bytes(b)


def port_list(idxs):
    """Six 16-byte port records at PORTS: the neighbour halfword at +32 of each."""
    b = bytearray(6 * 16 + 48)
    for k, i in enumerate(idxs):
        struct.pack_into(">h", b, 16 * k + 32, i)
    return bytes(b)


def check(name, idxs, recs, skip, note):
    fuzz("ip27_router_r7.fn_3c248." + name, 0x3C248, 1, lambda r: (TOPO, PORTS, skip),
         {}, init=lambda r, a: [(TOPO, hubs(r, recs)), (PORTS, port_list(idxs))], ret_bits=64, noise=False, note=note)


READY = 0x8001_0000
NONE = [-1] * 6
check("no_ports", NONE, {}, 0, "six unused ports: 1")
check("ready_hub", [1, -1, -1, -1, -1, -1], {1: (1, READY)}, 0, "a hub with both bits set passes")
check("bit31_clear", [-1, 2, -1, -1, -1, -1], {2: (1, 0x10000)}, 0, "bit 31 clear: 0")
check("bit16_clear", [-1, -1, 3, -1, -1, -1], {3: (1, 0x8000_0000)}, 0, "bit 31 set and bit 16 clear: 0")
check("router_neighbour", [4, 1, -1, -1, -1, -1], {4: (2, 0), 1: (1, READY)}, 0, "a router neighbour is skipped")
check("late_failure", [1, 2, 3, 4, 5, 1], {1: (1, READY), 2: (1, READY), 3: (1, READY), 4: (1, READY), 5: (1, 0)}, 0, "the fifth port fails")
check("skip_set", [1, 2, 3, -1, -1, -1], {1: (1, 0), 2: (1, 0), 3: (1, 0)}, 1, "a non-zero third argument passes every port")


# 0x3b564: (blk, router, hub, port). The router's port records start at its +32; the hub record is record 5.
def ids(code, word):
    def fac(rng):
        def stub(m, a):
            m.model.write(a[2], struct.pack(">II", 0, word))
            return code & M64
        return stub
    return ("callrng", 4, fac)


def lookup(rows):
    """0x3ba14 or 0x3ae4c: the k-th call answers its code and, when it is 0, writes the board and entry through its third and fourth arguments."""
    def fac(rng):
        st = [None, 0]

        def stub(m, a):
            code = rows[min(run_index(m, st), len(rows) - 1)]
            if code == 0:
                m.model.write(a[2], (0xB0A2D).to_bytes(8, "big"))
                m.model.write(a[3], ENT.to_bytes(8, "big"))
            return code & M64
        return stub
    return fac


def connect(name, idxs, flags, recs, got, find, make, port, note):
    def init(r, a):
        b = bytearray(hubs(r, recs))
        for k, i in enumerate(idxs):
            struct.pack_into(">h", b, 64 + 16 * k, i)
            b[67 + 16 * k] = flags[k]
        return [(TOPO, bytes(b)), (ENT, bytes(0x100))]
    fuzz("ip27_router_r7.fn_3b564." + name, 0x3B564, 1, lambda r: (TOPO, TOPO + 32, TOPO + 512 * 5 + 32, port),
         {0x3AF84: ids(got, 0x1234_5678), 0x3BA14: ("callrng", 4, lookup(find)), 0x3AE4C: ("callrng", 6, lookup(make)), 0x57844: PRINTF},
         init=init, out=[(ENT, 0x100), (TOPO, 3072)], ret_bits=64, noise=False, note=note)


OK = {1: (1, 0x0000_1000), 2: (1, 0x4000_0000)}
connect("lookup_fails", [1, 2, -1, -1, -1, -1], [0] * 6, OK, -1, [0], [0], 2, "the hub's first lookup fails: a text and -1")
connect("both_found", [1, -1, 2, -1, -1, -1], [0] * 6, OK, 0, [0], [0], 2, "two live ports: the board and entry found, the hub's halfword and word stored")
connect("board_made", [1, 2, -1, -1, -1, -1], [0] * 6, OK, 0, [-1, -1], [0], 3, "the entry missing: made with the other routine, then stored")
connect("make_fails", [2, -1, -1, -1, -1, -1], [0] * 6, OK, 0, [-1], [-1], 1, "the entry cannot be made: a text and -1")
connect("flag_skips", [1, 2, 1, -1, -1, -1], [2, 0, 0x12, 0, 0, 0], OK, 0, [0], [0], 4, "a port with bit 1 of its flags is skipped")
connect("not_hub", [3, 4, 1, -1, -1, -1], [0] * 6, {1: (1, 0), 3: (2, 0), 4: (1, 0x8000_0000)}, 0, [0], [0], 0, "a router neighbour and a hub with bit 31 set are skipped")
connect("no_ports", NONE, [0] * 6, OK, 0, [0], [0], 1, "no live port: 0")


# 0x25ea0: (id, req, code, out). The status register answers in turn; the link check and the printer are stubs.
STATUS = NI + 0x300
VALID = 1 << 63 | 0x123 << 40


def vector(name, link, status, code, req, note, polls=0):
    fuzz("ip27_router_r7.fn_25ea0." + name, 0x25EA0, 1, lambda r: (r.getrandbits(64), req, code, BUF),
         {0x2DF18: ("call", 0, lambda m, a: link), 0x57844: PRINTF},
         init=lambda r, a: [(BUF, rand_bytes(r, 8))], dev=lambda r, a: {STATUS: [0] * polls + [status]}, out=[(BUF, 8)], ret_bits=64, noise=False, note=note)


M = 0x5_4328
vector("link_down", 0, VALID, 0, M, "the local link down: a text and -1")
vector("timeout_code0", 1, 0, 0, M, "no valid status in 10000 polls: -1 and the data register stored")
vector("timeout_code1", 1, 0, 1, M, "the same with code 1: nothing stored")
vector("clean_code0", 1, VALID | M, 0, M, "valid at once, nothing wrong: 0", 0)
vector("clean_code3_late", 1, VALID | M, 3, M | 0xFFF00000, "valid after 5 polls with code 3: the out word is read first", 5)
vector("clean_code1", 1, VALID | M, 1, M, "code 1: nothing stored", 2)
vector("overrun", 1, VALID | M | 1 << 62, 0, M, "the overrun bit")
vector("addr_err", 1, VALID | M | 4, 0, M, "status 4")
vector("cmd_err", 1, VALID | M | 5, 1, M, "status 5")
vector("prot_err", 1, VALID | M | 6, 3, M, "status 6")
vector("bad_marker", 1, 1 << 63 | 0x120 << 40 | M | 7 << 51, 0, M, "a marker other than 0x123")
vector("write_id", 1, VALID | M | 0x5A << 32, 0, M, "a non-zero byte at bit 32")
vector("addr_mismatch", 1, VALID | (M ^ 0x1000), 0, M, "the address field differs from the request")
vector("everything", 1, VALID | M | 1 << 62 | 6 | 0x77 << 32 | 0x3FF << 51, 3, M | 0x10, "all faults at once")


# 0x2614c: (args). Two pops, a vector transaction through 0x25ea0, a print.
def pops(r):
    vals = [r.getrandbits(64) for _ in range(2)]
    st = [None, 0]
    return lambda m, a: vals[min(run_index(m, st), 1)]


def vec(code, data):
    def fac(rng):
        def stub(m, a):
            m.model.write(a[3], data.to_bytes(8, "big"))
            return code & M64
        return stub
    return fac


def vec_view(m, a):
    return (a[0], a[1], a[2], int.from_bytes(bytes(m.model.read(a[3], 8)), "big"))


for nm, code, data in (("read_ok", 0, 0x1122_3344_5566_7788), ("failed", M64, 0xDEAD), ("positive_code", 5, 0xBEEF)):
    fuzz("ip27_router_r7.fn_2614c." + nm, 0x2614C, 1, lambda r: (BUF,),
         {0x32CBC: ("callrng", 1, pops), 0x25EA0: ("callrngview", 4, vec(code, data), vec_view), 0x57844: PRINTF},
         ret_bits=64, noise=False, note="two words popped, the transaction's answer given when not zero, else the data printed")

for nm in ("pop_a", "pop_b"):
    fuzz("ip27_router_r7.fn_261ac." + nm, 0x261AC, 1, lambda r: (BUF,), {0x32CBC: ("callrng", 1, pops), 0x57844: PRINTF}, ret_bits=64, noise=False, note="one word popped and printed")


# 0x24128: (nasid, path).
def remote(name, nasid, routing, chip, note):
    fuzz("ip27_router_r7.fn_24128." + name, 0x24128, 1, lambda r: (nasid, r.getrandbits(64)),
         {0x23910: ("call", 3, lambda m, a: routing & M64), 0x5AC1C: ("call", 0, lambda m, a: 7), 0x240B8: ("call", 2, lambda m, a: chip & M64), 0x24008: (1, "z"), 0x57844: PRINTF},
         ret_bits=0, noise=False, note=note)


remote("ok", 5, 0, 0, "routing and chip ID both set: the node's two words marked")
remote("nasid_too_big", 40, 0, 0, "a NASID of 32 or more: a warning, the rest as usual")
remote("routing_fails", 3, -3, 0, "the routing failing: its text, nothing marked")
remote("chip_id_fails", 9, 0, -5, "the chip ID write failing: its text, the node still marked")
remote("nasid_31", 31, 1, 7, "the largest NASID without a warning; positive codes are successes")


# 0x23910: (path, node, nasid). The nibble routines are SGI's; the register reads and writes are scripted.
REAL = (0x238A4, 0x238B4, 0x23884, 0x238DC)


def router_ok(a, inport):
    """A router's status word: low nibble 1, the link of inport nibble `a` up (bit 3a+26), the inport in bits 48:46."""
    return 1 | 1 << (3 * a + 26) | inport << 46


def regs(status, table):
    """0x53954: a read with register 0 answers the next status row, any other read the next table row; each is (code, doubleword)."""
    def fac(rng):
        st = [None, 0, 0]

        def stub(m, a):
            if st[0] is not m.model:
                st[0], st[1], st[2] = m.model, 0, 0
            rows, k = (status, 1) if a[2] == 0 else (table, 2)
            code, val = rows[min(st[k], len(rows) - 1)]
            st[k] += 1
            m.model.write(a[3], (val & M64).to_bytes(8, "big"))
            return code & M64
        return stub
    return ("callrng", 4, fac)


def table(name, path, node, nasid, status, tab, writes, note):
    fuzz("ip27_router_r7.fn_23910." + name, 0x23910, 1, lambda r: (path, node, nasid),
         {0x53954: regs(status, tab), 0x5390C: seq(4, writes), 0x569CC: PRINTF, 0x57844: PRINTF, 0x24008: (1, "z")}, real=REAL,
         ret_bits=64, noise=False, note=note)


P3, P2, P1 = 0x321, 0x42, 0x5
T = [(0, 0x1111_2222_3333_4444), (0, 0xFFFF_FFFF_FFFF_FFFF)]
table("zero_hops", 0, 3, 9, [(0, 0)], T, [0], "no hops: a text and 0")
table("one_router", P1, 3, 9, [(0, router_ok(5, 2))], T, [0], "one router: the local entry and the remote one set; one hop needs no router entries")
table("one_router_turns_wrap", P1, 3, 9, [(0, router_ok(5, 7))], T, [4], "the inport above the nibble: the turn count wraps by 6; a positive write result is returned")
table("status_read_fails", P3, 3, 9, [(-3, 0)], T, [0], "the first router read failing: -3 after its text")
table("not_a_router", P3, 3, 9, [(0, router_ok(1, 2) ^ 3)], T, [0], "a destination whose low nibble is not 1: -8")
table("link_down", P3, 3, 9, [(0, router_ok(1, 2) & ~(1 << 29))], T, [0], "the link of the inport down: -8")
SOK = [(0, router_ok(1, 2)), (0, router_ok(2, 0)), (0, router_ok(3, 1))]
table("three_hops", P3, 4, 11, SOK, T, [0], "three hops: every router and both ends programmed")
table("three_hops_high_inports", P3, 6, 13, [(0, router_ok(1, 5)), (0, router_ok(2, 3)), (0, router_ok(3, 7))], T, [0], "inports above the nibbles: both turn branches")
table("loop_read_fails", P3, 4, 11, SOK, [(-5, 0)], [0], "the table read of the second router failing: 1, silently")
table("loop_write_fails", P3, 4, 11, SOK, T, [0, -4], "the second router's table write failing: -4 after its text")
table("remote_write_fails", P2, 4, 11, SOK, T, [0, -7], "the remote table write failing")
table("final_read_fails", P3, 4, 11, SOK, [(0, 1), (0, 2), (-6, 0)], [0, 0, 0, 0], "the read of the last router's table failing")
table("final_write_fails", P3, 4, 11, SOK, T, [0, 0, 0, -9], "the last router's table write failing")
table("final_write_second_hop", 0x4321, 2, 3, [(0, router_ok(1, 2)), (0, router_ok(2, 0)), (0, router_ok(3, 1)), (0, router_ok(4, 4))], T, [0, 0, 0, 0, 0, 0, 0, 2],
      "four hops, the last write positive")
