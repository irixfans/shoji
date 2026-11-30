"""Compare the libc memory and jump-buffer routines of two builds of the firmware, store for store, under Unicorn.

    tools/re-run --workspace DIR python3 rec/libc_mem_compare.py OLD_ELF NEW_ELF

Runs memmove and memset_zero over lengths, alignments and overlaps, and setjmp and longjmp on a set of register
values; each run compares the stores (width, address, value, in order outside the stack) and the memory left.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
from cpu_unicorn import M32, STACK, Machine, line, load_elf, reg, se

BASE = 0x80200000
PATTERN = bytes((i * 7 + 3) & 0xFF for i in range(400))


def machine(elf):
    image, syms = load_elf(elf)
    m = Machine(image, 0x81000000, {}, 0xFFFFFFF0, {})
    m.stores = True
    find = lambda tail: next(a for n, a in syms.items() if n.endswith(tail))
    return m, {"memmove": syms.get("fw_memmove") or find("15libc_string_mem7memmove"),
               "memset_zero": syms.get("fw_memset_zero") or find("15libc_string_mem11memset_zero"),
               "setjmp": syms["fw_setjmp"], "longjmp": syms["fw_longjmp"]}


def fill(m):
    m.mu.mem_write(BASE & 0x1FFFFFFF, PATTERN)
    m.ev = []


def result(m):
    return [line(e) for e in m.ev] + [bytes(m.mu.mem_read(BASE & 0x1FFFFFFF, len(PATTERN))).hex()]


def run_mem(m, addrs):
    out = {}
    for n in list(range(0, 75)) + [100, 130]:
        for so in range(4):
            for delta in (-70, -33, -17, -9, -5, -4, -3, -2, -1, 1, 2, 3, 4, 5, 9, 17, 33, 64, 100):
                s = BASE + 0x40 + so
                if n + (delta if delta > 0 else 0) + 0x40 + so > 400:
                    continue
                fill(m)
                m.call(addrs["memmove"], (s, s + delta, n))
                out["memmove %d %d %d" % (n, so, delta)] = result(m)
    for n in range(-3, 100):
        for o in range(4):
            fill(m)
            m.call(addrs["memset_zero"], (BASE + 0x40 + o, n & M32))
            out["memset_zero %d %d" % (n, o)] = result(m)
    return out


def run_jmp(m, addrs):
    out = {}
    for k, vals in enumerate(((0x11,) * 12, tuple(0x1000 * i + 0x80000000 for i in range(12)))):
        fill(m)
        regs = [16, 17, 18, 19, 20, 21, 22, 23, 30, 25, 31]
        for r, v in zip(regs, vals):
            m.mu.reg_write(reg(r), se(v & M32))
        m.mu.reg_write(reg(2), 0)
        ret = m.call(addrs["setjmp"], (BASE + 0x40,))          # call() resets sp, ra and v0, not the rest
        out["setjmp %d" % k] = result(m) + ["ret %#x" % ret]
        for val in (0, 1, 7):
            buf = struct.pack(">13I", *[SENTINEL if i == 0 else 0x8000_0000 + 0x100 * i for i in range(13)])
            m.mu.mem_write((BASE + 0x40) & 0x1FFFFFFF, buf)
            m.ev = []
            ret = m.call(addrs["longjmp"], (BASE + 0x40, val))
            state = [m.mu.reg_read(reg(r)) & M32 for r in (29, 30, 16, 17, 18, 19, 20, 21, 22, 23, 25)]
            out["longjmp %d %d" % (k, val)] = result(m)[:-1] + ["ret %#x" % ret, " ".join("%#x" % x for x in state)]
    return out


from cpu_unicorn import SENTINEL                     # noqa: E402


def main(old, new):
    runs = []
    for elf in (old, new):
        m, addrs = machine(elf)
        runs.append({**run_mem(m, addrs), **run_jmp(m, addrs)})
    bad = 0
    for k in runs[0]:
        if runs[0][k] != runs[1][k]:
            bad += 1
            if bad <= 5:
                print("DIFF", k)
                for a, b in zip(runs[0][k], runs[1][k]):
                    if a != b:
                        print("  old", a[:80])
                        print("  new", b[:80])
                        break
    print("%d runs compared, %d differences, %d stores logged in all" % (
        len(runs[0]), bad, sum(len(v) - 1 for v in runs[0].values())))
    return bad


if __name__ == "__main__":
    sys.exit(1 if main(sys.argv[1], sys.argv[2]) else 0)
