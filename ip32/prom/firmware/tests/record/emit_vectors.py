"""Turn the recorded stock answers into the Rust test's vector table."""
import json
import sys

sys.path.insert(0, "/work/rec")
from vectors import vectors

rec = json.load(open("/work/rec/stockfmt.json"))
vs = vectors()
assert len(vs) == len(rec)


def bs(b):
    return 'b"' + "".join(chr(c) if 32 <= c < 127 and chr(c) not in '"\\' else "\\x%02x" % c for c in b) + '"'


def opt(b):
    return "None" if b is None else "Some(%s)" % bs(b)


def table(rows):
    out = []
    for mask, shift, name, sub, vals in rows:
        v = "None" if vals is None else "Some(&[%s])" % ", ".join("(%d, %s)" % (a, bs(n)) for a, n in vals)
        out.append("Row { mask: 0x%x, shift: %d, name: %s, sub: %s, vals: %s }" % (mask, shift, opt(name), opt(sub), v))
    return "&[%s]" % ", ".join(out)


def arg(a):
    k, x = a
    if k == "w":
        return "Arg::W(0x%x)" % x
    if k == "d":
        return "Arg::D(0x%x)" % x
    if k == "s":
        return "Arg::S(%s)" % opt(x)
    return "Arg::T(%s)" % table(x)


rows = {}
for v, r in zip(vs, rec):
    out = r["out"].encode("latin1")
    key = (v["fmt"], repr(v["args"]))
    if key in rows:
        assert rows[key][1] == out, (key, rows[key][1], out)
        continue
    rows[key] = (v, out)
print("// Recorded from SGI's formatter under Unicorn (vsprintf_like at the run-time address 0x810453d0).")
print("// Each answer held for both parities of the first argument slot.")
print("pub const VECTORS: &[Vector] = &[")
for v, out in rows.values():
    print("    Vector { fmt: %s, args: &[%s], out: %s }," % (bs(v["fmt"]), ", ".join(arg(a) for a in v["args"]), bs(out)))
print("];")
