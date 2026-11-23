"""Record SGI's formatter (vsprintf_like at 0x810453d0) on the vectors in vectors.py: writes stockfmt.json,
which emit_vectors.py turns into tests/libc_stdio_vectors.in."""
import json
import sys

sys.path.insert(0, "/work/rec")
from uc import load_flat
from vectors import vectors

VSPRINTF = 0x810453D0
DEST = 0x80600000
ARGS = 0x80610000
HEAP = 0x80620000


class Layout:
    def __init__(self, fw):
        self.fw = fw
        self.heap = HEAP

    def alloc(self, data):
        a = (self.heap + 7) & ~7
        self.fw.wb(a, data)
        self.heap = a + len(data)
        return a

    def string(self, s):
        return 0 if s is None else self.alloc(s + b"\0")

    def table(self, rows):
        words = []
        for mask, shift, name, sub, vals in rows:
            v = 0
            if vals is not None:
                pairs = b""
                for val, nm in vals:
                    pairs += val.to_bytes(4, "big") + self.string(nm).to_bytes(4, "big")
                pairs += bytes(8)
                v = self.alloc(pairs)
            words += [mask, shift & 0xFFFFFFFF, self.string(name), self.string(sub), v]
        words += [0] * 5
        return self.alloc(b"".join(w.to_bytes(4, "big") for w in words))


def run(fw, vec):
    lay = Layout(fw)
    fw.wb(DEST, bytes(512))
    fmt = lay.string(vec["fmt"])
    ap = ARGS + 4 * vec["base"]
    p = ap
    for kind, val in vec["args"]:
        if kind == "w":
            p = (p + 3) & ~3
            fw.w32(p, val)
            p += 4
        elif kind == "d":
            p = (p + 7) & ~7
            fw.w32(p, val >> 32)
            fw.w32(p + 4, val & 0xFFFFFFFF)
            p += 8
        elif kind == "s":
            p = (p + 3) & ~3
            fw.w32(p, lay.string(val))
            p += 4
        elif kind == "t":
            p = (p + 3) & ~3
            fw.w32(p, lay.table(val))
            p += 4
    fw.call(VSPRINTF, [DEST, fmt, ap])
    return fw.cstr(DEST)


def main():
    fw = load_flat("/work/rec/fw418.flat")
    out = []
    for vec in vectors():
        out.append((vec, run(fw, vec)))
    json.dump([dict(fmt=v["fmt"].decode("latin1"), base=v["base"], args=[[k, (x.decode("latin1") if isinstance(x, bytes) else x)] if k != "t" else [k, None] for k, x in v["args"]], out=o.decode("latin1")) for v, o in out], open("/work/rec/stockfmt.json", "w"), indent=0)


main()
