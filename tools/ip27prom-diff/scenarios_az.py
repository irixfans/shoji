"""Seeded random scenarios for package az: 27 functions no slice runs (0x2a60 to 0xa394).

0x5840 and 0x5884 end in `tlbr`, which the harness does not model, so only the byte comparison covers them. 0x4884 never returns on its own:
the launch scenario ends it by patching the loop-back jump to a stub that stops the run."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import KSEG1, M64, Scenario, Stub
from scenarios import ALL, NODE_RAM, add


def entries(table, real=()):
    """Starts the scenarios whose names begin with a key at that offset inside the function, with `real` callees run as SGI's code."""
    for s in ALL:
        for prefix, off in table.items():
            if s.name.startswith(prefix):
                s.entry, s.real = off, real


BUF = FZ + 0x400
LOCAL = 0x9200000001000000
HOOK = KSEG1 + 0x3470                      # a function start the scenarios stub: a callback pointer lands there
COUNTER = 0x9200000001030100
BE8 = lambda v: struct.pack(">Q", v & M64)
BE4 = lambda v: struct.pack(">I", v & 0xFFFFFFFF)

# 0x2a60, 0x2b54, 0x2c48: the exception stops, with a handler in $f2, one in $f1 or neither.
for off, name in ((0x2A60, "stop_243"), (0x2B54, "stop_244"), (0x2C48, "stop_245")):
    fuzz("az.fn_%05x.exception_%s" % (off, name), off, 6, lambda r: (),
         {0x3470: (2, "s"), 0x5AEA4: (2, "s"), 0x50C8: (0, "z"), 0x5914: (0, "z"), 0x2788: (2, "s")}, noise=False, ret_bits=0, fout=(1, 2, 31),
         regs=lambda r, a: {"f2": r.choice((0, HOOK)), "f1": r.choice((0, r.getrandbits(40) | 1))},
         cp0=lambda r, a: {(12, 0): [r.getrandbits(32) & 0xFF00], **{(c, 0): [r.getrandbits(32)] for c in (13, 14, 8)}}, note="the handler in $f2 runs, else the one in $f1, else the report")

for s in ALL:       # the report routine never returns, and the registers the calls before it leave in `ra` would send a stub back into the loop
    if s.name.startswith(("az.fn_02a60", "az.fn_02b54", "az.fn_02c48")):
        s.stubs[0x2788] = Stub(0, 2, "fn_02788", stop=True)

# 0x4884: the launch mailbox. The wait ends at once (the register bit reads 1); a hook writes the launch words when the marker 0x46 is stored.
NODE_BLOCK = 0x10000


def launch_scn(i, node, tgt_ok, comp_ok, sp, gp, machine_word):
    base = NODE_RAM + (node << 32)
    hdr = base + 0x2000
    blk = base + NODE_BLOCK

    def on_write(m, ea, n, v):
        if v == 0x46 and (ea & 0xFFFFFFFFFFFF0000) == 0x9200000001220000:
            t6 = HOOK
            words = [1, t6, (~t6 if comp_ok else 0x1234) & M64, 0x77, sp, gp]
            m.model.write(blk + 8, b"".join(BE8(w) for w in words))

    return add(Scenario(
        "az.fn_04884.launch_%d" % i, 0x4884, ram=[(NODE_RAM, NODE_RAM + 0x40000), (NODE_RAM + (2 << 32), NODE_RAM + (2 << 32) + 0x40000)],
        init=[(NODE_RAM + (n << 32) + 0x2000 + o, BE8(NODE_BLOCK if o == 8 else 0)) for n in (0, 2) for o in (8, 40)],
        dev={0x9200000001600000: node << 8, LOCAL + 0x20: tgt_ok, 0x9000000010000090: machine_word, LOCAL + 0x98: [0, 0, M64], LOCAL + 0xA0: [0, 0, M64]},
        dev_default=lambda m, a, w: 0, on_dev_write=on_write, real=(0x4848, 0x4800), patch=[(0x4BC8, BE4(0x08000000 | (0x1FC034EC >> 2)))],
        stubs={0x3470: Stub(5, 1, "fn_03470"), 0x34EC: Stub(0, 0, "fn_034ec", stop=True)}, out=[(blk, 80)], ret_bits=0,
        note="the block cleared, the markers 0x45 to 0x48 written, the launched hook called with sp and gp when given, a bad complement word restarting"))


for i, args in enumerate([(0, 0, 0, 0, 0, 0), (2, 1, 1, 0xFFFFFFFF80200000, 0xFFFFFFFF80210000, 1), (0, 1, 0, 0, 0xFFFFFFFF80210000, 0), (2, 0, 1, 0, 0, 1), (0, 60, 1, 0, 0, 1)]):
    node, tgt_ok, comp_ok, sp, gp, mw = args
    launch_scn(i, node, tgt_ok, comp_ok, sp, gp, mw)

# 0x4bd0, 0x4c34, 0x4c78: the entries posting a launch, waiting for it to clear and reporting the state.
NB = lambda n: NODE_RAM + (n << 32)
NODE2 = [(NODE_RAM, NODE_RAM + 0x40000), (NODE_RAM + (2 << 32), NODE_RAM + (2 << 32) + 0x40000)]
BLK_INIT = lambda r, a: [(NB(n) + 0x2000 + o, BE8(NODE_BLOCK if o == 8 else 0)) for n in (0, 2) for o in (8, 40)] + [(NB(n) + NODE_BLOCK + o, rand_bytes(r, 8)) for n in (0, 2) for o in range(0, 56, 8)]
fuzz("az.fn_04bd0.post_launch", 0x4884, 6, lambda r: (r.choice((0, 2)), r.choice((0, 1, 5)), r.getrandbits(64), r.getrandbits(64), r.getrandbits(64), r.getrandbits(64)), {},
     ram=NODE2, init=BLK_INIT, noise=False, ret_bits=64,
     note="entry 0x4bd0")
fuzz("az.fn_04c34.wait_clear", 0x4884, 6, lambda r: (r.choice((0, 2)), r.choice((0, 1)), r.choice((1, 2, 3)), 0, 0, 0), {}, ram=NODE2, init=BLK_INIT, noise=False, ret_bits=64,
     note="entry 0x4c34")
fuzz("az.fn_04c78.report_state", 0x4884, 6, lambda r: (r.choice((0, 2)), 0, 0, 0, 0, 0), {}, ram=NODE2, noise=False, ret_bits=64, note="entry 0x4c78")
entries({"az.fn_04bd0": 0x4BD0, "az.fn_04c34": 0x4C34, "az.fn_04c78": 0x4C78}, real=(0x4800,))

# 0x5b30: the uncached alias when the ASID is 1.
fuzz("az.fn_05b30.uncached_if_asid1", 0x5B30, 6, lambda r: (r.getrandbits(64),), {}, noise=False, ret_bits=64,
     cp0=lambda r, a: {(10, 0): [(r.getrandbits(40) << 8) | r.choice((1, 1, 0, 2, 0xFF))]}, note="ASID 1 and others")

# 0x5c10: can the bytes be programmed over what the device holds without an erase.
DEV, FLASH, SRC = FZ + 0x100, FZ + 0x1000, FZ + 0x3000


def prog_init(r, a):
    typ = r.choice((0, 1, 2, 3, 7))
    base = FLASH + r.choice((0, 8, 3))
    mem = bytes(r.getrandbits(8) | 0x0F for _ in range(0x100))
    n = a[3]
    off_unit = {1: 2}.get(typ, 1)
    src = bytes(b & r.getrandbits(8) for b in mem)[: 0x40]
    if r.random() < 0.5:                                  # a bit the device holds as 0 and the source wants as 1
        k = r.randrange(0, max(n, 1))
        src = src[:k] + bytes([0xFF]) + src[k + 1:]
    srcoff = a[2] - SRC
    return [(DEV, BE8(base) + struct.pack(">I", typ) + BE4(0) + BE8(HOOK if r.random() < 0.8 else 0)), (FLASH, mem + mem), (SRC + srcoff, src * 2)]


fuzz("az.fn_05c10.check_programmable", 0x5C10, 24, lambda r: (DEV, r.choice((0, 1, 5, 12)), SRC + r.choice((0, 1, 2, 3, 5)), r.choice((0, 1, 4, 9, 16, 24))),
     {0x3470: (0, "b")}, init=prog_init, noise=False, ret_bits=64, note="each device width, a prepare hook that faults, a bit that needs an erase")

# 0x5e88 to 0x611c: constants and a no-op.
for off in (0x5E88, 0x5E90, 0x5E98, 0x611C):
    fuzz("az.fn_%05x.constant" % off, off, 1, lambda r: (), {}, noise=False, ret_bits=64, regs=lambda r, a: {"v0": r.getrandbits(64)}, note="the value returned")
fuzz("az.fn_05ea0.noop", 0x5EA0, 1, lambda r: (), {}, noise=False, ret_bits=0, note="returns")

# 0x64a8: a string sent a byte at a time; the second entry 0x6568 asks for the device first.
STR = FZ + 0x2000
fuzz("az.fn_064a8.put_string", 0x64A8, 8, lambda r: (r.getrandbits(32), STR + r.choice((0, 1, 2, 3, 6))), {0x19FD8: (2, "g")}, noise=False, ret_bits=64,
     init=lambda r, a: [(STR, bytes(r.choice(b"abcxyz") for _ in range(r.randrange(0, 10))) + b"\0\0\0\0\0\0\0\0\0\0\0\0")], note="the end of the string, a negative return from the sink")
fuzz("az.fn_064a8.put_string_default", 0x64A8, 2, lambda r: (r.getrandbits(32), 0), {0x19FD8: (2, "g")}, noise=False, ret_bits=64, note="the default text; a negative return stops it")
fuzz("az.fn_06568.put_string_to_console", 0x64A8, 6, lambda r: (STR + r.choice((0, 1, 2)),), {0x19FD8: (2, "g"), 0x4010: (0, "a")}, noise=False, ret_bits=64,
     init=lambda r, a: [(STR, bytes(r.choice(b"abcxyz") for _ in range(r.randrange(0, 8))) + b"\0\0\0\0\0\0\0\0")], note="entry 0x6568")
entries({"az.fn_06568": 0x6568})

# 0x6598: a byte from a 128-byte ring.
fuzz("az.fn_06598.ring_get", 0x6598, 16, lambda r: (BUF,), {}, noise=False, ret_bits=64,
     init=lambda r, a: [(BUF, rand_bytes(r, 0x90)), (BUF + 132, BE4(r.choice((0, 5, 127, 128, 77)))), (BUF + 136, BE4(r.choice((0, 5, 127, 126, 77, 0xFFFFFFFB))))],
     note="empty, one byte, the index wrapping at 128, a negative index")

# 0x6674: a name formatted, opened and described.
fuzz("az.fn_06674.open_formatted", 0x6674, 8, lambda r: (BUF, r.getrandbits(32), r.getrandbits(32), r.getrandbits(32)),
     {0x581B4: (5, "z"), 0x541C0: (2, "g"), 0x53F34: (4, "g"), 0x57AFC: (3, "g")}, noise=False, ret_bits=64, out=[(BUF + 440, 16)], note="each of the three calls failing")

# 0x671c: a command word written to a register and its reply polled.
REG = LOCAL + 0x300
fuzz("az.fn_0671c.command_poll", 0x671C, 8, lambda r: (REG, r.getrandbits(8), r.getrandbits(8), r.getrandbits(8)), {0x5A908: (0, "s"), 0x5AD88: (1, "z")}, noise=False, ret_bits=64,
     dev=lambda r, a: {REG: [r.choice((0, 1)) for _ in range(r.randrange(0, 4))] + [r.choice((2, 3)) | (r.getrandbits(8) << 2)]}, note="the reply bit 1 late, bit 0 either way")

# 0x6d70: the data entry for a class.
fuzz("az.fn_06d70.class_entry", 0x6D70, 20, lambda r: (r.choice((0x00, 0x50, 0x10, 0x20, 0xF0, 0x30, 0x40, 0x60, 0xE0)) | r.getrandbits(4) | (r.getrandbits(8) << 8),), {}, noise=False,
     ret_bits=64, note="each class and the default")

# 0x8b28: the message buffer's lines handed to a callback.
LOGB = lambda n: 0x9600000001BD0000 + (n << 32)


def log_init(r, a):
    out = []
    for n in (0, 2):
        text = bytes(r.choice(b"ab!\n\n cd") for _ in range(r.randrange(0, 40))) + b"\0"
        out += [(LOGB(n), BE4(len(text))), (LOGB(n) + 4, text + bytes(8))]
    return out


fuzz("az.fn_08b28.drain_log", 0x8B28, 10, lambda r: (HOOK, r.choice((0, 0, 1, 7))), {0x3470: (2, "z"), 0x5AC1C: (0, "p", (0, 2))},
     ram=[(LOGB(0), LOGB(0) + 0x1000), (LOGB(2), LOGB(2) + 0x1000)], init=log_init, noise=False, ret_bits=64, out=[(LOGB(0), 0x100), (LOGB(2), 0x100)],
     note="lines with and without a leading !, the flag set and clear, the length word cleared")

# 0x8ff0: a hub's record read into a caller's buffer.
OUTB, PB = FZ + 0x800, FZ + 0xA00
fuzz("az.fn_08ff0.read_hub_record", 0x8FF0, 8, lambda r: (r.choice((0, 2)), OUTB, PB), {0x5AEE4: (2, "b"), 0x57844: "printf", 0x47364: (3, "z"), 0x5AF4C: (1, "z")}, noise=False,
     ret_bits=0, out=[(OUTB, 0xC0)], init=lambda r, a: [(PB, rand_bytes(r, 32)), (OUTB, rand_bytes(r, 0xC0))],
     note="the read failing and printing, the block's bit 0 clear and set")

# 0x9124: the board's class on a node.
REC = FZ + 0x600
fuzz("az.fn_09124.board_class", 0x9124, 10, lambda r: (r.choice((0, 2)), r.choice((1, 0x101, 0x23))), {0x45884: (2, "q", (REC,))}, noise=False, ret_bits=64,
     init=lambda r, a: [(NODE_RAM + (n << 32) + 0x2000 + 72, BE8(0x10000)) for n in (0, 2)] + [(NODE_RAM + (n << 32) + 0x10000 + 20, BE4(r.choice((0, 0x100)))) for n in (0, 2)]
     + [(REC + 6, bytes([r.getrandbits(8)])), (REC + 32, struct.pack(">H", r.choice((a[0], a[0], 1, 3))))], ram=[(FZ, FZ + 0x10000)] + NODE2,
     note="no record, a record for another node, the node's own")

# 0x91a8, 0x9418: samples that are recent when the counter is within 90,000,000 of their stamp.
NOW = 10 ** 9


def stamp(r):
    return NOW - r.choice((0, 1000, 89_999_999, 90_000_000, 90_000_001, 200_000_000, NOW + 5))


def sample_init(r, a):
    w = {}
    for o in (504, 488, 520, 536, 440, 448, 56, 112, 96, 128, 144, 48, 64, 72, 8, 16, 24):
        w[o] = r.choice((0, 0, 7, r.getrandbits(40)))
    for o in (104, 88, 120, 136, 32, 40, 0):
        w[o] = stamp(r)
    return [(BUF + o, BE8(v)) for o, v in sorted(w.items())] + [(BUF + 57, bytes([r.choice((0, 1))]))]


fuzz("az.fn_091a8.refresh_samples", 0x91A8, 16, lambda r: (BUF,), {}, noise=False, ret_bits=0, out=[(BUF, 0x230)], init=sample_init, dev=lambda r, a: {COUNTER: NOW},
     note="each slot empty and full, each stamp just inside and outside the window")
fuzz("az.fn_09418.refresh_sample", 0x9418, 12, lambda r: (BUF,), {}, noise=False, ret_bits=0, out=[(BUF, 0x40)], init=sample_init, dev=lambda r, a: {COUNTER: NOW},
     note="the byte clear and set, the stamp inside and outside the window")

# 0x97ec, 0x9824: the flag word at +732.
fuzz("az.fn_097ec.lock_release", 0x97EC, 4, lambda r: (BUF,), {}, noise=False, ret_bits=0, out=[(BUF + 728, 8)], init=lambda r, a: [(BUF + 728, rand_bytes(r, 8))],
     note="bit 1 cleared, the rest kept")
fuzz("az.fn_09800.hub_node_id", 0x9800, 6, lambda r: (), {}, noise=False, ret_bits=64, dev=lambda r, a: {LOCAL + 0x20: r.getrandbits(64) | r.choice((0, 0x8000, 0x7FFF))},
     note="the low 16 bits sign-extended")
LOCKW = LOCAL + 0x2000
fuzz("az.fn_09824.lock_acquire", 0x9824, 24, lambda r: (LOCKW - 732, r.choice((0, 1)), r.getrandbits(32)), {0x5AD88: (1, "z"), 0x57844: "printf"}, noise=False, ret_bits=64,
     dev=lambda r, a: {LOCKW: r.choice(([0, 2], [0, 0], [2, 2, 0, 2], lambda m, a, w: 2, [1, 0, 2]))}, note="free at once, free after waiting, never free, set but not sticking")

# 0xa394: is a 64 KiB sector of the device all ones.
SECT = FZ + 0x10000


def erased_init(r, a):
    typ = r.choice((0, 1, 2, 3, 9))
    data = bytearray(b"\xff" * 0x10000)
    if r.random() < 0.7:
        data[r.choice((0, 7, 0x100, 0xFFF8, 0xFFFF))] = r.choice((0, 0x7F, 0xFE))
    return [(DEV, BE8(SECT) + struct.pack(">I", typ) + BE4(0) + BE8(HOOK if r.random() < 0.8 else 0)), (SECT, bytes(data))]


fuzz("az.fn_0a394.check_erased", 0xA394, 16, lambda r: (DEV, 0), {0x3470: (0, "b")}, ram=[(FZ, FZ + 0x20000)], init=erased_init, noise=False, ret_bits=64, budget=2_000_000,
     note="each width, a fault from the hook, a byte not erased early and late")
