"""Seeded random scenarios: the same function on stock and rebuilt bytes, with random device reads, random RAM contents
and random callee results, for the paths a hand-written scenario would not think of.

A scenario's inputs are fixed by its name, so a failure reproduces. Callees are stubbed at their real argument counts;
each stub returns a short list of values drawn from its kind (see `draw`). Output buffers are compared after the run.
"""
import random

from harness import M64, Scenario, Stub
from scenarios import GP, NODE_RAM, NODE_WIN, add, frame_printf, in_frame, printf_view

FZ = 0xFFFFFFFF80200000                       # a RAM window for records, nodes and buffers
FZ_WIN = [(FZ, FZ + 0x10000)]
ENTRY_SP = 0xFFFFFFFF80F00000 - 0x1000          # where the harness starts the function's stack


def mix(seed, addr, width):
    x = (seed * 0x9E3779B97F4A7C15 + addr * 0xBF58476D1CE4E5B9 + 0x1234567) & M64
    x ^= x >> 31
    x = (x * 0x94D049BB133111EB) & M64
    x ^= x >> 29
    return x & ((1 << (8 * width)) - 1)


def draw(rng, kind, ptrs):
    """Six values for one callee, by kind: z zero, b 0 or 1, s small, g -1/0/1/2, o a word offset or -1, a any, w 16 bits, p one of ptrs,
    q a pointer or zero, n nonzero small."""
    out = []
    for _ in range(6):
        if kind == "z":
            v = 0
        elif kind == "b":
            v = rng.choice((0, 1))
        elif kind == "s":
            v = rng.randrange(0, 300)
        elif kind == "n":
            v = rng.randrange(1, 40)
        elif kind == "g":
            v = rng.choice((-1, 0, 1, 2)) & M64
        elif kind == "o":
            v = rng.choice((-1, 0, 4, 8, 0x100)) & M64
        elif kind == "a":
            v = rng.getrandbits(64)
        elif kind == "w":
            v = rng.getrandbits(16) | (rng.choice((0, 0x0f00)))
        elif kind == "p":
            v = rng.choice(ptrs)
        elif kind == "q":
            v = rng.choice([0] + list(ptrs))
        else:
            raise ValueError(kind)
        out.append(v)
    return out


def fuzz(name, function, count, args, callees, ram=None, init=None, regs=None, ret_bits=64, out=(), ptrs=(), dev=None,
         budget=300000, patch=None, noise=True, note="", fout=(), cp0=None, entry=0, real=()):
    """`count` scenarios of `function`. `args(rng)` gives the argument tuple; `callees` maps a flash offset to
    (argument count, kind[, pointers]) or "printf"; `noise=False` leaves the stack zero (a routine that reads a stack word nobody wrote then reads 0 on both sides); `init(rng, args)` lists (address, bytes) writes; `dev(rng, args)` maps device addresses to values; `regs` may be a function(rng, args); `cp0(rng, args)` scripts CP0 reads; `fout` lists FP registers to compare; `entry` starts inside the function and `real` names callees that run as SGI's code."""
    for i in range(count):
        seed = random.Random("%s/%d" % (name, i)).getrandbits(32)
        rng = random.Random(seed)
        stubs = {}
        for off, spec in callees.items():
            if isinstance(spec, tuple) and spec[0] == "callview":    # ("callview", nargs): logs the string at the first argument
                from scenarios_w import text_view
                stubs[off] = Stub(0, spec[1], "fn_%05x" % off, text_view)
            elif isinstance(spec, tuple) and spec[0] == "callrng":    # ("callrng", nargs, factory(rng) -> function(machine, args))
                stubs[off] = Stub(spec[2](rng), spec[1], "fn_%05x" % off, in_frame)
            elif isinstance(spec, tuple) and spec[0] == "callrngview":   # ("callrngview", nargs, factory(rng) -> function(machine, args), view)
                stubs[off] = Stub(spec[2](rng), spec[1], "fn_%05x" % off, spec[3])
            elif isinstance(spec, tuple) and spec[0] == "call":       # ("call", nargs, function(machine, args) -> result)
                stubs[off] = Stub(spec[2], spec[1], "fn_%05x" % off, in_frame)
            elif isinstance(spec, tuple) and spec[0] == "view":       # ("view", nargs, function(machine, args) -> tuple): logs through the view
                stubs[off] = Stub(0, spec[1], "fn_%05x" % off, spec[2])
            elif spec == "printf":
                stubs[off] = Stub(0, 8, "fn_%05x" % off, frame_printf)
            else:
                n, kind, *own = spec
                stubs[off] = Stub(draw(rng, kind, own[0] if own else ptrs), n, "fn_%05x" % off, in_frame)
        a = args(rng)
        writes = [(ENTRY_SP - 0x400 + 8 * k, rng.getrandbits(64).to_bytes(8, "big")) for k in range(128)] if noise else []
        if init:
            writes += init(rng, a)
        windows = (ram if ram is not None else FZ_WIN) + NODE_WIN
        r = dict(regs(rng, a) if callable(regs) else regs or {})
        r.setdefault("gp", GP)
        add(Scenario("%s.fuzz%d" % (name, i), function, args=a, ram=windows, init=writes, regs=r,
                     dev=dev(rng, a) if dev else {}, dev_default=lambda m, a, w, s=seed: mix(s, a, w), stubs=stubs,
                     ret_bits=ret_bits, out=list(out), budget=budget, patch=patch(rng, a) if patch else [], note=note, fout=tuple(fout), cp0=cp0(rng, a) if cp0 else {}, entry=entry, real=real))


def rand_bytes(rng, n):
    return bytes(rng.getrandbits(8) for _ in range(n))
