"""Seeded scenarios for package ip27-router-h2: the router board on another node (0x3c430), the router lock (0x3c5cc), the router slot copy (0x3c8c8),
the router port fences (0x3c9b4), the meta port check (0x3cbac) and the matching router port (0x3cd44). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_bd import BUF, PRINTF, TOPO
from scenarios_ip27_router_r4 import reads
from scenarios_nw06 import seq

# 0x3c430: (blk, nasid, router, kind, module). The first record's header holds the entry count at +8; an entry is a type byte at +32, a node halfword at +34
# and a module byte at +40. 0x3c074 answers in turn.


def entries(count, rows):
    """`rows` is a list of (type, node, module) for entries 0 to len-1."""
    def init(r, a):
        out = [(TOPO + 8, struct.pack(">i", count))]
        for i, (t, node, mod) in enumerate(rows):
            e = TOPO + 512 * i
            out += [(e + 32, bytes([t])), (e + 34, struct.pack(">h", node)), (e + 40, bytes([mod]))]
        return out
    return init


def board(name, nasid, answers, count, rows, module=7, note=""):
    fuzz("ip27_router_h2.fn_3c430." + name, 0x3C430, 1, lambda r: (TOPO, nasid & M64, 0x1234, 49, module),
         {0x3C074: seq(4, answers), 0x4667C: (2, "z")}, init=entries(count, rows), ret_bits=64, noise=False, note=note)


board("first_works", 3, [0xABC0], 0, [], note="the first record is made: its address is given and nothing else runs")
board("no_entries", 3, [0], 0, [], note="none can be made and the block has no entries: 0")
board("negative_count", 3, [0], -2, [(1, 4, 7)], note="a negative entry count is no entries")
board("other_kinds", 3, [0], 3, [(2, 4, 7), (1, 5, 8), (3, 6, 7)], note="no hub entry of the module: 0 with no further tries")
board("other_node_works", 3, [0, 0x77], 3, [(2, 4, 7), (1, 5, 7), (1, 6, 7)], note="the first hub of the module has another node: the record is made there")
board("own_node_skipped", 5, [0, 0, 0x99], 3, [(1, 5, 7), (1, 6, 7), (1, 9, 7)], note="a hub on the node already tried is skipped, the next ones are tried")
board("tried_twice", 2, [0, 0, 0, 0], 4, [(1, 4, 7), (1, 4, 7), (1, 4, 7), (1, 70, 7)], note="a node that failed is not tried again; nodes in other words of the table")
board("node_above_table", 2, [0, 0, 0, 0], 4, [(1, 400, 7), (1, 400, 7), (1, 300, 7), (1, 319, 7)], note="nodes of 320 and up are never marked, so tried each time; 319 is the last in the table")
board("last_table_node", 2, [0, 0, 0, 0], 3, [(1, 319, 7), (1, 319, 7), (1, 319, 7)], note="node 319 is the last bit of the table: marked after one failure, skipped after")
board("nasid_255", 255, [0, 0, 0], 2, [(1, 255, 7), (1, 255, 7)], note="nasid 255 is the last one marked at the start")
board("negative_node", 2, [0, 0, 0], 2, [(1, -3, 7), (1, -3, 7)], note="a negative node: tried every time, marked at the wrapped address")
board("large_nasid", 300, [0, 0x66], 2, [(1, 4, 7), (1, 300, 7)], note="a nasid of 256 and up is not marked, so its own entry is tried")
board("module_differs", 3, [0, 0], 2, [(1, 4, 8), (1, 6, 7)], note="a hub of another module is skipped")

# 0x3c5cc: (route, step, limit). 0x1ddc8 writes the word and answers; the clock and the wait are stubs.


def lock(name, rows, times, note, step=25, limit=1000):
    fuzz("ip27_router_h2.fn_3c5cc." + name, 0x3C5CC, 1, lambda r: (0x4A0, step, limit),
         {0x1DDC8: ("callrng", 4, reads(*rows)), 0x5AD4C: seq(0, times), 0x5AD88: (1, "z")}, ret_bits=64, noise=False, note=note)


lock("locked_at_once", [(0, 0)], [100], "the register reads back clear: locked with no wait")
lock("locked_high_bits", [(0, 0xFFFF0000)], [100], "only the low 16 bits count")
lock("locked_second_try", [(0, 5), (0, 0)], [100, 150], "held once, then free after one wait")
lock("request_fails", [(-3, 0)], [100], "the request's negative code is given")
lock("request_fails_later", [(0, 1), (-11, 0)], [100, 150], "a failure after one wait")
lock("times_out", [(0, 1)], [100, 150, 99999], "never free: -9 once the clock passes the limit")
lock("times_out_at_limit", [(0, 1)], [100, 1100], "the clock exactly at the deadline is out of time")
lock("last_instant", [(0, 1), (0, 0)], [100, 1099], "one microsecond left: another try")

# 0x3c8c8: (blk, idx). 0x3c8a8 answers in turn (a positive byte or a failure); entry idx has its neighbour in the halfword at +144.


def slot(name, idx, nb, kind, rows, note, nbyte=0x5C):
    def init(r, a):
        e = TOPO + 512 * idx
        n = TOPO + 512 * (nb if nb >= 0 else 0)
        return [(e + 144, struct.pack(">h", nb)), (n + 32, bytes([kind])), (n + 44, bytes([nbyte]))] + [(e + 37, b"\xee"), (n + 37, b"\xdd")]
    fuzz("ip27_router_h2.fn_3c8c8." + name, 0x3C8C8, 1, lambda r: (TOPO, idx), {0x3C8A8: seq(2, rows), 0x57844: PRINTF}, init=init, out=[(TOPO, 2048)],
         ret_bits=0, noise=False, note=note)


slot("own_first", 1, 2, 1, [0x41], "the first halfword gives a number: stored, nothing else")
slot("own_second", 1, 2, 1, [0, 0x42], "the second halfword gives it")
slot("own_negative", 1, 2, 1, [-1 & M64, -4 & M64, 0], "negative answers count as none")
slot("no_neighbour", 1, -1, 1, [0, 0], "no neighbour: the first text")
slot("neighbour_hub", 1, 3, 1, [0, 0], "the neighbour is a hub: its byte 44 is copied")
slot("neighbour_first", 2, 4, 2, [0, 0, 0x43], "the neighbour's first halfword gives a number: both entries get it")
slot("neighbour_second", 2, 4, 2, [0, 0, 0, 0x44], "the neighbour's second halfword")
slot("neighbour_none", 2, 4, 2, [0, 0, 0, 0], "nothing anywhere: the second text")
slot("own_neighbour", 3, 3, 2, [0, 0, 0x45], "an entry that is its own neighbour")

# 0x3c9b4: (h, bits, clear, what, ports). 0x3c5cc, 0x3c5a8 and 0x5390c answer in turn; 0x53954 reads a register value.


def fence(name, bits, clear, what, ports, lock_rows=(0,), rd=((0, 0xF0F0),), wr=(0,), unlock=(0,), note=""):
    fuzz("ip27_router_h2.fn_3c9b4." + name, 0x3C9B4, 1, lambda r: (0x4A0, bits, clear, what, ports),
         {0x3C5CC: seq(3, [v & M64 for v in lock_rows]), 0x53954: ("callrng", 4, reads(*rd)), 0x5390C: seq(4, wr), 0x3C5A8: seq(1, unlock), 0x57844: PRINTF},
         ret_bits=64, noise=False, note=note)


fence("set_register", 0x3, 0, 1, 0, note="what 1: bits set in register 0x10, then unlocked")
fence("clear_register", 0x3, 1, 1, 0, note="clear 1 clears them instead")
fence("bits_masked", 0xFF, 0, 1, 0, rd=((0, 0),), note="only the low six bits are used")
fence("set_ports", 0x5, 0, 2, 0b101001, rd=((0, 0x0F), (0, 0x1F), (0, 0x2F)), note="what 2: registers of ports 1, 4 and 6")
fence("clear_ports", 0x5, 1, 2, 0b010110, rd=((0, 0xFF),), note="clearing on ports 2, 3 and 5")
fence("both_parts", 0x21, 0, 3, 0b000011, note="what 3 does both")
fence("no_part", 0x3, 0, 0, 0xFF, note="what 0: lock and unlock only")
fence("ports_none", 0x3, 0, 2, 0, note="no port in the mask")
fence("lock_fails", 0x3, 0, 3, 0x3F, lock_rows=(-5,), note="the lock fails: text and its code")
fence("read_fails", 0x3, 0, 1, 0, rd=((-2, 0),), note="a failed read stops with the unlock's code")
fence("write_fails", 0x3, 0, 1, 0, wr=(-7,), unlock=(0,), note="a failed write stops the work")
fence("port_read_fails", 0x3, 0, 3, 0b111, rd=((0, 1), (0, 2), (-4, 0)), note="a read of the third port fails")
fence("port_write_fails", 0x3, 1, 2, 0b111, wr=(0, -9), note="a write of the second port fails")
fence("unlock_fails", 0x3, 0, 1, 0, unlock=(-6 & M64,), note="the unlock fails: text and its code")

# 0x3cbac: (blk, rec, module, out). Record 0 is `rec`; its six halfwords at +32 name neighbours; a neighbour with bit 0 of +38 clear is chosen as it is,
# else its own links at +64 are searched.
OUT = BUF


def meta(name, links, flags, subs, mods, module, note, slots=None):
    """`links`: rec's six neighbour entries; `flags`: bit 0 of +38 per entry; `subs`: per entry the six links at +64; `mods`: byte +161 per entry."""
    def init(r, a):
        out = []
        for i, nb in enumerate(links):
            out.append((TOPO + 32 + 16 * i, struct.pack(">h", nb)))
        for e in range(1, 6):
            base = TOPO + 512 * e
            out += [(base + 38, struct.pack(">H", flags[e] | 0x40)), (base + 161, bytes([mods[e] & 0xFF])), (base + 37, bytes([0x30 + e])), (base + 162, bytes([0x50 + e]))]
            for j, nb in enumerate(subs.get(e, [-1] * 6)):
                out.append((base + 64 + 16 * j, struct.pack(">h", nb)))
        out.append((OUT, b"\xaa" * 8))
        return out
    fuzz("ip27_router_h2.fn_3cbac." + name, 0x3CBAC, 1, lambda r: (TOPO, TOPO, module & M64, OUT), {0x569CC: PRINTF}, init=init, out=[(OUT, 8)],
         ret_bits=64, noise=False, note=note)


NONE = [-1] * 6
meta("no_links", NONE, [0] * 6, {}, [0] * 6, 3, "no port has a neighbour: 0 and an empty mask")
meta("plain_match", [1, -1, 2, -1, -1, -1], [0, 0, 0, 0, 0, 0], {}, [0, 3, 4, 0, 0, 0], 3, "neighbours with bit 0 clear stand for themselves; one has the module: bit 0 set")
meta("plain_no_match", [1, 2, -1, -1, -1, -1], [0, 0, 0, 0, 0, 0], {}, [0, 3, 4, 0, 0, 0], 9, "no neighbour has the module: 0")
meta("through_meta", [1, -1, -1, -1, -1, -1], [0, 1, 0, 0, 0, 0], {1: [-1, 2, -1, -1, -1, -1]}, [0, 0, 6, 0, 0, 0], 6, "a neighbour with bit 0 set: its link to an entry with bit 0 clear is used and printed")
meta("through_meta_later_link", [-1, -1, -1, 1, -1, 1], [0, 1, 0, 0, 0, 0], {1: [-1, -1, -1, -1, 3, 2]}, [0, 0, 0, 5, 0, 0], 5, "the search goes past empty links; port 4 and 6 give the same entry")
meta("meta_all_meta", [1, -1, -1, -1, -1, -1], [0, 1, 1, 0, 0, 0], {1: [2, -1, 2, -1, -1, 2]}, [0, 0, 0, 0, 0, 0], 0, "every link of the meta entry leads to another meta entry: the last one looked at stands in")
meta("meta_no_links", [1, -1, -1, -1, -1, -1], [0, 1, 0, 0, 0, 0], {1: NONE}, [0, 0, 0, 0, 0, 0], 0, "the meta entry has no links: the entry before the block stands in")
meta("meta_stale_byte", [2, 1, -1, -1, -1, -1], [0, 1, 0, 0, 0, 0], {1: [-1, -1, -1, -1, -1, -1]}, [0, 0, 7, 0, 0, 0], 7, "a search that finds nothing keeps the byte of the earlier port")
meta("sign_extended", [1, -1, -1, -1, -1, -1], [0, 0, 0, 0, 0, 0], {}, [0, 0xF0, 0, 0, 0, 0], -16, "the byte is signed: module -16 matches 0xF0")

# 0x3cd44: (blk, a, b). Entry b's links at +64 (halfwords, 16 apart); the neighbour must be type 2 with the doubleword at +40 of entry a.


def port(name, a_key, subs, kinds, keys, note):
    def init(r, a):
        out = []
        for e in range(6):
            base = TOPO + 512 * e
            out += [(base + 32, bytes([kinds[e]])), (base + 40, struct.pack(">Q", keys[e]))]
        out += [(TOPO + 512 * 1 + 40, struct.pack(">Q", a_key))]
        for j, nb in enumerate(subs):
            out.append((TOPO + 512 * 5 + 64 + 16 * j, struct.pack(">h", nb)))
        return out
    fuzz("ip27_router_h2.fn_3cd44." + name, 0x3CD44, 1, lambda r: (TOPO, 1, 5), {}, init=init, ret_bits=64, noise=False, note=note)


KEY = 0x1122334455667788
port("first_port", KEY, [2, -1, -1, -1, -1, -1], [0, 2, 2, 0, 0, 1], [0, KEY, KEY, 0, 0, 0], "the first link leads to a router with the same key: 1")
port("last_port", KEY, [-1, -1, -1, -1, -1, 3], [0, 2, 0, 2, 0, 1], [0, KEY, 0, KEY, 0, 0], "only the sixth link: 6")
port("none", KEY, NONE, [0, 2, 2, 2, 0, 1], [0, KEY, KEY, KEY, 0, 0], "no links: 0")
port("wrong_kind", KEY, [2, 3, -1, -1, -1, -1], [0, 2, 1, 1, 0, 1], [0, KEY, KEY, KEY, 0, 0], "neighbours of another type are skipped")
port("wrong_key", KEY, [2, 3, 4, -1, -1, -1], [0, 2, 2, 2, 2, 1], [0, KEY, KEY ^ 1, KEY ^ (1 << 63), KEY, 0], "a key that differs in the first or last byte is skipped: port 3 matches")
port("second_link", KEY, [-1, 4, 2, -1, -1, -1], [0, 2, 2, 0, 2, 1], [0, KEY, KEY, 0, KEY, 0], "empty first link, the second matches: 2")
