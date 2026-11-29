#!/usr/bin/env python3
"""Run a MIPS build of cm.c's decoder under Unicorn and count the instructions it takes.

    mipsrun.py BIN ENTRY ORDER STREAM ORIGINAL [--fast] N [N...]      ORDER is be or le; ENTRY is cm_decode's address (hex)

BIN is build-mips.sh's cm.bin (linked at 0x81000000). It decodes the first N bytes of STREAM and the result is compared with
the first N bytes of ORIGINAL. Prints, per N, the instructions from the call to its return, counted at translation-block
granularity as dualcount.py does, so the figure is the same kind. --fast counts in chunks of a million instructions instead, with no callback per block: quick for
long runs, exact to about a chunk. N = 0 gives the set-up cost alone (tables, nothing decoded).
Run where `unicorn` is installed (the toolchain image).
"""
import sys
from pathlib import Path

BASE = 0x81000000
IN_AT, OUT_AT, ARENA_AT, STACK = 0x81100000, 0x81200000, 0x81400000, 0x84700000
MAP_PHYS, MAP_LEN = 0x1000000, 0x3800000


CHUNK = 100_000


def run(code, entry, little, stream, n, fast=False):
    from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_HOOK_BLOCK
    from unicorn import mips_const as mc
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if little else UC_MODE_BIG_ENDIAN))
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    mu.mem_map(MAP_PHYS, MAP_LEN)
    mu.mem_write(MAP_PHYS, code)
    mu.mem_write(IN_AT - BASE + MAP_PHYS, stream)
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    sx = lambda a: a | 0xFFFFFFFF00000000
    ret = BASE + 0x80000
    for reg, v in ((mc.UC_MIPS_REG_4, IN_AT), (mc.UC_MIPS_REG_5, OUT_AT), (mc.UC_MIPS_REG_6, n), (mc.UC_MIPS_REG_7, ARENA_AT),
                   (mc.UC_MIPS_REG_SP, STACK), (mc.UC_MIPS_REG_RA, ret), (mc.UC_MIPS_REG_25, entry)):
        mu.reg_write(reg, sx(v))
    if not fast:
        total = [0]
        mu.hook_add(UC_HOOK_BLOCK, lambda uc, addr, size, ud: total.__setitem__(0, total[0] + size // 4))
        mu.emu_start(sx(entry), sx(ret), count=20_000_000_000)
        return total[0], bytes(mu.mem_read(OUT_AT - BASE + MAP_PHYS, n))
    # no Python callback per block: run in chunks of CHUNK instructions and add up the chunks
    total, pc = 0, sx(entry)
    while True:
        mu.emu_start(pc, sx(ret), count=CHUNK)
        pc = mu.reg_read(mc.UC_MIPS_REG_PC)
        if pc == sx(ret) or pc == ret:
            break
        total += CHUNK
    return total + CHUNK // 2, bytes(mu.mem_read(OUT_AT - BASE + MAP_PHYS, n))


def main(argv):
    code = Path(argv[1]).read_bytes()
    entry = int(argv[2], 16)
    little = argv[3] == "le"
    stream = Path(argv[4]).read_bytes() + bytes(16)
    orig = Path(argv[5]).read_bytes()
    fast = argv[6] == "--fast"
    for n in map(int, argv[7 if fast else 6:]):
        total, out = run(code, entry, little, stream, n, fast)
        ok = out == orig[:n]
        print(f"n={n} instructions={total} ok={ok}" + (f" per_byte={total / n:.1f}" if n else ""), flush=True)
        if not ok:
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
