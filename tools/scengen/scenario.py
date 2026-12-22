"""The scenario file of one routine (written by `scengen expand`, not committed), and replaying it.

`dev` is for tuning a lifted build against; `held` is for the final accept. Nothing in a file is SGI's code, only values SGI's
routine computed, which is test data derived from the image.
"""
import hashlib
import json
import os

import inputs
from inputs import ev_json, ev_load, input_json, input_load
from machine import entry_saved

SCHEMA = 1


def expect_json(res, start, wd=8):
    """The recorded outcome: `start` is what the callee-saved registers held at entry, `wd` the hex width of a register."""
    d = {"end": res.end, "v0": "%0*x" % (wd, res.v0) if res.v0_set else None, "events": [ev_json(e, wd) for e in res.events]}
    moved = {str(n): "%0*x" % (wd, v) for n, v in res.saved.items() if v != start[n] and n != 29}
    if moved:
        d["saved"] = moved
    return d


def expect_load(d, start):
    saved = dict(start)
    for k, v in d.get("saved", {}).items():
        saved[int(k)] = int(v, 16)
    saved = {n: v for n, v in saved.items() if n != 29}
    return {"end": d["end"], "v0": None if d["v0"] is None else int(d["v0"], 16), "saved": saved, "events": [ev_load(e) for e in d["events"]]}


def actual(res):
    return {"end": res.end, "v0": res.v0, "saved": {n: v for n, v in res.saved.items() if n != 29}, "events": [tuple(e) for e in res.events]}


def settled(exp, got):
    """`got` without the memory peeks (P) behind an argument the recorded call left unset: a rebuild's leftover there may point anywhere."""
    calls = [e for e in exp if e[0] == "C"]
    n, out = -1, []
    for g in got:
        n += g[0] == "C"
        if g[0] == "P" and 0 <= n < len(calls) and calls[n][2 + g[2]] is None:
            continue
        out.append(g)
    return out


def same_events(exp, got):
    """Equal, except that an argument the recorded call left unset (None) matches whatever a rebuild passes."""
    got = settled(exp, got)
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
    trap = exp["end"] == "trap"       # a rebuild's registers at a trap are its own locals: the end and the events before it are compared
    out = [k for k in ("end",) + (() if trap else ("saved",)) if exp[k] != got[k]]
    if not same_events(exp["events"], got["events"]):
        out.append("events")
    if not trap and not ignore_v0 and exp["v0"] is not None and exp["v0"] != got["v0"]:
        out.append("v0")
    return out


def state_differences(ref, got, wide):
    """Names of the register state beyond v0 and the callee-saved registers that differs between SGI's run `ref` and a rebuild's `got`:
    v1 when SGI's routine (or a call it made) set it, and the floating-point registers its code writes (each compared at the width it
    wrote). HI and LO are not compared: a rebuild keeps them in locals, and by the calling convention no caller reads them."""
    if ref.end == "trap" or got.end == "trap":
        return []
    out = []
    if ref.v1_set and ref.v1 != got.v1:
        out.append("v1")
    if ref.fp and got.fpr is not None:
        for n, (w, v) in ref.fp.items():
            lo = got.fpr[n] & 0xFFFFFFFF
            have = lo if w == 32 else got.fpr[n] if wide else lo | (got.fpr[(n + 1) & 31] & 0xFFFFFFFF) << 32
            if have != v & ((1 << w) - 1):
                out.append("fp")
                break
    return out


def stub_specs(file):
    from machine import StubSpec
    return {int(a, 16): StubSpec(c["arity"], c.get("fmt", False)) for a, c in file["callees"].items()}


def path_for(root, image, fn_text):
    return os.path.join(root, image, fn_text + ".json")


def digest(s):
    """A short hash of a scenario (its input and recorded outcome): what the committed index keeps in place of the scenario."""
    return hashlib.sha256(inputs.dumps({k: v for k, v in s.items() if k != "insns"}).encode()).hexdigest()[:12]


EVENT_CLASS = {"C": "call", "M": "store", "R": "device", "W": "device", "X": "stop"}


def classify(exp, res, ignore_v0=False):
    """Why a run differs from the recorded outcome, as a sorted list of classes: end, saved, v0, and per event kind (call target, call
    arguments, call memory, store, device, stop), or event count when the two logs differ in length."""
    got = actual(res)
    got["events"] = settled(exp["events"], got["events"])
    out = set()
    if exp["end"] != got["end"]:
        out.add("end")
        if got["end"] == "sgi-fetch":
            out.add("sgi fetch")
    if exp["end"] != "trap" and exp["saved"] != got["saved"]:
        out.add("saved")
    if exp["end"] != "trap" and not ignore_v0 and exp["v0"] is not None and exp["v0"] != got["v0"]:
        out.add("v0")
    if len(exp["events"]) != len(got["events"]):
        out.add("event count")
    for e, g in zip(exp["events"], got["events"]):
        if e == g:
            continue
        if e[0] != g[0]:
            out.add("event order")
        elif e[0] == "C":
            if e[1] != g[1]:
                out.add("call target")
            elif any(x is not None and x != y for x, y in zip(e[2:], g[2:])):
                out.add("call args")
        elif e[0] != "P":
            out.add(EVENT_CLASS.get(e[0], "event"))
        else:
            out.add("call memory")
    return sorted(out)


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


def scenario(sid, set_, src, inp, mem, res, start, wd=8):
    return {"id": sid, "set": set_, "src": src, "input": input_json(inp, mem, wd), "expect": expect_json(res, start, wd), "insns": res.insns}
