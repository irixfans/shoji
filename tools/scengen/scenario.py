"""The committed scenario file of one routine, and replaying it.

`dev` is for tuning a lifted build against; `held` is for the final accept. Nothing in a file is SGI's code, only values SGI's
routine computed, which is test data derived from the image.
"""
import json
import os

import inputs
from inputs import ev_json, ev_load, input_json, input_load
from machine import SAVED, M32

SCHEMA = 1


def entry_saved():
    """What the callee-saved registers hold when the routine starts (32-bit patterns; the stack pointer is the harness's)."""
    return {n: (0x5A5A0000 + n * 0x111) & M32 for n in SAVED}


def expect_json(res):
    start = entry_saved()
    d = {"end": res.end, "v0": "%08x" % res.v0 if res.v0_set else None, "events": [ev_json(e) for e in res.events]}
    moved = {str(n): "%08x" % v for n, v in res.saved.items() if v != start[n] and n != 29}
    if moved:
        d["saved"] = moved
    return d


def expect_load(d):
    saved = {n: v for n, v in entry_saved().items()}
    for k, v in d.get("saved", {}).items():
        saved[int(k)] = int(v, 16)
    saved = {n: v for n, v in saved.items() if n != 29}
    return {"end": d["end"], "v0": None if d["v0"] is None else int(d["v0"], 16), "saved": saved, "events": [ev_load(e) for e in d["events"]]}


def actual(res):
    return {"end": res.end, "v0": res.v0, "saved": {n: v for n, v in res.saved.items() if n != 29}, "events": [tuple(e) for e in res.events]}


def same_events(exp, got):
    """Equal, except that an argument the recorded call left unset (None) matches whatever a rebuild passes."""
    if len(exp) != len(got):
        return False
    for e, g in zip(exp, got):
        if e == g:
            continue
        if e[0] != "C" or g[0] != "C" or len(e) != len(g) or any(x is not None and x != y for x, y in zip(e, g)):
            return False
    return True


def differences(exp, res, ignore_v0=False):
    """Names of the parts of the outcome that differ from `expect_load`'s form of the recorded outcome."""
    got = actual(res)
    out = [k for k in ("end", "saved") if exp[k] != got[k]]
    if not same_events(exp["events"], got["events"]):
        out.append("events")
    if not ignore_v0 and exp["v0"] is not None and exp["v0"] != got["v0"]:
        out.append("v0")
    return out


def stub_specs(file):
    from machine import StubSpec
    return {int(a, 16): StubSpec(c["arity"], c.get("fmt", False)) for a, c in file["callees"].items()}


def path_for(root, image, fn):
    return os.path.join(root, image, "%08x.json" % fn)


def write(path, file):
    """The header on a few lines and one scenario per line, so a diff of two generations reads."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    head = {k: v for k, v in file.items() if k != "scenarios"}
    lines = ['{"schema":%d,' % SCHEMA]
    body = json.dumps({k: v for k, v in head.items() if k != "schema"}, sort_keys=True, separators=(",", ":"))[1:-1]
    lines.append(body + ',"scenarios":[')
    rows = [inputs.dumps(s) for s in file["scenarios"]]
    lines.append(",\n".join(rows))
    lines.append("]}")
    with open(path, "w") as f:
        f.write("\n".join(lines) + "\n")


def read(path):
    with open(path) as f:
        d = json.load(f)
    if d.get("schema") != SCHEMA:
        raise ValueError("%s: schema %r, expected %d" % (path, d.get("schema"), SCHEMA))
    return d


def scenario(sid, set_, src, inp, mem, res):
    return {"id": sid, "set": set_, "src": src, "input": input_json(inp, mem), "expect": expect_json(res), "insns": res.insns}
