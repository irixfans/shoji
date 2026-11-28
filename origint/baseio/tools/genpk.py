#!/usr/bin/env python3
"""Write the functions a slice runs, as SGI's instruction sequences, into a source module for the crate.

    genpk.py IMAGE.elf functions.txt EXECUTED.txt MODULE.rs [--skip PREFIX.txt] [--range LO:HI] [--objdump CMD]

EXECUTED is a cumulative list from executed.py. A function is written when one of its blocks is in the list and it is
not in --skip's list (the previous slice's). --range keeps the functions whose offset is in [LO, HI),
to split a big slice over several modules. Run it where mips-linux-gnu-objdump is (the toolchain image).
"""
import argparse
import bisect
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import asmgen  # noqa: E402

HEAD = '''//! SGI's IP27 base I/O PROM monitor, functions %(range)s: SGI's instructions in assembly at SGI's addresses (so their bytes equal SGI's),
//! written by tools/genpk.py from the image. Spec: docs/research/specs/spec-io6prom-b.md.

#![allow(dead_code)]

use core::arch::naked_asm;
'''
FUNC = '''
/// 0x%(off)x: SGI's instructions, %(size)d bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_%(off)05x")]
#[unsafe(link_section = ".text.fn_%(off)05x")]
pub unsafe extern "C" fn f_%(off)05x() {
    naked_asm!(
%(body)s
    )
}
'''


def block_functions(path, starts):
    found = set()
    for line in Path(path).read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            off = int(line.split()[0], 16)
            found.add(starts[bisect.bisect_right(starts, off) - 1])
    return found


def written_elsewhere(src, mine):
    """Offsets of functions the other hand-written modules in `src` define: not written again."""
    found = set()
    for p in Path(src).glob("*.rs"):
        text = p.read_text()
        if p.resolve() != Path(mine).resolve() and "tools/genpk.py" not in text:
            found |= {int(m, 16) for m in re.findall(r'export_name = "rb_fn_([0-9a-f]+)"', text)}
    return found


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("functions")
    ap.add_argument("executed")
    ap.add_argument("module")
    ap.add_argument("--skip")
    ap.add_argument("--range")
    ap.add_argument("--objdump", default="mips-linux-gnu-objdump")
    a = ap.parse_args(argv[1:])
    flist = asmgen.functions(a.functions)
    starts = sorted(flist)
    want = block_functions(a.executed, starts)
    if a.skip:
        want -= block_functions(a.skip, starts)
    want -= written_elsewhere(Path(a.module).parent, a.module)
    lo, hi = (0, 1 << 32)
    if a.range:
        lo, hi = (int(x, 16) for x in a.range.split(":"))
    want = sorted(o for o in want if lo <= o < hi)
    rows = asmgen.disassemble(a.objdump, a.image, 0, max(o + flist[o][0] for o in want))
    offs = [r[0] for r in rows]
    parts = [HEAD % {"range": "%#x to %#x" % (want[0], want[-1])}]
    for off in want:
        size = flist[off][0]
        i, j = bisect.bisect_left(offs, off), bisect.bisect_left(offs, off + size)
        parts.append(FUNC % {"off": off, "size": size, "body": "\n".join(asmgen.body(rows[i:j], off, off + size, flist))})
    Path(a.module).write_text("".join(parts))
    print("%s: %d functions, %d bytes" % (a.module, len(want), sum(flist[o][0] for o in want)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
