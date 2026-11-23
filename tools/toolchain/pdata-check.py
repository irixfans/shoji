#!/usr/bin/env python3
"""usage: pdata-check.py IMAGE.DLL IMAGE.DBG

Regenerates the function table of a shipped NT 4.0 MIPS image from its code and the
function symbols in its .dbg, and compares it with the .pdata section the image carries.
Prints one line per kind of difference. Exit status 1 if an entry differs in a way that
matters to the unwinder: a different range, an entry the image does not have, or a
prologue end that skips a register save the shipped one covers.

An entry is not derivable when the shipped function is hand assembly with no stack frame
(the NEC HAL's cache-error and dispatch stubs); those are listed as missing.
"""
import os
import struct
import sys

import pefile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # -I drops it
import dbgsyms  # noqa: E402
import pdata  # noqa: E402


def sp_saves(words):
    return any(pdata.is_sp_store(w) for w in words)


def main(image, dbg):
    pe = pefile.PE(image)
    base, funcs = dbgsyms.parse(dbg)
    text = {}
    for s in pe.sections:
        if s.Characteristics & 0x20000000:
            text[s.VirtualAddress] = s.get_data()[:s.Misc_VirtualSize]

    def code(rva, n):
        for va, d in text.items():
            if va <= rva < va + len(d):
                return d[rva - va:rva - va + n]
        return b''

    ed = pe.OPTIONAL_HEADER.DATA_DIRECTORY[3]
    raw = pe.get_data(ed.VirtualAddress, ed.Size)
    shipped = {}
    for i in range(len(raw) // 20):
        b, e, h, hd, pro = struct.unpack_from('<5I', raw, 20 * i)
        shipped[b - base] = (e - base, h, hd, pro - base)
    made = {}
    for name, b, e in funcs:
        r = pdata.entry(code(b, e - b), trim=True)
        if r is not None:
            size, pro = r
            made[b] = (b + size, 0, 0, b + pro)

    exact = equivalent = 0
    problems, missing = [], []
    for b, s in sorted(shipped.items()):
        m = made.get(b)
        if m is None:
            missing.append(b)
        elif m == s:
            exact += 1
        elif m[0] != s[0] or s[1:3] != (0, 0):
            problems.append('range %#x: shipped end %#x, made %#x' % (b + base, s[0] + base, m[0] + base))
        else:
            lo, hi = sorted((m[3], s[3]))
            if sp_saves(pdata.words_of(code(lo, hi - lo))):
                problems.append('prologue %#x: shipped %#x, made %#x' % (b + base, s[3] + base, m[3] + base))
            else:
                equivalent += 1
    extra = [b for b in made if b not in shipped]
    print('%s: %d entries shipped, %d made' % (os.path.basename(image), len(shipped), len(made)))
    print('  identical                       %d' % exact)
    print('  prologue end differs, no save   %d (only scheduled non-save instructions between)' % equivalent)
    print('  not derivable (hand assembly)   %d  %s' % (len(missing), ' '.join('%#x' % (b + base) for b in missing)))
    print('  entries the image lacks         %d  %s' % (len(extra), ' '.join('%#x' % (b + base) for b in extra)))
    for p in problems:
        print('  DIFFERENT', p)
    sys.exit(1 if problems or extra else 0)


if __name__ == '__main__':
    main(*sys.argv[1:3])
