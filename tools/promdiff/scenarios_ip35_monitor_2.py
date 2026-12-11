"""Package monitor-2 of the IP35 PROM rebuild: more debug monitor routines in ip35/prom/src/monitor.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x28960: the node is popped from the command or is the local one; 16 bits, sign-extended, go to 0x28050 with a gp word
for i, (flag, popped, local) in enumerate([(1, 0x12, 5), (1, 0xFFFF8000, 5), (0, 0x12, 0x7F), (0, 7, 0x1_8001), (5, 0x1234_5678_9ABC, 0), (0, 0, 3)]):
    add(Scenario(name="monitor.crb_table_command.%d" % i, function=0x28960, args=(BUF + 0x40, flag), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=[(GP - 31472, dword(0x1122334455667788 + i))],
                 stubs={0x3D28C: Stub(ret=popped, args=1), 0x6B5D0: Stub(ret=local, args=0), 0x28050: Stub(ret=0, args=2)},
                 note="the flag takes the node from the command, else it is the local node; the table pointer is the gp word at -31472"))


POOL = 0xC000_0000_1FC7_6FA8
OUT = BUF + 0x400


def msg_view(m, a):
    """The format's offset in the pool and, for the formats that name the option text, that text."""
    if a[0] - POOL in (13352, 13376, 13400):
        return (a[0], bytes(m.model.read(a[1], 6)).hex())
    return (a[0],)


def texts(*items):
    """A 3c7a4 stub: each call writes the next text (the last repeats) into the buffer."""
    def f(m, a):
        n = m.state.get("texts", 0)
        m.state["texts"] = n + 1
        m.model.write(a[1], items[min(n, len(items) - 1)] + b"\0")
        return 0
    return f


def parses(*items):
    """A 683b8 stub: each call returns the next (value, progress), storing the end pointer past the text when it made progress."""
    def f(m, a):
        n = m.state.get("parses", 0)
        m.state["parses"] = n + 1
        value, progress = items[min(n, len(items) - 1)]
        m.model.write(a[1], dword(a[0] + (1 if progress else 0)))
        return value
    return f


# ---- 0xfb58: option letters and numbers into four output words
PTRS = (OUT, OUT + 8, OUT + 16, OUT + 24)
CASES = [
    ([], [], PTRS),
    ([b"N7"], [(7, 1)], PTRS),
    ([b"n0"], [(0, 1)], PTRS),
    ([b"n0"], [(0, 0)], PTRS),
    ([b"N255"], [(255, 1)], PTRS),
    ([b"N256"], [(256, 1)], PTRS),
    ([b"N-5"], [(M64 - 4, 1)], PTRS),
    ([b"N65535"], [(0xFFFF, 1)], PTRS),
    ([b"B5"], [(5, 1)], PTRS),
    ([b"b6", b"p7"], [(6, 1), (7, 1)], PTRS),
    ([b"B7"], [(7, 1)], PTRS),
    ([b"B0"], [(0, 0)], PTRS),
    ([b"B0"], [(0, 1)], PTRS),
    ([b"B3"], [(3, 1)], (OUT, OUT + 8, 0, OUT + 24)),
    ([b"P8"], [(8, 1)], PTRS),
    ([b"p0"], [(0, 0)], PTRS),
    ([b"P0"], [(0, 1)], PTRS),
    ([b"p4"], [(4, 1)], (OUT, OUT + 8, OUT + 16, 0)),
    ([b"MH"], [], PTRS),
    ([b"mm"], [], PTRS),
    ([b"Mn"], [], PTRS),
    ([b"mX"], [], PTRS),
    ([b"Mq"], [], PTRS),
    ([b"M"], [], PTRS),
    ([b"MI", b"B1"], [(1, 1)], PTRS),
    ([b"Z"], [], PTRS),
    ([b"c"], [], PTRS),
    ([b"@"], [], PTRS),
    ([b"B2", b"N9", b"MX", b"P1"], [(2, 1), (9, 1), (1, 1)], PTRS),
    ([b"B2", b"Nx", b"MX"], [(2, 1), (0, 0)], PTRS),
]
for i, (opts, nums, ptrs) in enumerate(CASES):
    add(Scenario(name="monitor.slot_command.%d" % i, function=0xFB58, args=(BUF + 0x40, len(opts), ptrs[0], ptrs[1], ptrs[2], ptrs[3]), ram=RAM,
                 init=[(OUT, b"\xaa" * 32)], out=[(OUT, 32)],
                 stubs={0x3C7A4: Stub(ret=texts(*opts or [b""]), args=2, view=lambda m, a: (a[0],)),
                        0x683B8: Stub(ret=parses(*nums or [(0, 0)]), args=3, view=lambda m, a: (bytes(m.model.read(a[0], 6)).hex(), a[2])),
                        0x680CC: Stub(ret=0, args=2, view=msg_view)},
                 note="B, N, P store a number (even a bad one) and check its range; M picks a mode letter; anything else is an error that returns 0"))

# ---- 0x1502c: a CPU console session on a node's port
ARGS = BUF + 0x800
for i, (flag, letter, node, words, keys, polls) in enumerate([
        (0, b"A", 0, [-1], [4], [0]),
        (1, b"A", 0x1234_5678_0000_0003, [-1], [4], [1]),
        (1, b"d", 0xFFFF8003, [7, 8, -1], [0x41, 4], [0, 1, 1]),
        (1, b"B", 5, [3] * 25, [4], [1]),
        (1, b"c", 0x7FFF, [-1], [0x61, 0x62, 4], [1, 1, 1]),
        (1, b"E", 0, [-1], [4], [1]),
        (1, b"", 0, [-1], [4], [1]),
        (1, b"b", 0xFFFF, [5, -1, -1, 6, -1], [4], [0, 0, 1])]):
    add(Scenario(name="monitor.talk_to_cpu_command.%d" % i, function=0x1502C, args=(ARGS, flag), ram=RAM, ret_bits=0,
                 stubs={0x3C7A4: Stub(ret=texts(letter), args=2, view=lambda m, a: (a[0],)), 0x3D28C: Stub(ret=node, args=1),
                        0x697BC: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=3, view=lambda m, a: a if a[0] - POOL == 12688 else (a[0],)), 0x43770: Stub(ret=0, args=3),
                        0x14F58: Stub(ret=[w & M64 for w in words], args=2), 0x3C9AC: Stub(ret=0, args=1), 0x6B79C: Stub(ret=0, args=1),
                        0x64F48: Stub(ret=0, args=0), 0x50CC4: Stub(ret=polls, args=0), 0x50C9C: Stub(ret=keys, args=0),
                        0x14D9C: Stub(ret=0, args=3)},
                 note="a CPU letter picks the port; ready words echo up to 20 at a time, each console key goes out until Control-D, then the port closes"))


# ---- 0x15218 and 0x15480: the directory listings, with the pager stubbed
def entries(seed):
    """Directory entries: every low-bit pattern and state, the other bits seeded."""
    def f(m, a, w):
        v = mix(seed, a, w)
        return (v & ~3) | ((a >> 7) & 3) if w == 8 else v
    return f


NODE = 5 << 33
for i, (want, start, size, pages) in enumerate([(-1, NODE | 0x1000, 0x2000, [1]), (1, NODE | 0x1000, 0x1000, [1]), (2, NODE, 0x2000, [1]),
                                                (3, 0x7F << 33, 0x1000, [1]), (4, 0x10000, 0x1000, [1]), (7, 0x40, 0x1000, [1]),
                                                (9, 0x2000, 0x1000, [1]), (-1, NODE | 0x80, 0x1000, [1, 1, 0]), (0, 0x100, 0, [1]),
                                                (-1, 0xFF_FFFF_F000, 0x2000, [1]), (5, 0x180, 0x1800, [1])]):
    for fn, name in ((0x15218, "print_standard_directory_entries"), (0x15480, "print_premium_directory_entries")):
        add(Scenario(name="monitor.%s.%d" % (name, i), function=fn, args=(want & M64, start, size), ram=RAM, ret_bits=64,
                     dev_default=entries(i), budget=2_000_000,
                     stubs={0x3D304: Stub(ret=pages, args=2, view=lambda m, a: (a[1],)), 0x680CC: Stub(ret=0, args=7)},
                     note="a line of every 128 bytes whose state is wanted, 4096 bytes at a time, ended early when the pager says stop"))
