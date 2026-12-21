"""One scenario input, and the JSON form inputs and outcomes are committed in.

An input is everything the routine can see that the run does not compute: four arguments, the arena and firmware bytes it reads,
what each device read returns, what each callee returns.
"""
import dataclasses
import json

M32 = 0xFFFFFFFF
ARENA, ARENA_SIZE = 0x80200000, 0x2000        # the scratch window argument pointers point into; the harness maps 64 KiB there


@dataclasses.dataclass
class Input:
    args: list = dataclasses.field(default_factory=lambda: [0, 0, 0, 0])
    arena: bytearray = dataclasses.field(default_factory=lambda: bytearray(ARENA_SIZE))
    fw: dict = dataclasses.field(default_factory=dict)         # address -> bytes laid over the firmware image's data (a table or a global)
    dev: list = dataclasses.field(default_factory=list)        # the n-th device read returns dev[n] (the last repeats)
    calls: dict = dataclasses.field(default_factory=dict)      # callee address -> [(v0, v1)]: the n-th call returns the n-th pair (the last repeats)
    stack: list = dataclasses.field(default_factory=list)      # words at sp+16 upward
    regs: dict = dataclasses.field(default_factory=dict)       # register number -> value, for registers other than the arguments

    def copy(self):
        return Input(list(self.args), bytearray(self.arena), dict(self.fw), list(self.dev), {k: list(v) for k, v in self.calls.items()},
                     list(self.stack), dict(self.regs))

    def key(self):
        return (tuple(self.args), bytes(self.arena), tuple(sorted(self.fw.items())), tuple(self.dev),
                tuple(sorted((k, tuple(v)) for k, v in self.calls.items())), tuple(self.stack), tuple(sorted(self.regs.items())))


def ranges(granules, data, base, gran=8):
    """[(address, bytes)] covering the granules (addresses of `gran`-byte units) out of `data`, adjacent units joined."""
    out = []
    for g in sorted(granules):
        if out and out[-1][0] + len(out[-1][1]) == g:
            out[-1][1] += data[g - base:g - base + gran]
        else:
            out.append([g, bytearray(data[g - base:g - base + gran])])
    return [(a, bytes(b)) for a, b in out]


def ev_json(e):
    k = e[0]
    if k in ("R", "W", "M"):
        return [k, "%08x" % e[1], e[2].hex()]
    if k == "C":
        return ["C", "%08x" % e[1]] + [None if v is None else "%08x" % v for v in e[2:]]
    return list(e)


def ev_load(e):
    k = e[0]
    if k in ("R", "W", "M"):
        return (k, int(e[1], 16), bytes.fromhex(e[2]))
    if k == "C":
        return ("C", int(e[1], 16)) + tuple(None if v is None else int(v, 16) for v in e[2:])
    return tuple(e)


def input_json(inp, mem):
    """`mem` is [(address, bytes)] of the arena bytes the run read (the rest of the arena reads as zero)."""
    d = {"args": ["%08x" % (v & M32) for v in inp.args], "mem": [["%08x" % a, b.hex()] for a, b in mem]}
    if inp.fw:
        d["fw"] = [["%08x" % a, b.hex()] for a, b in sorted(inp.fw.items())]
    if inp.dev:
        d["dev"] = ["%x" % v for v in inp.dev]
    if inp.calls:
        d["calls"] = {"%08x" % k: [["%08x" % (a & M32), "%08x" % (b & M32)] for a, b in v] for k, v in sorted(inp.calls.items())}
    if inp.stack:
        d["stack"] = ["%08x" % (v & M32) for v in inp.stack]
    if inp.regs:
        d["regs"] = {str(k): "%08x" % (v & M32) for k, v in sorted(inp.regs.items())}
    return d


def input_load(d):
    """The input a JSON form describes; its `mem` bytes are laid into the arena (or, outside it, kept as `fw`/overrides by address)."""
    inp = Input()
    inp.args = [int(v, 16) for v in d["args"]]
    for a, b in d.get("mem", ()):
        a, b = int(a, 16), bytes.fromhex(b)
        if ARENA <= a and a + len(b) <= ARENA + ARENA_SIZE:
            inp.arena[a - ARENA:a - ARENA + len(b)] = b
        else:
            inp.fw[a] = b
    for a, b in d.get("fw", ()):
        inp.fw[int(a, 16)] = bytes.fromhex(b)
    inp.dev = [int(v, 16) for v in d.get("dev", ())]
    inp.calls = {int(k, 16): [(int(a, 16), int(b, 16)) for a, b in v] for k, v in d.get("calls", {}).items()}
    inp.stack = [int(v, 16) for v in d.get("stack", ())]
    inp.regs = {int(k): int(v, 16) for k, v in d.get("regs", {}).items()}
    return inp


def dumps(obj):
    return json.dumps(obj, indent=None, separators=(",", ":"), sort_keys=True)
