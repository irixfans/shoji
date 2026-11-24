"""Record SGI's tune player (0x81000994) under Unicorn against a scripted audio block.

    tools/re-run --workspace DIR python3 rec/audio_chime.py [CASE...] > audio_chime_stock.txt

DIR/rec holds uc.py, fw418.flat and this script. Everything the player asks of the machine is an
event: reads and writes of the audio block, bus syncs, delays, cache flushes, variable lookups,
messages, the tile, the copies. A case ends in the event count, a hash of the event lines, a hash
of the sound RAM and the ring tile, and the allocation pointer. Each case's script is on its line.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
import uc as ucmod
from uc import load_flat, se, STACK

# A MIPS64 release 1 core with an FPU (MIPS IV and the original NaN and overflow results, as the R5000): the
# default model is a release 6 core.
_new = ucmod.Uc
ucmod.Uc = lambda *a: (lambda m: (m.ctl_set_cpu_model(mc.UC_CPU_MIPS64_5KF), m)[1])(_new(*a))

PLAYER = 0x81000994
PLAY = 0x81039930
PLUCK = 0x81001368
VOICE_REC = 0x80720000
ARGV = 0x80710000
POWER_UP = 0x81001590
DELAY = 0x81006240
READ64 = 0x81004D70
WRITE64 = 0x81004D84
SYNC = 0x81004DAC
FLUSH = 0x81004D18
PRINTF = 0x810442DC
GETENV = 0x81040850
TILE = 0x81002BAC
MEMMOVE = 0x81040AE0
MEMSET = 0x81040D28
BUMP = 0x8105FFF8
NOISE_SLOT = STACK - 0x100 - 0x88 - 0x30 - 0x80 - 0x18 + 0x14

PCM = 0xA1400400
PCM_LEN = 0x100000
TILE_AT = 0x80A00000
TILE_LEN = 0x2000
STRINGS = 0x80700000
AUDIO = 0x1F300000
CRIME = 0x14000000


def phys(a):
    return a & 0x1FFFFFFF


def norm(a):
    a &= 0xFFFFFFFF
    if phys(PCM) <= phys(a) < phys(PCM) + PCM_LEN:
        return "p%x" % (phys(a) - phys(PCM))
    if phys(TILE_AT) <= phys(a) < phys(TILE_AT) + TILE_LEN:
        return "t%x" % (phys(a) - phys(TILE_AT))
    return "?%x" % a


def fnv(data, h=0xCBF29CE484222325):
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


class Run:
    def __init__(self, case):
        self.case = case
        self.events = []
        self.status_reads = 0
        self.reg0_at = 0
        self.last_reg = 0
        fw = self.fw = load_flat("/work/rec/fw418.flat")
        mu = self.mu = fw.mu
        mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, mu.reg_read(mc.UC_MIPS_REG_CP0_STATUS) | (1 << 29))
        # Calls the player makes that need a machine: stand-ins that return at once.
        ret = 0x03E00008
        for a in (FLUSH, PRINTF, GETENV, TILE):
            fw.w32(a, ret)
            fw.w32(a + 4, 0)
        env = case["env"]
        words = []
        at = STRINGS
        self.strings = {}
        for name, val in env.items():
            fw.wb(at, val.encode() + b"\0")
            self.strings[name] = at
            at += 0x40
        self.env = env
        for addr, cb in ((READ64, self.on_read64), (WRITE64, self.on_write64), (DELAY, self.on_delay), (SYNC, self.on_sync), (FLUSH, self.on_flush),
                         (PRINTF, self.on_printf), (GETENV, self.on_getenv), (TILE, self.on_tile),
                         (MEMMOVE, self.on_memmove), (MEMSET, self.on_memset)):
            mu.hook_add(UC_HOOK_CODE, cb, begin=se(addr), end=se(addr))
        if case.get("seed"):
            fw.w32(NOISE_SLOT, case["seed"])

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def cstr(self, a):
        return self.fw.cstr(a).decode("latin1")

    def skip(self):
        self.mu.reg_write(mc.UC_MIPS_REG_PC, se(self.reg(31)))

    def on_read64(self, uc, addr, size, ud):
        a = self.reg(4)
        v = 0
        if a == 0xBF300000:
            if self.case["present"]:
                v = (((self.status_reads * 0x7A0) & 0xFE0) << 4) | 2
                self.status_reads += 1
        elif a == 0xBF300018:
            q = self.case["reg0"]
            if self.last_reg == 0:
                v = q[min(self.reg0_at, len(q) - 1)]
                self.reg0_at += 1
            else:
                v = 0x1000 + self.last_reg
        self.events.append("rd %x %x" % (a, v))
        self.mu.reg_write(mc.UC_MIPS_REG_2, 0)
        self.mu.reg_write(mc.UC_MIPS_REG_3, se(v))
        self.skip()

    def on_write64(self, uc, addr, size, ud):
        hi, lo, a = self.reg(4), self.reg(5), self.reg(6)
        if a == 0xBF300008:
            self.last_reg = (lo >> 17) & 0xFF
        if a == 0xBF310000:
            lo = (lo - phys(TILE_AT)) & 0xFFFFFFFF
        self.events.append("wr %x %x %x" % (a, hi, lo))
        self.skip()

    def on_delay(self, uc, addr, size, ud):
        a = self.reg(4)
        self.events.append("delay %d" % (a - (1 << 32) if a & 0x80000000 else a))
        self.skip()

    def on_sync(self, uc, addr, size, ud):
        self.events.append("sync")
        self.skip()

    def on_flush(self, uc, addr, size, ud):
        self.events.append("flush")
        self.skip()

    def on_printf(self, uc, addr, size, ud):
        self.events.append("msg %s" % self.cstr(self.reg(4)).replace("\n", "\\n"))
        self.skip()

    def on_getenv(self, uc, addr, size, ud):
        name = self.cstr(self.reg(4))
        self.events.append("env %s" % name)
        self.mu.reg_write(mc.UC_MIPS_REG_2, se(self.strings.get(name, 0)))
        self.skip()

    def on_tile(self, uc, addr, size, ud):
        self.events.append("tile")
        self.mu.reg_write(mc.UC_MIPS_REG_2, se(TILE_AT))
        self.skip()

    def on_memmove(self, uc, addr, size, ud):
        self.events.append("mv %s %s %x" % (norm(self.reg(4)), norm(self.reg(5)), self.reg(6)))

    def on_memset(self, uc, addr, size, ud):
        self.events.append("zero %s %x" % (norm(self.reg(4)), self.reg(5)))

    def play(self):
        c = self.case
        self.ret = None
        if "args" in c:
            at = ARGV + 0x40
            ptrs = []
            for a in c["args"]:
                self.fw.wb(at, a.encode() + b"\0")
                ptrs.append(at)
                at += 0x10
            for i, p in enumerate(ptrs):
                self.fw.w32(ARGV + 4 * i, p)
            self.fw.call(PLAY, (len(ptrs), ARGV, 0, 0))
            self.ret = self.reg(2)
        else:
            self.fw.call(PLAYER, (c["tune"],))
        ram = lambda base, n: bytes(self.mu.mem_read(phys(base), n))
        mem = fnv(ram(TILE_AT, TILE_LEN), fnv(ram(PCM, PCM_LEN)))
        bump = struct.unpack(">I", ram(BUMP, 4))[0]
        ev = "\n".join(self.events).encode()
        return len(self.events), fnv(ev), mem, ("-" if bump == 0 else "%x" % (bump - PCM)), self.events


def case(name, tune=11, volume="80", audiopass=None, reg0=(0, 0), present=True, seed=0, args=None):
    env = {"volume": volume}
    if audiopass is not None:
        env["audiopass"] = audiopass
    c = dict(name=name, tune=tune, env=env, reg0=list(reg0), present=present, seed=seed)
    if args is not None:
        c["args"] = args
    return c


CASES = [
    case("absent", present=False),
    case("normal"),
    case("busy-twice", reg0=(0x8000, 0x8000, 0, 0)),
    case("busy-always", reg0=(0x8000,)),
    case("power-slow", reg0=(0, 0x4000, 0)),
    case("power-fail", reg0=(0, 0x4000, 0x4000)),
    case("audiopass-1", audiopass="1"),
    case("audiopass-0", audiopass="0"),
    case("volume-0", volume="0"),
    case("volume-300", volume="300"),
    case("volume-negative", volume="-5"),
    case("volume-hex", volume="0x20"),
] + [case("tune-%d" % t, tune=t) for t in range(11)] + [
    case("play-3", args=["play", "3"]),
    case("play-hex", args=["play", "0x2"]),
    case("play-12", args=["play", "12"]),
    case("play-none", args=["play"]),
    case("play-two", args=["play", "1", "2"]),
    case("tune-6-seed", tune=6, seed=0x12345678),
    case("tune-4-seed-2", tune=4, seed=0xFFFFFFF0),
    # The stack word the start-up chime finds in the stock text-console boot (0x810443f0; see NOISE_SEED_FIRST).
    case("tune-0-boot-seed", tune=0, seed=0x810443F0),
]


def bits(f):
    return struct.unpack(">I", struct.pack(">f", f))[0]


# Voices of our own, to reach what the tunes do not: an odd sample count, a line of length 1, a line that
# the output overruns, amplitudes that make the word conversion overflow, and a NaN.
VOICES = [
    dict(name="odd", length=5, samples=7, offset=0, amp=bits(1000.0), terms=[bits(f) for f in (0.99, 0.5, 0.4, 0.6)], work=0x800, seed=0),
    dict(name="even", length=6, samples=8, offset=3, amp=bits(1000.0), terms=[bits(f) for f in (0.95, 0.5, 0.5, 0.5)], work=0x800, seed=0x1234),
    dict(name="length-1", length=1, samples=5, offset=0, amp=bits(500.0), terms=[bits(f) for f in (1.0, 0.5, 0.3, 0.7)], work=0x800, seed=7),
    dict(name="three", length=4, samples=3, offset=1, amp=bits(70000.0), terms=[bits(f) for f in (0.9, 0.2, 0.8, 0.6)], work=0x800, seed=0xFFFFFFFF),
    dict(name="lead-3", length=7, samples=64, offset=0, amp=bits(9000.0), terms=[bits(f) for f in (0.99, 0.5, 0.5, 0.5)], work=0x800, seed=99),
    dict(name="overrun", length=12, samples=161, offset=0, amp=bits(8000.0), terms=[bits(f) for f in (0.98, 0.5, 0.5, 0.5)], work=0x400, seed=5),
    dict(name="overflow", length=9, samples=40, offset=0, amp=bits(3.0e9), terms=[bits(f) for f in (1.0, 0.5, 0.5, 0.5)], work=0x800, seed=11),
    dict(name="nan", length=8, samples=20, offset=0, amp=0x7FC00000, terms=[bits(f) for f in (1.0, 0.5, 0.5, 0.5)], work=0x800, seed=3),
]
VOICE_LEN = 0x1000


def play_voice(v):
    fw = load_flat("/work/rec/fw418.flat")
    mu = fw.mu
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, mu.reg_read(mc.UC_MIPS_REG_CP0_STATUS) | (1 << 29))
    for i, w in enumerate([v["length"], v["samples"], v["offset"], v["amp"]] + v["terms"]):
        fw.w32(VOICE_REC + 4 * i, w)
    slot = STACK - 0x100 - 0x80 - 0x18 + 0x14
    fw.w32(slot, v["seed"])
    fw.call(PLUCK, (VOICE_REC, PCM, PCM + v["work"]))
    mem = bytes(mu.mem_read(phys(PCM), VOICE_LEN))
    # A NaN's payload is the machine's choice (zero times infinity), so one NaN is as good as another.
    words = [struct.unpack(">I", mem[i:i + 4])[0] for i in range(0, len(mem), 4)]
    mem = b"".join(struct.pack(">I", 0x7FC00000 if (w & 0x7F800000) == 0x7F800000 and w & 0x7FFFFF else w) for w in words)
    after = struct.unpack(">I", bytes(mu.mem_read(phys(slot), 4)))[0]
    return fnv(mem), after


def voice_line(v):
    mem, after = play_voice(v)
    return "voice %s length=%d samples=%d offset=%d amp=%x terms=%s work=%x seed=%x -> mem=%016x seed-after=%x" % (
        v["name"], v["length"], v["samples"], v["offset"], v["amp"], ",".join("%x" % t for t in v["terms"]),
        v["work"], v["seed"], mem, after)


def fmt(c, n, eh, mh, bump, ret):
    return ("case %s tune=%d args=%s volume=%s audiopass=%s reg0=%s present=%d seed=%x -> ret=%s events=%d ehash=%016x "
            "mem=%016x bump=%s") % (
        c["name"], c["tune"], "/".join(c.get("args", ["-"])), c["env"]["volume"], c["env"].get("audiopass", "-"),
        ",".join("%x" % v for v in c["reg0"]), c["present"], c["seed"], "-" if ret is None else "%x" % ret,
        n, eh, mh, bump)


def main():
    want = sys.argv[1:]
    dump = want and want[0] == "--dump"
    if dump:
        want = want[1:]
    print("# Tune player and codec power-up of the stock 4.18 firmware (0x81000994 and 0x81001590) under Unicorn,")
    print("# against a scripted audio block. Columns: case, script, then the number of events, FNV-1a/64 of the")
    print("# event lines, of the sound RAM and ring tile, and the allocation pointer after (offset in the sound RAM).")
    for c in CASES:
        if want and c["name"] not in want:
            continue
        r = Run(c)
        n, eh, mh, bump, events = r.play()
        print(fmt(c, n, eh, mh, bump, r.ret), flush=True)
        if dump:
            sys.stderr.write("\n".join(events) + "\n")
    if not want:
        print("# The pluck routine (0x81001368) on voice records of our own: columns as the cases'; the output buffer")
        print("# is the first 4 KiB of the sound RAM, the delay line sits `work` bytes into it.")
        for v in VOICES:
            print(voice_line(v), flush=True)


main()
