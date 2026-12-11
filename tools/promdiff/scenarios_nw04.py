"""Seeded random scenarios for package cpu-new-04: the RAM pattern test, the error-state walkers and the prom-log commands (flash 0x10a34-0x13e58).

Every callee is stubbed. The globals the routines read from the PROM's own data (flash offsets above the image) are laid over both images by `patch`."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios import NODE_RAM, in_frame
from scenarios_y import DISC0, DISC1

PRINTF = 0xC0000000_1FC57844
NODES = (0, 2)
WIN = [(FZ, FZ + 0x30000), (DISC0, DISC0 + 0x4000), (DISC1, DISC1 + 0x4000)]
ARGS = FZ + 0x200
FLAGW = FZ + 0x240
CTX = FZ + 0x400
XTBL = FZ + 0x8000
MODE_OFF, HOOK_OFF, CUR_PTR_OFF, PTRS_OFF, LIMITS_OFF = 0xDA194, 0xE94B8, 0xE8F68, 0xE8E78, 0xE94C0
NEG = lambda v: v & M64


def w32(a, v):
    return (a, struct.pack(">I", v & 0xFFFFFFFF))


def w64(a, v):
    return (a, struct.pack(">Q", v & M64))


def world(r, flag=None):
    """Both nodes' headers and record chains, an error table, both discovery tables and the argument block with its flag word."""
    out = []
    for n in NODES:
        io = NODE_RAM + (n << 32)
        mem = io + 0x1000
        out += [w64(io + 0x2000 + 72, 0x1000), w64(io + 0x2000 + 208, r.choice((0, XTBL, XTBL))), w64(mem, r.choice((0xBEEDBABE, 0xBEEDBABE, 0x1234))),
                w32(mem + 20, r.choice((0, 0x3000, 0x3000)))]
        for i in range(4):
            rec = io + 0x3000 + 0x40 * i
            out += [w32(rec, 0x3000 + 0x40 * (i + 1) if i < 3 and r.random() < 0.8 else 0), (rec + 4, bytes([r.choice((0, 1, 1, 3, 5))])),
                    (rec + 5, bytes([r.choice((0x10, 0x20, 0x30, 0x40, 0x50, 0x11))])), (rec + 9, bytes([r.choice((0, 4, 0, 1))]))]
        out.append((io + 0x3000 + 0x40 * 4 + 14, struct.pack(">h", r.choice((0, 1, -3, 700)))))
    out += [w32(XTBL, r.choice((0x58464552, 0x58464552, 0x1234))), (XTBL + 130, struct.pack(">h", r.choice((0, 0, -1))))]
    ids = [r.choice((0, 2, -1)) for _ in range(3)]
    for i in range(64):
        out.append((XTBL + 128 + 2 * i, struct.pack(">h", ids[i] if i < 3 else -1)))
    for base in (DISC0, DISC1):
        out += [w32(base, r.choice((0x50434647, 0x50434647, 0x50434647, 0))), w32(base + 8, r.choice((0, 1, 2, 3, 4, 5)))]
        for i in range(6):
            e = base + 32 + 512 * i
            out += [(e, bytes([r.choice((1, 1, 1, 0, 2))])), (e + 2, struct.pack(">h", r.choice((0, 2, -1, 0, 2)))), w32(e + 4, r.choice((0, 0, 0x80000000))),
                    (e + 8, bytes([r.choice((0, 1, 2, 0x90))])), (e + 12, bytes([r.randrange(256)]))]
    out += [w64(ARGS + 8, FLAGW), w32(FLAGW, r.choice((0, 1, 1) if flag is None else (flag,))), w64(CTX, PRINTF), w32(CTX + 8, r.choice((0, 1, 5, 0x7FFFFFFF)))]
    return out


def node_regs(r, a):
    return {}


def rec_view(idx, *keep):
    """Logs the arguments, with the printer record the argument at `idx` points to read through the frame mask."""
    def view(m, args):
        a = list(in_frame(m, args))
        a[idx] = ("rec", bytes(m.model.read(args[idx], 16)))
        return tuple(a)
    return view


def choice_stub(*values):
    def factory(rng):
        seed = rng.getrandbits(16)

        def stub(m, args):
            k = m.state["i"] = m.state.get("i", 0) + 1
            return values[(seed + k * 7) % len(values)] & M64
        return stub
    return factory


def ends(rng):
    """Non-negative a few times, then -1: a walk that has to end."""
    n = rng.randrange(0, 4)

    def stub(m, args):
        k = m.state["i"] = m.state.get("i", 0) + 1
        return 0 if k <= n else NEG(-1)
    return stub


def catcher2(rng):
    ret = rng.choice((0, 0, 0, 1))
    saved, at = rng.getrandbits(64), (rng.getrandbits(8) << 32) | rng.getrandbits(32)

    def stub(m, args):
        m.model.write(args[1], saved.to_bytes(8, "big") + at.to_bytes(8, "big"))
        return ret
    return stub


RANGE = 0x9400000000000000


def pat_args(r):
    kind = r.choice(("ram", "dev", "dev", "ram"))
    if kind == "ram":
        lo = FZ + 0x1000 + 8 * r.randrange(4)
        hi = lo + r.choice((0, 8, 0x40, 0x100, 0x10000, 0x10040, 0x20000))
    else:
        lo = RANGE + 8 * r.randrange(4)
        hi = lo + r.choice((8, 0x20, 0x40))
    return (lo, hi, r.choice((0, 0x5555555555555555, 0xAAAAAAAAAAAAAAAA, r.getrandbits(64))), r.choice((0xFFFFFFFFFFFFFFFF, 0, r.getrandbits(64))),
            r.choice((0, M64, 0xFF, 0xFFFF0000)), FZ + 0x100, r.choice((1, 2, 4, 100)))


# 0x10a34: RAM that reads back, device ranges that do not, the catcher's fault return, a stop by the count and by the interrupt check.
fuzz("nw04.fn_10a34.ram_pattern_test", 0x10A34, 60, pat_args,
     {0x5AEE4: ("callrng", 2, catcher2), 0x5AF4C: (1, "z"), 0x2B948: (2, "z"), 0x2B050: (3, "z"), 0x4D61C: (1, "p", (0, 0, 0, 0, 1)), 0xFEA4: (0, "z")},
     ram=WIN, ret_bits=64, noise=False, budget=2000000, note="a clean range of two segments, device ranges that mismatch, the count limit, the interrupt check and a fault")


def v8c5c(m, args):
    return in_frame(m, args[:4] if args[0] == 1 else args[:2])


WALK = {0x5AC1C: (0, "p", (0, 2)), 0x8C5C: ("view", 4, v8c5c), 0x8B28: (2, "s"), 0x11CD8: (2, "s"), 0x11F04: (2, "z")}
fuzz("nw04.fn_112c4.walk_error_nodes", 0x112C4, 60, lambda r: (r.choice((0, 2)), r.randrange(300), CTX), WALK, ram=WIN, init=lambda r, a: world(r),
     ret_bits=64, noise=False, note="a usable error table, none, a bad discovery table, flagged and same-node entries")
fuzz("nw04.fn_114fc.walk_error_nodes_quiet", 0x114FC, 60, lambda r: (CTX,), WALK, ram=WIN, init=lambda r, a: world(r), ret_bits=0, noise=False,
     note="the same walks through 0x11f04")
fuzz("nw04.fn_116c0.run_both_modes", 0x116C0, 8, lambda r: (r.randrange(100),), {0xBC28: (1, "p", (1, 1, 0, 2))}, ret_bits=64, noise=False,
     note="an answer of 1 runs it again in mode 2")
fuzz("nw04.fn_11760.reset_fru_records", 0x11760, 2, lambda r: (), {0x1173C: (1, "s")}, ret_bits=64, noise=False, note="five records")


def adcc(rng):
    t = rng.choice((b"+abc\0", b"abc\0", b"\0"))

    def stub(m, args):
        m.model.write(args[0], t)
        return 0
    return stub


fuzz("nw04.fn_117e8.print_by_mode", 0x117E8, 30, lambda r: (0xC00000001FC5E3E4, 1, 2, 3, 4, 5, 6, 7),
     {0xADCC: ("callrng", 3, adcc), 0x54ECC: ("view", 3, lambda m, a: (a[0], a[1], bytes(m.model.read(a[2], 6)))), 0x57844: "printf"},
     patch=lambda r, a: [(MODE_OFF, struct.pack(">I", r.choice((0, 1, 1, 2, 2, 3)))), (HOOK_OFF, struct.pack(">Q", PRINTF))], ret_bits=64, noise=False,
     note="each mode, a buffer that starts with a plus, and the hook call")
fuzz("nw04.fn_11b84.print_banner_both_modes", 0x11B84, 2, lambda r: (), {0x117E8: (1, "s")}, ret_bits=64, noise=False, note="two blank lines and the banner in each mode")
fuzz("nw04.fn_11c50.walk_error_nodes_printf", 0x11C50, 4, lambda r: (r.randrange(5), r.randrange(5)), {0x112C4: ("view", 3, rec_view(2))}, ret_bits=64, noise=False,
     note="the printer record 0x112c4 is handed")
fuzz("nw04.fn_11c94.walk_error_nodes_quiet_printf", 0x11C94, 2, lambda r: (), {0x114FC: ("view", 1, rec_view(0))}, ret_bits=0, noise=False,
     note="the printer record 0x114fc is handed")

REC = {0x5AC1C: (0, "p", (0, 2)), 0x8C5C: ("view", 4, v8c5c), 0x8B28: (2, "s"), 0x8998: (2, "z"), 0x8868: (2, "z"), 0x857C: (2, "z"), 0x845C: (2, "z"),
       0x9680: (3, "z"), 0x9578: (3, "z"), 0x947C: (3, "z"), 0x57844: "printf"}
fuzz("nw04.fn_11cd8.dump_node_records", 0x11CD8, 60, lambda r: (r.choice((0, 2, 0, 2, M64)), CTX), REC, ram=WIN, init=lambda r, a: world(r), ret_bits=64, noise=False,
     note="node -1, a header that is not valid, records without bit 0, with bit 2 of byte 9 and of each type")
fuzz("nw04.fn_11f04.dump_node_records_quiet", 0x11F04, 60, lambda r: (r.choice((0, 2, 0, 2, M64)), CTX), REC, ram=WIN, init=lambda r, a: world(r), ret_bits=0,
     noise=False, note="the same chain walk with the three typed calls")

PROBE = {0xF688: (0, "p", (1, 1, 1, 0)), 0x45884: (2, "p", (0, NODE_RAM + 0x3000, NODE_RAM + (2 << 32) + 0x3000)), 0xF3B4: (2, "z"), 0xF284: (2, "p", (1, 1, 1, 0, 2, 1)),
         0xF594: (1, "z"), 0x57844: "printf"}


def probe_patch(r, a):
    out = [w64(CUR_PTR_OFF, r.choice((0, FZ + 0x30, FZ + 0x30)))]
    out += [w64(PTRS_OFF + 8 * i, r.choice((0, FZ + 0x40 + i))) for i in range(30)]
    out += [(LIMITS_OFF + 2 * n, struct.pack(">h", r.choice((0, 0, 5)))) for n in range(4)]
    return out


def probe_init(r, a):
    return world(r) + [(FZ + 0x30, bytes([r.choice((0, 50, 100, 200))])), (FZ + 0x500, bytes(80))]


fuzz("nw04.fn_11910.probe_node_chain", 0x11910, 80, lambda r: (r.choice((0, 2)), r.choice((0, 0, FZ + 0x500))), PROBE, ram=WIN, init=probe_init,
     patch=probe_patch, ret_bits=64, noise=False, note="a bad header, 0xf688 failing, the clearing loop, the limit byte, the request record with and without a pointer byte, a visit that stops")

DUMP = {0x32CBC: (1, "p", (1, 2, 3, 1, 2)), 0x5AC1C: (0, "p", (0, 2)), 0x57844: "printf", 0x11F04: ("view", 2, rec_view(1)), 0x11CD8: ("view", 2, rec_view(1)),
        0x11C94: (0, "z"), 0x11C50: (2, "s"), 0x3F80: (0, "a"), 0x55738: (1, "z"), 0x54F1C: (1, "z"), 0x5340: (3, "z"), 0x385B4: (2, "s"), 0x381F0: (1, "s")}
fuzz("nw04.fn_12100.force_error_dump", 0x12100, 60, lambda r: (ARGS,), DUMP, ram=WIN, init=lambda r, a: world(r), ret_bits=64, noise=False,
     note="option 1 with a bad header and a good one, option 2, another option, the flag word zero and set")

VAR = {0x32560: (2, "z"), 0x32CBC: (1, "p", (0, 2, 5)), 0x5AC1C: (0, "p", (0, 2)), 0x1BC5C: (3, "p", (0, 0, NEG(-5), 0)), 0x1642C: (2, "p", (0, 0, NEG(-1))),
       0x16320: (3, "p", (0, 0, NEG(-1))), 0x16194: ("callrng", 3, ends), 0x12820: ("callrng", 2, ends), 0x57844: "printf"}
fuzz("nw04.fn_129a4.show_prom_variables", 0x129A4, 50, lambda r: (ARGS, r.choice((0, 2, 4, 6, 1))), VAR, ram=WIN, init=lambda r, a: world(r), ret_bits=64, noise=False,
     note="every entry, a named variable found and not found, a failed open")
fuzz("nw04.fn_12bc4.unset_prom_variable", 0x12BC4, 40, lambda r: (ARGS, r.choice((0, 4, 4))),
     {**VAR, 0x2C8D8: (2, "z"), 0x55030: (3, "z"), 0x2C2D4: (2, "s")}, ram=WIN, init=lambda r, a: world(r), ret_bits=64, noise=False,
     note="the refusal for the running node with the flag word zero, and the removal")

LOG = {0x1BE78: (2, "p", (0, 5, NEG(-3))), 0x12B14: ("callrng", 1, lambda r: choice_stub(0, 0, 1, NEG(-2))(r)), 0x1BE24: (4, "p", (0, 0, NEG(-1), 4)),
       0x2AC3C: (4, "p", (0, 0, NEG(-1), 2)), 0x12820: ("callrng", 2, ends), 0x1C09C: (1, "s"), 0x164C4: (1, "s"), 0xA630: (3, "p", (0, 0, NEG(-1))),
       0x47364: (3, "z"), 0xA588: (3, "p", (0, NEG(-4))), 0xA5FC: (1, "z"), 0x1257C: (1, "p", (0, 3, NEG(-1))), 0x57844: "printf"}


def log_init(r, a):
    out = [w32(CTX + 104, r.choice((10, 12, 7))), w32(CTX + 112, r.choice((3, 5, 0))), w32(CTX + 116, r.randrange(64)), w32(CTX + 124, r.randrange(64)),
           w32(CTX + 132, r.getrandbits(32)), w32(CTX + 136, ((r.choice((0, 1, 2, 3)) << 29) | (r.choice((0, 1, 1)) << 31)) | (r.randrange(0x7F) << 16) | (r.randrange(16) << 24)),
           w32(CTX + 144 + 24, r.getrandbits(32))]
    return out


fuzz("nw04.fn_12c94.compact_prom_log", 0x12C94, 80, lambda r: (CTX,), LOG, ram=WIN, init=log_init, ret_bits=64, noise=False,
     note="each header kind, a failed window, read and write failure, the closing record and its failures")
fuzz("nw04.fn_13010.delete_prom_log_entry", 0x13010, 30, lambda r: (CTX,), {**LOG, 0x12B14: (1, "p", (0, 0, NEG(-2))), 0x1BE24: (4, "p", (0, 0, NEG(-1)))}, ram=WIN,
     init=log_init, ret_bits=64, noise=False, note="a failing prelude, a header of kind 3, the write and its failure")
fuzz("nw04.fn_13434.write_prom_log", 0x13434, 30, lambda r: (CTX, r.randrange(9), r.randrange(9)),
     {0x12EC8: (3, "p", (0, 0, NEG(-8), NEG(-8), 3, NEG(-1))), 0x12C94: (1, "p", (0, 0, NEG(-1))), 0x130C0: (5, "p", (0, 7, NEG(-2)))}, ret_bits=64, noise=False,
     note="each answer of 0x12ec8, the compaction failing, and the final call")

SET = {0x32560: (2, "z"), 0x32CBC: (1, "p", (0, 2)), 0x5AC1C: (0, "p", (0, 2)), 0x37F90: (2, "p", (0, 1, 1)), 0x2C8D8: (2, "z"), 0x55104: (4, "z"),
       0x2C2D4: (2, "s"), 0x57844: "printf"}
fuzz("nw04.fn_135a0.set_prom_variable", 0x135A0, 50, lambda r: (ARGS, r.choice((0, 1, 2, 3, 4, 7, 5))), SET, ram=WIN, init=lambda r, a: world(r), ret_bits=64,
     noise=False, note="the refusal, the prompt with no input, a given value, each way to pick the node")


def answer(rng):
    t, ret = rng.choice((b"y", b"Y", b"n", b"q")), rng.choice((0, 1, 1, 1))

    def stub(m, args):
        m.model.write(args[0], t)
        return ret
    return stub


CLR = {0x5AC1C: (0, "p", (0, 2)), 0x32CBC: (1, "p", (0, 2)), 0x57844: "printf", 0x57558: ("callrng", 4, answer), 0x2C8D8: (2, "z"), 0x2C2D4: (2, "s"),
       0x1BC5C: (3, "p", (0, NEG(-1), 0, 0))}
fuzz("nw04.fn_136e4.clear_all_prom_logs", 0x136E4, 60, lambda r: (ARGS, r.choice((0, 1))), CLR, ram=WIN, init=lambda r, a: world(r), ret_bits=64, noise=False,
     note="the refusal, the three lines, each answer, the walk over entries with a failed open")
fuzz("nw04.fn_139b0.clear_prom_log", 0x139B0, 40, lambda r: (ARGS, r.choice((0, 1, 4, 5))), CLR, ram=WIN, init=lambda r, a: world(r), ret_bits=64, noise=False,
     note="the refusal, each answer, the open with 5 and 20 words, and its failure")

STATUS = {0x5AC1C: (0, "p", (0, 2)), 0x3F80: (0, "a"), 0x3F74: (1, "s"), 0x5464: (1, "s"), 0x32CBC: (1, "p", (0, 2, 7)), 0x36FFC: (2, "s"), 0x3FA4: (1, "s"),
          0x57844: "printf"}
fuzz("nw04.fn_13b7c.set_status_and_call", 0x13B7C, 20, lambda r: (r.choice((0, 0, FZ + 0x80)),), STATUS, ram=WIN,
     dev=lambda r, a: {0x9200000001000020: r.choice((0, 1))}, ret_bits=64, noise=False, note="a given pointer, and the one built from the node with the register clear and set")
fuzz("nw04.fn_13c08.set_status_command", 0x13C08, 8, lambda r: (ARGS, r.choice((0, 1))), {**STATUS, 0x13B7C: (1, "s")}, ret_bits=64, noise=False, note="with and without a node")
fuzz("nw04.fn_13d64.status_bit_command", 0x13D64, 12, lambda r: (ARGS, r.choice((0, 1))), STATUS, ram=WIN, init=lambda r, a: [w64(ARGS + 8, FZ + 0x600)], ret_bits=64,
     noise=False, note="the node form, and the clear of bit 14 with the word at +32 zeroed")
fuzz("nw04.fn_13dbc.verbose_command", 0x13DBC, 12, lambda r: (ARGS, r.choice((0, 1))), STATUS, ret_bits=64, noise=False, note="the node form and the on and off lines")
