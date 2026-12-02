"""Package ip27-reset-r3: the three exception stops in one routine at 0x2d3c (the unused-vector stop, the POD-entry stop at 0x2e30 and the cache-error stop at 0x2f30).

SGI's instructions in assembly (they run with no stack), so the scenarios show what the bytes reach: the handler parked in `$f2` or `$f1`, or neither, then each report."""
import itertools

from fuzz import fuzz
from harness import KSEG1, Stub
from scenarios import ALL

HOOK = KSEG1 + 0x3470                      # a function start the scenarios stub: a callback pointer lands there
CALLEES = {0x3470: (2, "s"), 0x5AEA4: (2, "s"), 0x50C8: (0, "z"), 0x5914: (0, "z"), 0x2788: (2, "s"), 0x5340: (3, "s"), 0x38FE0: (0, "z")}
PICK = itertools.count()                  # every fourth scenario has no $f2 handler and a $f1 one
CACHE_ERR = (0xC0000000, 0xC0000001, 0x80000000, 0x40000000, 0, 0x3FFFFFFF)

for off, name, cerr in ((0x2D3C, "unimplemented", False), (0x2E30, "pod_entry", False), (0x2F30, "cache_error", True)):
    fuzz("ip27_reset_r3.fn_02d3c.%s" % name, 0x2D3C, 16, lambda r: (), CALLEES, noise=False, ret_bits=0, fout=(1, 2, 31), entry=off,
         regs=lambda r, a: {"f2": r.choice((0, HOOK)), "f1": r.choice((0, r.getrandbits(40) | 1))} if next(PICK) % 4 else {"f2": 0, "f1": r.getrandbits(40) | 1},
         cp0=lambda r, a, cerr=cerr: {(12, 0): [r.getrandbits(32) & 0xFF00], **{(c, 0): [r.getrandbits(32)] for c in (13, 14, 8)},
                                      **({(27, 0): [r.choice(CACHE_ERR)]} if cerr else {})},
         note="the handler in $f2 runs, else the one in $f1, else the report for this entry")

for s in ALL:       # the report routine never returns, and the registers the calls before it leave in `ra` would send a stub back into the loop
    if s.name.startswith("ip27_reset_r3.fn_02d3c"):
        s.stubs[0x2788] = Stub(0, 2, "fn_02788", stop=True)
        if s.entry != 0x2D3C:
            s.stubs[0x38FE0] = Stub(0, 0, "fn_38fe0", stop=True)
