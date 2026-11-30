"""Seeded scenarios for package ip27-flash-cache-1: the flash error texts, the remote PROM update, and the cache
line printers and dump commands (0x1c0d8-0x1c120, 0x1c400, 0x5464, 0x2e924-0x2ef98).

Every callee is stubbed, so each scenario runs one routine and compares its stores, calls and return with SGI's."""
import random

from fuzz import FZ, fuzz, rand_bytes
from harness import M64, Scenario, Stub
from scenarios import GP, NI, add, frame_printf, in_frame

ARGS = FZ + 0x100
DATA = FZ + 0x1000


def w32(v):
    return (v & 0xFFFFFFFF).to_bytes(4, "big")


# The error texts: one run each, a gp slot plus a constant.
for off, nm in ((0x1C0D8, "none"), (0x1C0E4, "no_response"), (0x1C0F0, "zero_to_one"), (0x1C0FC, "verify_failed"),
                (0x1C108, "aborted"), (0x1C114, "unknown_chip"), (0x1C120, "odd_length")):
    fuzz("ip27fc1.fn_%05x.text_%s" % (off, nm), off, 1, lambda r: (), {}, noise=False, note="the address of the text")


# 0x1c400: the remote PROM update.
def chip_stub(rng):
    """0x2ad8c: a chip answer (none, unknown, an error), and the two ids it leaves through its pointers."""
    code = rng.choice((0, 0, -6, -6, -1, -3))
    a, b = rng.getrandbits(32), rng.getrandbits(32)

    def run(m, args):
        m.model.write(args[1], w32(a))
        m.model.write(args[2], w32(b))
        return code & M64
    return run


def move_stub(m, args):
    """0x549dc: the PROM image is not backed, so its bytes come from the address; RAM sources are copied."""
    dst, src, n = args[0], args[1], args[2]
    if src >= 0xFFFFFFFF00000000:
        data = m.model.read(src, n)
    else:
        data = bytes((src + i) * 7 & 0xFF for i in range(n))
    m.model.write(dst, data)
    return dst


def chunk_view(m, args):
    """0x1be24: the offset, the length and the bytes it is asked to program."""
    return ("frame", args[1], args[3], bytes(m.model.read(args[2], min(args[3], 512))))


def count(m, key):
    """The call number of this stub in this run (the stock and the rebuilt run share the stub, not the machine)."""
    st = m.model.__dict__.setdefault("fc1_calls", {})
    st[key] = st.get(key, 0) + 1
    return st[key]


def program_stub(rng):
    fail = rng.choice((0, 0, 0, -4, -9))
    at = rng.randrange(0, 4)

    def run(m, args):
        return (fail if count(m, "program") > at else 0) & M64
    return run


def open_log_view(m, args):
    return (bytes(m.model.read(args[0], 104)), args[1], args[2])


def open_log_stub(rng):
    first, second = rng.choice((-2, -2, 0, 7)), rng.choice((0, 3, -2))

    def run(m, args):
        return (first if count(m, "log") == 1 else second) & M64
    return run


def image_end(rng, a):
    n = rng.choice((0, 1, 80, 255, 256, 257, 600, 1000))
    return [(0xDD090, (0xC00000001FC00000 + n).to_bytes(8, "big"))]


def update_init(rng, a):
    node = rng.choice((0, 3, 17, 0x7F, 0xFF, 0x8001))
    return [(ARGS, node.to_bytes(2, "big")), (ARGS + 8, rand_bytes(rng, 80))]


UPDATE_CALLEES = {
    0x2AD8C: ("callrng", 3, chip_stub), 0x1C09C: (1, "s"), 0x57844: "printf", 0x5AB14: (1, "s"), 0x5AB98: (3, "s"),
    0x5AD4C: (0, "a"), 0x1BE78: (2, "g"), 0x549DC: ("call", 3, move_stub), 0x1BE24: ("callrngview", 4, program_stub, chunk_view),
    0x1BC5C: ("callrngview", 3, open_log_stub, open_log_view),
}
fuzz("ip27fc1.fn_1c400.update_remote_prom", 0x1C400, 40, lambda r: (r.getrandbits(64), ARGS), UPDATE_CALLEES, noise=False, ret_bits=64,
     init=update_init, patch=image_end, dev=lambda r, a: {0x900000001000009C: r.choice((0, 1, 2, r.getrandbits(32))), 0x900000001000008C: r.getrandbits(32)},
     note="no chip, an unknown chip, errors; an image of none to a thousand bytes; mode word zero and set; erase and program failures; log reset")


# 0x1c400 once with an image long enough to print the 64 KB progress line.
def long_image(rng, a):
    return [(0xDD090, (0xC00000001FC00000 + 0x10100).to_bytes(8, "big"))]


fuzz("ip27fc1.fn_1c400.update_long_image", 0x1C400, 1, lambda r: (r.getrandbits(64), ARGS),
     {**UPDATE_CALLEES, 0x2AD8C: ("callrng", 3, lambda rng: lambda m, args: 0), 0x1BE24: (4, "z"), 0x549DC: ("call", 3, move_stub)},
     noise=False, ret_bits=64, init=update_init, patch=long_image, budget=2000000,
     dev=lambda r, a: {0x900000001000009C: 0, 0x900000001000008C: 5}, note="a 0x10100-byte image: the progress line at 0x10000 and at the end")


# 0x5464: new stack, the three cache clears, the node number from the network interface status.
def pod_scenario(i, top, ni):
    s = Stub(0, 4, "fn_3866c", in_frame, stop=True)
    add(Scenario("ip27fc1.fn_05464.enter_pod_%d" % i, 0x5464, args=(top,), regs={"gp": GP}, ram=[(FZ, FZ + 0x10000)],
                 dev={NI: ni}, ret_bits=0, note="the node number in bits 15:8 of the status word, a new stack below the given top",
                 stubs={0x3470: Stub(0, 0, "fn_03470"), 0x34EC: Stub(0, 0, "fn_034ec"), 0x356C: Stub(0, 0, "fn_0356c"),
                        0x4004: Stub(0, 1, "fn_04004"), 0x58438: Stub(0, 2, "fn_58438"), 0x3866C: s}))


for i, (top, ni) in enumerate(((FZ + 0x8000, 0x1200), (FZ + 0x4000, 0xFF00), (FZ + 0x9000, 0xFFFFFFFFFFFFFFFF), (FZ + 0x6000, 0))):
    pod_scenario(i, top, ni)


# 0x2e924: the secondary cache line: tag only, and tag with the 128 data bytes.
def data_init(rng, a):
    return [(DATA, rand_bytes(rng, 256))]


fuzz("ip27fc1.fn_2e924.print_secondary_cache_line", 0x2E924, 16,
     lambda r: (r.getrandbits(64), r.getrandbits(64), r.choice((0, DATA))), {0x57844: "printf"}, noise=False, ret_bits=0, init=data_init,
     note="every tag field, the tag line and the 8 data lines")

# 0x2ea24 and 0x2ebd0: both ways of a line by the popped index.
for off, callee, nm in ((0x2EA24, 0x2EC14, "secondary"), (0x2EBD0, 0x2EE64, "dcache")):
    fuzz("ip27fc1.fn_%05x.dump_%s_index" % (off, nm), off, 6, lambda r: (r.getrandbits(8),), {0x32CBC: (1, "a"), callee: (3, "a")}, noise=False, ret_bits=0,
         note="the popped index passed on for way 0 and way 1")

# 0x2eaac: a primary cache tag and its data.
fuzz("ip27fc1.fn_2eaac.print_primary_cache_line", 0x2EAAC, 20,
     lambda r: (r.getrandbits(64), r.getrandbits(64), r.choice((0, DATA)), r.choice((0, 16, 32, 64))), {0x57844: "printf"}, noise=False, ret_bits=0, init=data_init,
     note="every tag field, the length masking the index, no data and 1 to 4 data lines")


# 0x2ed5c and 0x2ee64: one line of the instruction and data caches.
def size_stub(*sizes):
    def make(rng):
        size = rng.choice(sizes)
        return lambda m, args: size
    return make


for off, size_fn, read_fn, sizes, nm in ((0x2ED5C, 0x3090, 0x3C40, (0x8000, 0x4000, 0, 0x1000), "icache"), (0x2EE64, 0x30B4, 0x3C88, (0x8000, 0x4000, 0, 0x1000), "dcache")):
    fuzz("ip27fc1.fn_%05x.read_print_%s_line" % (off, nm), off, 16,
         lambda r: (r.choice((0, 1, 5, 127, 255, 511, 512, 600, M64)), r.choice((0, 1)), r.choice((0, 1))),
         {size_fn: ("callrng", 0, size_stub(*sizes)), read_fn: (2, "a"), 0x2EAAC: (4, "a")}, noise=False, ret_bits=64,
         note="an index inside and past the cache, both ways, with and without the data buffer")

# 0x2ef14: every line of the data cache, both ways.
fuzz("ip27fc1.fn_2ef14.dump_all_dcache", 0x2EF14, 6, lambda r: (r.choice((0, 1)),),
     {0x30B4: ("callrng", 0, size_stub(0x40, 0x100, 0, 0x20)), 0x2EE64: (3, "a")}, noise=False, ret_bits=0,
     note="no lines up to 8, with and without data")

# 0x2ee0c and 0x2ef98: the dump commands: a line by the popped index, or the whole cache.
fuzz("ip27fc1.fn_2ee0c.dump_icache_command", 0x2EE0C, 8, lambda r: (r.getrandbits(8), r.choice((0, 1))),
     {0x32CBC: (1, "a"), 0x2ED5C: (3, "a"), 0x57844: "printf"}, noise=False, ret_bits=0, note="the not-implemented text, and both ways of one line")
fuzz("ip27fc1.fn_2ef98.dump_dcache_command", 0x2EF98, 8, lambda r: (r.getrandbits(8), r.choice((0, 1))),
     {0x32CBC: (1, "a"), 0x2EE64: (3, "a"), 0x2EF14: (1, "a")}, noise=False, ret_bits=0, note="the whole cache dump, and both ways of one line")
