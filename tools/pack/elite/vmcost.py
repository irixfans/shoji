#!/usr/bin/env python3
"""Instructions the interpreter spends per bytecode op, counted by running its big-endian build under Unicorn.

    vmcost.py RUN-SIZE-ELF [programs]

RUN-SIZE-ELF is the `size` binary that `vm/build.sh` links at a kseg0 address (OUT/target-run/mips64-r10000-none/release/size).
The programs are test_elite's random ones; a run executes the original under Unicorn too, to count the ops the bytecode runs.
Run it where `unicorn` is installed (the toolchain image).
"""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bytecode as bc  # noqa: E402
import test_elite as t  # noqa: E402

from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_MIPS64, Uc  # noqa: E402
from unicorn import mips_const as mc  # noqa: E402

IMG, NSTACK = 0x82100000, 0x84000000


def elf_load(path):
    """([(vaddr, bytes, memsize)], {symbol: address}) of a big-endian ELF64."""
    d = Path(path).read_bytes()
    phoff, = struct.unpack(">Q", d[0x20:0x28])
    phentsize, phnum = struct.unpack(">HH", d[0x36:0x3A])
    segs = []
    for i in range(phnum):
        typ, flags, off, va, pa, fsz, msz, al = struct.unpack(">IIQQQQQQ", d[phoff + i * phentsize:phoff + (i + 1) * phentsize])
        if typ == 1:
            segs.append((va, d[off:off + fsz], msz))
    shoff, = struct.unpack(">Q", d[0x28:0x30])
    shentsize, shnum = struct.unpack(">HH", d[0x3A:0x3E])
    secs = [struct.unpack(">IIQQQQIIQQ", d[shoff + i * shentsize:shoff + (i + 1) * shentsize]) for i in range(shnum)]
    sym = next(s for s in secs if s[1] == 2)
    strs = secs[sym[6]]
    syms = {}
    for i in range(sym[5] // 24):
        name, info, other, shndx, value, size = struct.unpack(">IBBHQQ", d[sym[4] + i * 24:sym[4] + i * 24 + 24])
        syms[d[strs[4] + name:d.index(b"\0", strs[4] + name)].decode()] = value
    return segs, syms


def run_vm(elf, words):
    """(instructions the interpreter ran, v0, data) for the bytecode of `words` (and t.SUB_WORDS)."""
    segs, syms = elf_load(elf)
    img, skipped, _ = bc.encode_functions([(t.CODE, words), (t.SUB, t.SUB_WORDS)])
    assert not skipped, skipped
    shapes = bc.shape_bytes(img.table)
    calls = b"".join(struct.pack(">I", x) for x in bc.call_table(img, t.CODE))
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    phys = lambda a: a & 0x1FFFFFFF  # noqa: E731
    mu.mem_map(0x1000000, 0x200000)           # the interpreter and the native function at t.NATIVE
    mu.mem_map(phys(t.DATA), 0x400000)       # data, the cold code's stack and the image
    mu.mem_map(phys(NSTACK) - 0x10000, 0x20000)
    for va, body, msz in segs:
        mu.mem_write(phys(va), body)
    mu.mem_write(phys(t.NATIVE), struct.pack(">3I", t.ins("daddu", 4, 5, 2), t.ins("jr", t.RA), 0))
    blob_at = IMG
    shapes_at = blob_at + (len(img.blob) + 15 & ~7) + 8
    calls_at = shapes_at + len(shapes) + 8
    mu.mem_write(phys(blob_at), img.blob)
    mu.mem_write(phys(shapes_at), shapes)
    mu.mem_write(phys(calls_at), calls)
    data = bytes(0x1000)
    mu.mem_write(phys(t.DATA), data)
    mu.mem_write(phys(syms["elite_image"]), b"".join(struct.pack(">Q", x) for x in (t.va(blob_at), len(img.blob), t.va(shapes_at), t.va(calls_at), t.va(t.CODE & 0xF0000000))))
    mu.mem_write(phys(syms["elite_stack_end"]), struct.pack(">Q", t.va(t.STACK + 0x1000)))
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    stop = 0xFFFFFFFF9F000000
    mu.reg_write(mc.UC_MIPS_REG_0 + t.RA, stop)
    mu.reg_write(mc.UC_MIPS_REG_0 + t.SP, t.va(NSTACK))
    mu.reg_write(mc.UC_MIPS_REG_0 + 12, 0)         # t0: the entry offset
    count = [0]
    mu.hook_add(UC_HOOK_CODE, lambda uc, a, s, ud: count.__setitem__(0, count[0] + 1))
    mu.emu_start(syms["elite_enter"], stop, count=50_000_000)
    return count[0], mu.reg_read(mc.UC_MIPS_REG_0 + 2), bytes(mu.mem_read(phys(t.DATA), 0x1000))


def run_native(words):
    """The non-nop guest instructions the original runs outside the native function, by Unicorn's code hook."""
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    phys = lambda a: a & 0x1FFFFFFF  # noqa: E731
    mu.mem_map(phys(t.CODE), 0x200000)
    mu.mem_map(phys(t.DATA), 0x20000)
    mu.mem_map(phys(t.STACK), 0x10000)
    pack = lambda ws: b"".join(struct.pack(">I", x) for x in ws)  # noqa: E731
    mu.mem_write(phys(t.CODE), pack(words))
    mu.mem_write(phys(t.SUB), pack(t.SUB_WORDS))
    mu.mem_write(phys(t.NATIVE), pack([t.ins("daddu", 4, 5, 2), t.ins("jr", t.RA), 0]))
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    stop = t.CODE + 0x1F0000
    mu.reg_write(mc.UC_MIPS_REG_0 + t.RA, t.va(stop))
    mu.reg_write(mc.UC_MIPS_REG_0 + t.SP, t.va(t.STACK + 0x1000))
    n = [0, 0]

    def hook(uc, a, s, ud):
        a &= 0xFFFFFFFF
        if t.NATIVE <= a < t.NATIVE + 12:
            return
        if struct.unpack(">I", bytes(uc.mem_read(phys(a), 4)))[0]:
            n[0] += 1
        n[1] += 1
    mu.hook_add(UC_HOOK_CODE, hook)
    mu.emu_start(t.va(t.CODE), t.va(stop), count=200000)
    return n[0]


def main():
    import random
    elf = sys.argv[1]
    progs = int(sys.argv[2]) if len(sys.argv) > 2 else 40
    tot_i = tot_o = 0
    per = []
    for seed in range(progs):
        r = random.Random(seed)
        words = t.gen_function(r, False)
        ops = run_native(words)
        instr, _, _ = run_vm(elf, words)
        per.append(instr / ops)
        tot_i, tot_o = tot_i + instr, tot_o + ops
    print("programs %d: %d interpreter instructions for %d guest instructions: %.1f per op (per program %.1f to %.1f)" % (progs, tot_i, tot_o, tot_i / tot_o, min(per), max(per)))


if __name__ == "__main__":
    main()
