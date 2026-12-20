"""Scenarios for the Indigo2's IP22 5.3 Rev E PROM rebuild (`run.py --machine ip22`).

The Rev E table: the IP24 scenarios of every routine whose words the two images share, moved to its Rev E offset by
`ip22/prom/reve-map.txt` (tools/revemap.py). Only the functions that a `pk_reve_*.rs` module rebuilds are run. The callees of a
rebuilt function all have a Rev E counterpart (tools/reveport.py), so a routine with none is reached only through a pointer a record
holds. Its stub goes to the Rev E function at the same place among the unpaired ones, which stands for any address that is code:
the routine is stubbed on both sides. Both images run each scenario: SGI's Rev E code, and the rebuild laid over it.
"""
import dataclasses
import glob
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PROM = os.path.join(HERE, "..", "..", "ip22", "prom")
sys.path.insert(0, os.path.join(PROM, "tools"))
import revemap  # noqa: E402

import scenarios_ip24  # noqa: E402

ROWS = revemap.read_rows(os.path.join(PROM, "reve-map.txt"))
PAIRS = {a: b for a, (b, _) in ROWS.items()}
LOST = [o for o, _ in revemap.functions(os.path.join(PROM, "functions.txt")) if o not in PAIRS]                  # IP24 routines with no Rev E counterpart
FREE = [o for o, _ in revemap.functions(os.path.join(PROM, "functions-reve.txt")) if o not in set(PAIRS.values())]    # Rev E routines with no IP24 one
OWN = re.compile(r'(?:export_name = |wrapper!\()"rb_fn_([0-9a-f]{5})"')


def rebuilt():
    """Rev E offsets of the functions the committed Rev E modules rebuild."""
    out = set()
    for path in glob.glob(os.path.join(PROM, "src", "pk_reve_*.rs")):
        with open(path) as f:
            out |= {int(m, 16) for m in OWN.findall(f.read())}
    return out


def shift(off, funcs):
    """The Rev E offset of a patch at IP24 `off` when it lies in one of the routines `funcs` runs (code the scenario changes), else `off`:
    the routines read their data at the same absolute addresses in both images."""
    for f in funcs:
        if f in ROWS and f <= off < f + ROWS[f][1]:
            return off - f + ROWS[f][0]
    return off


class Unmoved(Exception):
    """The scenario names an address that is no routine of the IP24 image."""


def place(off):
    """The Rev E offset of IP24's routine at `off`; one with no counterpart gets the unpaired Rev E routine at its rank."""
    if off in PAIRS:
        return PAIRS[off]
    if off not in LOST:
        raise Unmoved(hex(off))
    return FREE[LOST.index(off)]


def pointer(w, known):
    """`w` (an address word) with the flash address of a routine in `known` moved to its Rev E offset."""
    if w & 0xFFF80000 in (0x9FC00000, 0xBFC00000) and w & 0x7FFFF in known:
        return w & 0xFFF80000 | place(w & 0x7FFFF)
    return w


def moved_bytes(data, known):
    out = bytearray(data)
    for i in range(0, len(out) - 3, 4):
        w = int.from_bytes(out[i:i + 4], "big")
        out[i:i + 4] = pointer(w, known).to_bytes(4, "big")
    return bytes(out)


def moved_int(v, known):
    return v & ~0xFFFFFFFF | pointer(v & 0xFFFFFFFF, known) if isinstance(v, int) else v


def move(scn, there):
    """`scn` for the Rev E image, or None when its routine is not one of `there` (a set of Rev E offsets)."""
    to = PAIRS.get(scn.function)
    if to not in there:
        return None
    kw = {"name": "reve." + scn.name, "function": to}
    try:
        return build(scn, kw, to)
    except Unmoved:
        return None


def build(scn, kw, to):
    if scn.entry:
        kw["entry"] = to + scn.entry - scn.function
    if scn.stubs:
        kw["stubs"] = {place(k): v for k, v in scn.stubs.items()}
    if scn.real and scn.real != "all":
        kw["real"] = tuple(place(k) for k in scn.real)
    if scn.patch:
        run = (scn.function,) + (tuple(scn.real) if scn.real and scn.real != "all" else ())
        kw["patch"] = [(shift(off, run), data) for off, data in scn.patch]
    # a routine's flash address held as data (a callback in a record) names the Rev E routine's
    known = {scn.function} | set(scn.stubs) | (set(scn.real) if scn.real and scn.real != "all" else set())
    kw["args"] = tuple(moved_int(a, known) for a in scn.args)
    kw["regs"] = {r: moved_int(v, known) for r, v in scn.regs.items()}
    kw["init"] = [(a, moved_bytes(b, known)) for a, b in scn.init]
    kw["patch"] = [(o, moved_bytes(b, known)) for o, b in kw.get("patch", scn.patch)]
    return dataclasses.replace(scn, **kw)


REBUILT = rebuilt()
ALL = [s for s in (move(x, REBUILT) for x in scenarios_ip24.ALL) if s]
