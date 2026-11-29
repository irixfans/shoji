#!/usr/bin/env python3
"""What the decoders cost, run under Unicorn: the built decoder (`build.sh`) unpacks real streams and its instructions are counted.

    decode_cost.py ELITEDEC.elf SPEC...        run where `unicorn` and `mips-linux-gnu-nm` are (the toolchain image); the
                                               ELF's raw image `elitedec.bin` (build.sh) sits beside it

SPEC is measure.py's. For each input three ways of storing it are packed and decoded back, each checked against the input:
plain LZMA at lc 1 lp 2 pb 2; the full split (`head` plan, one setting lc 1 lp 1 pb 1 for all six streams); and the partial cut
that moves branch offsets out (lc 1 lp 2 pb 2 for both streams). Instructions are counted per translation block, as dualcount.py does.
"""
import lzma
import pathlib
import struct
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import measure  # noqa: E402
import mipsplit as mp  # noqa: E402

KSEG0 = 0xFFFFFFFF80000000
CODE, SENTINEL, STACK, PROBS = 0x100000, 0x1000, 0xF00000, 0x200000
HEAD_STREAMS = ("op", "alu", "br", "jt", "lui", "mem")


def ptr(a):
    return KSEG0 | a


def pack(data, lc, lp, pb):
    return lzma.compress(data, format=lzma.FORMAT_RAW, filters=[{
        "id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": lc, "lp": lp, "pb": pb, "nice_len": 273,
        "dict_size": max(1 << 16, 1 << (max(len(data), 2) - 1).bit_length())}])


class Machine:
    def __init__(self, elf):
        from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_HOOK_BLOCK
        from unicorn import mips_const as mc
        self.mc = mc
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        self.mu.mem_map(0, 64 << 20)
        self.mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
        out = subprocess.run(["mips-linux-gnu-nm", "-n", "--defined-only", elf], check=True, capture_output=True, text=True).stdout
        self.sym = {p[2]: int(p[0], 16) for p in (line.split() for line in out.splitlines()) if len(p) == 3 and p[1] in "Tt"}
        self.mu.mem_write(CODE, pathlib.Path(elf).with_suffix(".bin").read_bytes())
        self.count = 0
        self.mu.hook_add(UC_HOOK_BLOCK, lambda uc, addr, size, ud: setattr(self, "count", self.count + size // 4))
        self.top = 0x400000

    def put(self, data):
        at, self.top = self.top, self.top + (len(data) + 0xFFF & ~0xFFF) + 0x1000
        self.mu.mem_write(at, bytes(data))
        return at

    def room(self, n):
        at, self.top = self.top, self.top + (n + 0xFFF & ~0xFFF) + 0x1000
        return at

    def call(self, name, *args):
        """(return value, instructions) of the function."""
        mc, mu = self.mc, self.mu
        for i, a in enumerate(args):
            mu.reg_write(mc.UC_MIPS_REG_4 + i, a)
        mu.reg_write(mc.UC_MIPS_REG_29, KSEG0 | STACK)
        mu.reg_write(mc.UC_MIPS_REG_31, KSEG0 | SENTINEL)
        self.count = 0
        mu.emu_start(KSEG0 | self.sym[name], KSEG0 | SENTINEL, count=2_000_000_000)
        return mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF, self.count

    def lz(self, fn, stream, n):
        out = self.room(n + 16)
        ok, cost = self.call(fn, ptr(self.put(stream)), ptr(out), n, ptr(PROBS))
        assert ok == 1, f"{fn} failed"
        return out, cost


def run(m, name, data):
    m.top = 0x400000
    n = len(data) // 4
    rows = []
    # plain
    s = pack(data, 1, 2, 2)
    out, cost = m.lz("lz122", s, len(data))
    assert bytes(m.mu.mem_read(out, len(data))) == data
    rows.append(("plain lc1 lp2 pb2", len(s), cost, 0))
    # the full split, every stream at one setting
    streams = mp.split(data, mp.Plan(regs="head"))
    packed, cost, outs = {}, 0, []
    for k in HEAD_STREAMS:
        raw = bytes(streams[k])
        packed[k] = pack(raw, 1, 1, 1)
        o, c = m.lz("lz111", packed[k], len(raw))
        assert bytes(m.mu.mem_read(o, len(raw))) == raw
        outs.append(o)
        cost += c
    table = m.put(b"".join(struct.pack(">I", o & 0xFFFFFFFF | 0x80000000) for o in outs))
    dst = m.room(len(data))
    _, inv = m.call("unsplit_head", ptr(table), ptr(dst), n)
    assert bytes(m.mu.mem_read(dst, len(data))) == data
    rows.append(("full split head, lc1 lp1 pb1", sum(map(len, packed.values())) + 3 * len(packed), cost + inv, inv))
    # the partial cut
    parts = mp.split_partial(data, ("br",), mp.Plan())
    packed, cost, outs = {}, 0, {}
    for k in ("main", "br"):
        raw = bytes(parts[k])
        packed[k] = pack(raw, 1, 2, 2)
        o, c = m.lz("lz122", packed[k], len(raw))
        assert bytes(m.mu.mem_read(o, len(raw))) == raw
        outs[k] = o
        cost += c
    dst = m.room(len(data))
    _, inv = m.call("unsplit_br", ptr(outs["main"]), ptr(outs["br"]), ptr(dst), n)
    assert bytes(m.mu.mem_read(dst, len(data))) == data
    rows.append(("partial br, lc1 lp2 pb2", sum(map(len, packed.values())) + 3 * len(packed), cost + inv, inv))
    for label, size, cost, inv in rows:
        print(f"{name:14} {label:30} {size:8} bytes  {cost:12} instructions  {cost / len(data):6.1f} per byte  inverse {inv} ({inv / n:.1f} per word)")
        sys.stdout.flush()


def main(argv):
    m = Machine(argv[1])
    for spec in argv[2:]:
        name, data, _ = measure.load(spec)
        run(m, name, data)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
