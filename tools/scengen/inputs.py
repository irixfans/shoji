"""One scenario input, and the JSON form inputs and outcomes are committed in.

An input is everything the routine can see that the run does not compute: its arguments (four on an o32 image, eight on n64), the arena
and firmware bytes it reads, what each device read returns, what each callee returns.
"""
import dataclasses
import json

M32 = 0xFFFFFFFF
ARENA, ARENA_SIZE = 0x80200000, 0x2000        # the scratch window argument pointers point into; the harness maps 64 KiB there


def arena_of(wide):
    """The arena's address as a register holds it: sign-extended to 64 bits on an n64 image."""
    return ARENA | 0xFFFFFFFF00000000 if wide else ARENA


@dataclasses.dataclass
class Input:
    args: list = dataclasses.field(default_factory=lambda: [0, 0, 0, 0])
    arena: bytearray = dataclasses.field(default_factory=lambda: bytearray(ARENA_SIZE))
    fw: dict = dataclasses.field(default_factory=dict)         # address -> bytes laid over the image's data (a table or a global)
    dev: list = dataclasses.field(default_factory=list)        # the n-th device read returns dev[n] (the last repeats)
    calls: dict = dataclasses.field(default_factory=dict)      # callee address -> [(v0, v1)]: the n-th call returns the n-th pair (the last repeats)
    stack: list = dataclasses.field(default_factory=list)      # words at sp+16 upward
    regs: dict = dataclasses.field(default_factory=dict)       # register number -> value, for registers other than the arguments
    devat: dict = dataclasses.field(default_factory=dict)      # device address -> {device writes so far: [values its reads return]}

    def copy(self):
        return Input(list(self.args), bytearray(self.arena), dict(self.fw), list(self.dev), {k: list(v) for k, v in self.calls.items()},
                     list(self.stack), dict(self.regs), {a: {s: list(v) for s, v in st.items()} for a, st in self.devat.items()})

    def key(self):
        return (tuple(self.args), bytes(self.arena), tuple(sorted(self.fw.items())), tuple(self.dev),
                tuple(sorted((k, tuple(v)) for k, v in self.calls.items())), tuple(self.stack), tuple(sorted(self.regs.items())),
                tuple(sorted((a, tuple(sorted((s, tuple(v)) for s, v in st.items()))) for a, st in self.devat.items())))


def ranges(granules, data, base, gran=8):
    """[(address, bytes)] covering the granules (addresses of `gran`-byte units) out of `data`, adjacent units joined."""
    out = []
    for g in sorted(granules):
        if out and out[-1][0] + len(out[-1][1]) == g:
            out[-1][1] += data[g - base:g - base + gran]
        else:
            out.append([g, bytearray(data[g - base:g - base + gran])])
    return [(a, bytes(b)) for a, b in out]


def ev_json(e, wd=8):
    k = e[0]
    if k in ("R", "W", "M"):
        return [k, "%0*x" % (wd, e[1]), e[2].hex()]
    if k == "C":
        return ["C", "%0*x" % (wd, e[1])] + [None if v is None else "%0*x" % (wd, v) for v in e[2:]]
    if k == "P":
        return ["P", "%0*x" % (wd, e[1]), e[2], e[3].hex()]
    return list(e)


def ev_load(e):
    k = e[0]
    if k in ("R", "W", "M"):
        return (k, int(e[1], 16), bytes.fromhex(e[2]))
    if k == "C":
        return ("C", int(e[1], 16)) + tuple(None if v is None else int(v, 16) for v in e[2:])
    if k == "P":
        return ("P", int(e[1], 16), e[2], bytes.fromhex(e[3]))
    return tuple(e)


def input_json(inp, mem, wd=8):
    """`mem` is [(address, bytes)] of the arena bytes the run read (the rest of the arena reads as zero). `wd` is the hex width of a register."""
    m = (1 << 4 * wd) - 1
    d = {"args": ["%0*x" % (wd, v & m) for v in inp.args], "mem": [["%0*x" % (wd, a), b.hex()] for a, b in mem]}
    if inp.fw:
        d["fw"] = [["%0*x" % (wd, a), b.hex()] for a, b in sorted(inp.fw.items())]
    if inp.dev:
        d["dev"] = ["%x" % v for v in inp.dev]
    if inp.devat:
        d["devat"] = {"%0*x" % (wd, a): {str(s): ["%x" % v for v in vs] for s, vs in sorted(st.items())} for a, st in sorted(inp.devat.items())}
    if inp.calls:
        d["calls"] = {"%0*x" % (wd, k): [["%0*x" % (wd, a & m), "%0*x" % (wd, b & m)] for a, b in v] for k, v in sorted(inp.calls.items())}
    if inp.stack:
        d["stack"] = ["%0*x" % (wd, v & m) for v in inp.stack]
    if inp.regs:
        d["regs"] = {str(k): "%0*x" % (wd, v & m) for k, v in sorted(inp.regs.items())}
    return d


def input_load(d, wide=False):
    """The input a JSON form describes; its `mem` bytes are laid into the arena (or, outside it, kept as `fw`/overrides by address)."""
    inp = Input()
    inp.args = [int(v, 16) for v in d["args"]]
    base = arena_of(wide)
    for a, b in d.get("mem", ()):
        a, b = int(a, 16), bytes.fromhex(b)
        if base <= a and a + len(b) <= base + ARENA_SIZE:
            inp.arena[a - base:a - base + len(b)] = b
        else:
            inp.fw[a] = b
    for a, b in d.get("fw", ()):
        inp.fw[int(a, 16)] = bytes.fromhex(b)
    inp.dev = [int(v, 16) for v in d.get("dev", ())]
    inp.devat = {int(a, 16): {int(s): [int(v, 16) for v in vs] for s, vs in st.items()} for a, st in d.get("devat", {}).items()}
    inp.calls = {int(k, 16): [(int(a, 16), int(b, 16)) for a, b in v] for k, v in d.get("calls", {}).items()}
    inp.stack = [int(v, 16) for v in d.get("stack", ())]
    inp.regs = {int(k): int(v, 16) for k, v in d.get("regs", {}).items()}
    return inp


def dumps(obj):
    return json.dumps(obj, indent=None, separators=(",", ":"), sort_keys=True)
