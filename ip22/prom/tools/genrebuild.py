#!/usr/bin/env python3
"""Write every function of the user's IP22 5.3 Rev E image as a Rust `naked_asm!` item, into one module.

usage: genrebuild.py IMAGE FUNCTIONS.txt OUT.rs   (needs mips-linux-gnu-objdump on PATH: run in the toolchain image)

The module is the Rev E build's (`build.sh --image reve`, feature `rev-e`): the same names and sections as the IP24
modules (`rb_fn_<offset>`, `.text.fn_<offset>`), so build.rs places each function at SGI's address and the stock bytes
come back unchanged. The output holds SGI's instructions, so it is written into the build tree only and never committed.
`data_<offset>` entries are inline text and stay in the image as it is.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tools", "pack"))
import asmgen  # noqa: E402

BASE = 0xBFC00000

HEADER = """//! Every function of SGI's IP22 5.3 Rev E image as its own instructions in `naked_asm`, generated from the user's image by
//! `tools/genrebuild.py`. Not committed: it holds SGI's code. Each item is converted to Rust by a work package of its own.

use core::arch::naked_asm;
"""


def entries(path):
    """(offset, size, name) of each line of a function list."""
    with open(path) as f:
        rows = [line.split() for line in f if line.strip() and not line.startswith("#")]
    return [(int(off, 16), int(size, 16), name) for off, size, name in rows]


def generate(image, functions):
    """The module's text for the functions of `functions` (a list file), disassembled from `image`."""
    listed = entries(functions)
    starts = [off for off, _, _ in listed]
    end = max(off + size for off, size, _ in listed)
    rows = asmgen.disassemble(image, BASE, 0, end)
    by_off = {r[0]: i for i, r in enumerate(rows)}
    out = [HEADER]
    for off, size, name in listed:
        if name.startswith("data_"):
            continue
        part = rows[by_off[off]:by_off[off] + size // 4]
        if len(part) != size // 4 or part[-1][0] != off + size - 4:
            raise ValueError("%s: its words were not all disassembled" % name)
        item = asmgen.render(part, starts, "rebuilt_%05x" % off, off)
        out.append("/// SGI's instructions at flash offset %#x, %d bytes." % (off, size))
        out.append("\n".join(item))
        out.append("")
    return "\n".join(out)


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    text = generate(argv[1], argv[2])
    with open(argv[3], "w") as f:
        f.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
