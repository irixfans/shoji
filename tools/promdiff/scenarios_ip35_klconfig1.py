"""Package klconfig-1 of the IP35 PROM rebuild: ten configuration record routines in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; the router path search runs SGI's path append (0x58268) and nibble search (0x27484) on both sides.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


KSEG = 0x9600000000000000
POOL = 0xC000_0000_1FC7_EFA8
REC = BUF + 0x1000


def node_ram(*nodes):
    """Windows over the first 0x8000 bytes of each node's configuration area."""
    return [(KSEG + (n << 33), KSEG + (n << 33) + 0x8000) for n in nodes]


# ---- 0x6000, 0x60dc
for i, v in enumerate((0, 0x1FF, 0x80, 0xFFFFFFFFFFFFFF55, 0x123456789ABCDEF0)):
    add(Scenario(name="klconfig.read_status_byte.%d" % i, function=0x6000, ram=RAM, init=[(REC, dword(v))],
                 stubs={0x294EC: Stub(ret=REC, args=0)}, note="the low byte of the doubleword the block pointer names"))

for i, polls in enumerate((0, 1, 1999, 2000, 2001, 4000, 4001, 6500)):
    add(Scenario(name="klconfig.wait_status_ready.%d" % i, function=0x60DC, budget=400000,
                 stubs={0x6024: Stub(ret=[0] * polls + [1], args=0), 0x6B54C: Stub(ret=0, args=1), 0x6000: Stub(ret=0x40 + i, args=0)},
                 note="polled in rounds of 2000, a progress code written between rounds (0xc0, 0xf3 alternating), then 0x6000's byte"))

# ---- 0x44d68
for i, b in enumerate((0x00, 0x01, 0xFF, 0xFE, 0x55, 0xAA, 0x80)):
    add(Scenario(name="klconfig.clear_record_flag.%d" % i, function=0x44D68, args=(REC,), ram=RAM, ret_bits=0,
                 init=[(REC + 8, bytes([0x11, b, 0x22, 0x33]))], out=[(REC, 16)], note="bit 0 of the byte at +9 cleared, the rest left"))

# ---- 0x1c924
TABLE_CODES = (0x100, 0x110, 0x111, 0x120, 0x127, 0x200, 0x210, 0x400, 0x410, 0x421, 0x422, 0x800)
for i, code in enumerate(TABLE_CODES + (0, 0x300, 0x3FF, 0x301, 0x1300, 0x112, 0xFFFFFFFF00000100, 0x100000100, M64, 0x2FF, 0x400 + (1 << 31))):
    add(Scenario(name="klconfig.component_name.%d" % i, function=0x1C924, args=(code,), note="the table entry with that id, else one of two texts by the 0xf00 bits"))

# ---- 0x7474
FIELDS = [random.Random(7).getrandbits(64) for _ in range(6)]
REGS = [0, M64, 1 << 48, 1 << 49, 1 << 50, 1 << 51, 0xF << 48, 3 << 52, 1 << 52, 2 << 52, 3 << 54, 1 << 56, 2 << 58, 3 << 60, 1 << 62,
        2 << 62, 3 << 62, 0xFFFF << 48, 0x5555 << 48, 0xAAAA << 48, 0xFFFFFFFFFFFF, (1 << 48) | (1 << 62), (2 << 52) | (3 << 56) | (1 << 60)] + FIELDS
for i, reg in enumerate(REGS):
    add(Scenario(name="klconfig.print_pi_error_bits.%d" % i, function=0x7474, args=(reg,), ret_bits=0,
                 stubs={0xAC34: Stub(ret=0, args=3)}, note="a line for each of bits 48 to 51 set and for each non-zero two-bit field from bit 52"))

# ---- 0x9ed4
BASE = BUF + 0x2000
for i, (flags, base, level) in enumerate([(0, BASE, 0), (1, BASE, 1), (2, BASE + 8, 0xFFFFFFFF), (3, BASE, 7), (0xFFFFFFFE, BASE, M64), (0x80000001, BASE + 0x10, 3)]):
    stubs = {0xAC34: Stub(ret=0, args=2), 0x970C: Stub(ret=0, args=3), 0x8CA0: Stub(ret=0, args=1), 0x8720: Stub(ret=0, args=3),
             0x80B8: Stub(ret=0, args=1), 0x7D14: Stub(ret=0, args=1), 0x79DC: Stub(ret=0, args=1)}
    add(Scenario(name="klconfig.print_hub_error_blocks.%d" % i, function=0x9ED4, args=(base, REC, level), ram=RAM, ret_bits=0,
                 init=[(REC + 12, word(flags))], stubs=stubs, note="the blocks at +8 from the base, or from +632 when bit 0 of the word at +12 is set"))

# ---- 0xb020, 0xb370: the router path search and its driver
ROUTER_KIND = 0x30


class Net:
    """A few routers laid out in the node windows, each with eight ports; 0x5f778 gives a router's port block."""

    def __init__(self, seed, count, nodes=(0, 1)):
        r = random.Random(seed)
        self.r = r
        self.count = count
        self.init = []
        self.addr, self.ports, self.node_of = {}, {}, {}
        for i in range(count):
            n = r.choice(nodes)
            self.node_of[i] = n
            self.addr[i] = KSEG + (n << 33) + 0x1000 + i * 0x200
            self.ports[i] = KSEG + (n << 33) + 0x4000 + i * 0x200 + 64
        keys = r.sample(range(1, 40), count)
        self.keys = keys
        for i in range(count):
            kind = ROUTER_KIND if r.random() < 0.85 else r.choice((0x10, 0x20, 0x40, 0x90))
            self.init.append((self.addr[i] + 4, bytes([0, kind | r.randrange(16)])))
            self.init.append((self.addr[i] + 24, dword(keys[i])))
            for p in range(8):
                e = self.ports[i] - 8 * p
                if r.random() < 0.55:
                    j = r.randrange(count)
                    off = 0x1000 + j * 0x200
                    self.init.append((e + 136, half(self.node_of[j])))
                    self.init.append((e + 140, word(off)))
                else:
                    self.init.append((e + 136, half(0xFFFF)))
                    self.init.append((e + 140, word(0)))

    def blocks(self, none=()):
        mp = {self.addr[i]: (0 if i in none else self.ports[i]) for i in range(self.count)}
        return lambda m, a: mp.get(a[0], 0)


def router_scn(name, net, start, target, depth, path, hops, none=(), note=""):
    nodes = sorted(set(net.node_of.values()))
    scn = Scenario(name=name, function=0xB020, args=(net.addr[start], net.addr[target], depth, path, BUF + 0x100), ram=RAM + node_ram(*nodes),
                   init=net.init + [(BUF + 0x100, word(hops))], out=[(BUF + 0x100, 4)], real=(0x58268, 0x27484),
                   stubs={0x5F778: Stub(ret=net.blocks(none), args=2)}, budget=400000, note=note)
    return add(scn)


for seed in range(24):
    net = Net(seed, 3 + seed % 3)
    r = random.Random(1000 + seed)
    router_scn("klconfig.find_router_path.%d" % seed, net, 0, r.randrange(net.count), r.choice((1, 2, 3, 5, 0, M64)), r.choice((0, 0x21, 0x543210)),
               r.choice((0, 0, 1, 2, 5)), none=(r.randrange(net.count),) if seed % 4 == 3 else (),
               note="a depth-limited walk over the ports, matches counted down in the hop count")
net = Net(99, 4)
router_scn("klconfig.find_router_path.no_ports", net, 0, 1, 3, 0, 0, none=(0,), note="no port block: -1")

BLK = BUF + 0x3000
for i, (hops, kinds, calls) in enumerate([
        (0, (5, 5), None), (0, (0x11, 0x10), "blk_none"), (0, (0x11, 0x10), "node_ffff"), (0, (0x11, 0x10), "redirect"),
        (0, (0x11, 0x10), "redirect_key"), (3, (0x11, 0x10), "redirect_key"), (0, (5, 5), "keys_equal"), (4, (5, 5), "keys_equal"),
        (2, (0x11, 5), "two_17"), (0, (5, 5), "path1"), (0, (5, 5), "path4"), (0, (5, 5), "path14"), (0, (5, 5), "never"),
        (2, (5, 5), "never"), (M64, (5, 5), "never"), (2, (5, 5), "moved"), (2, (5, 5), "moved_late"), (0, (5, 5), "moved")]):
    a_key, b_key = (7, 7) if calls == "keys_equal" else (7, 9)
    rec_a, rec_b = BUF + 0x400, BUF + 0x600
    redirect = KSEG + 0x1800
    paths = {"path1": [1], "path4": [M64] * 3 + [0x1234], "path14": [M64] * 13 + [0x55]}.get(calls, [M64])

    def b020(m, a, calls=calls, hops=hops, paths=paths):
        n = m.state.get("b020", 0)
        m.state["b020"] = n + 1
        if calls and calls.startswith("moved") and (n == 0 or calls == "moved_late" and n == 3):
            m.model.write(a[4], word(int.from_bytes(bytes(m.model.read(a[4], 4)), "big") - 1))
        return paths[min(n, len(paths) - 1)]

    init = [(rec_a + 5, bytes([kinds[0]])), (rec_a + 24, dword(a_key)), (rec_a + 32, half(0x1234 + i)), (rec_b + 5, bytes([kinds[1]])), (rec_b + 24, dword(b_key)),
            (BLK + 60, half(0xFFFF if calls == "node_ffff" else 0)), (BLK + 64, word(0x1800)),
            (redirect + 5, bytes([0x11 if calls == "two_17" else 0x30])), (redirect + 24, dword(9 if calls != "redirect_key" else 7))]
    add(Scenario(name="klconfig.find_path_between_records.%d" % i, function=0xB370, args=(rec_a, rec_b, hops), ram=RAM + node_ram(0), init=init, budget=400000,
                 stubs={0x5F778: Stub(ret=0 if calls == "blk_none" else BLK, args=2),
                        0xB020: Stub(ret=b020, args=5, view=lambda m, a: a[:4] + (int.from_bytes(bytes(m.model.read(a[4], 4)), "big"),)),
                        0x20920: Stub(ret=0x7700 + i, args=1), 0x680CC: Stub(ret=0, args=2)},
                 note="same key 0; a kind 17 record redirected through its block; depths 1 to 14; a moved hop count ends the search"))

# ---- 0xb9e0
LIST = KSEG + 0x2000
for i, (nasid, kinds, count, five, path) in enumerate([
        (0, (9, 9, 9), 3, [0x55, 0], [M64]), (0, (9, 9, 9), 3, [0x55, 0x66, 0x77], [M64, 5, M64]), (1, (9, 1, 9), 3, [0x66], [3]),
        (2, (1, 2, 3), 3, [0x66], [3]), (3, (9,), 0, [0x66], [3]), (5, (9, 9, 9, 9), 4, [0, 0, 0, 0], [3]), (1, (9, 9, 9, 9), 4, [0x70, 0x71, 0x72, 0x73], [0, 1, M64, 2]),
        (0x7F, (9,), 1, [0x80], [0x12])]):
    for variant in range(2):
        ram = RAM + node_ram(0, 1, 2, 3) + [(KSEG + (nasid << 33), KSEG + (nasid << 33) + 0x8000)]
        init = [(LIST + 23, bytes([count])), (LIST + 0x100, bytes([0]))]
        for k, kind in enumerate(kinds):
            off = 0x2400 + 0x40 * k
            init += [(LIST + 36 + 4 * k, word(off)), (KSEG + off, bytes([kind])), (KSEG + off + 48, word(0x2800 + 8 * k))]
        reg = 0x3000
        init += [(KSEG + (nasid << 33) + 0x2000 + 72, dword(reg))]
        w = 0 if variant else 0x3400
        init += [(KSEG + (nasid << 33) + reg + 20, word(w))]
        if nasid >= 4:
            init += [(KSEG + (nasid << 33) + 0x2000 + 72, dword(reg))]
        add(Scenario(name="klconfig.route_list_entries.%d.%d" % (i, variant), function=0xB9E0, args=(nasid, LIST), ram=ram, ret_bits=0, init=init,
                     stubs={0x5442C: Stub(ret=five, args=2), 0xB370: Stub(ret=path, args=3), 0xB1EC: Stub(ret=0, args=3)},
                     note="each entry whose record starts with 9 asks for the kind 17 record of the node's table, then the path, then 0xb1ec"))
