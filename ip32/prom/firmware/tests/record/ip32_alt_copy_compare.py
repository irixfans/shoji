"""Run SGI's second copy of the platform file (IP32.c, 0x81022c40 to 0x81023e30) and the rebuilt routines under Unicorn
on the same scripted machine and compare what each does: the calls out of the copy (with their arguments), the chip
register accesses in order, the return value and the memory the routine owns.

    tools/re-run --workspace DIR python3 rec/ip32_alt_copy_compare.py [--seeds N] [--only NAME]... [--show] [--missed]

DIR holds fw418.flat (the 4.18 firmware segment at its run-time addresses, see flat.py), firmware.elf and firmware.nm
(`mips-linux-gnu-nm -C -n firmware.elf`) of a build with `--features fixture`, so every routine and every call out of
the copy is a symbol, and this script under rec/. The container sees DIR as /work. Exit status 1 when any scenario
differs.

A scenario is one routine called once with a world the seed makes: statics, cache geometry, a clock chip and CRIME
bank registers that answer from the seed, and scripted answers for every routine the copy calls (memory size, the
processor ID, the segment list, the tree builder). Both builds see the same seed, so they take the same path exactly
when they do the same thing. A call that never returns in SGI's (a reset, the power-off, an assertion that stops the
machine) ends the scenario at that call in both; the routines that loop for ever stop after 40 calls out.
"""
import random
import re
import struct
import sys

from unicorn import (Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_HOOK_CODE, UC_HOOK_BLOCK, UcError)
from unicorn.mips_const import UC_CPU_MIPS64_VR5432, UC_MIPS_REG_PC
import unicorn.mips_const as mc

RAM = 0x02000000
SENT = 0x80700000
STACK = 0x80800000
IMAGE = (0x81000000, 0x81080000)
POOL, POOL_NODE, POOL_NODES = 0x81100000, 0x40, 16
BUF = 0x81110000
SEGS, SEG_STEP = 0x81120000, 0x1000
ISA_PA, ISA_LEN = 0x1F3A0000, 0x10000
CRIME_PA, CRIME_LEN = 0x14000000, 0x1000
ALT_TEXT, ALT_END = 0x810A0000, 0x810C0000      # where link.ld puts the fixture's copy of the routines
FLASH_PA, FLASH_LEN = 0x03000000, 0x1000        # a flash window that can be busy: KSEG0 0x83000000, outside the model's RAM
FLASH_VA = 0x83000000
BUDGET = 3_000_000
CALL_CAP = 40
AREA_STOCK = 0x81054F58

# Calls out of the copy: name -> stock address, then the rebuilt wrappers' symbols (suffixes of the nm names).
EXTERN = {
    "serial_tx_raw": (0x8100A120, ["alt_serial_tx_raw"]),
    "printf": (0x810442DC, ["alt_printf0", "alt_printf1"]),
    "sprintf": (0x81044634, ["alt_sprintf3", "alt_sprintf4"]),
    "puts_raw_console": (0x810393E0, ["alt_puts_raw_console"]),
    "panic": (0x8103A76C, ["alt_panic"]),
    "assert_fail": (0x81003F5C, ["alt_assert_fail"]),
    "blink_b": (0x81004E50, ["alt_hard_reset_request"]),
    "blink_a": (0x81004E34, ["alt_soft_reset_request"]),
    "io_sync": (0x81004DAC, ["alt_io_sync_stub"]),
    "delay_us": (0x81006240, ["alt_delay_us"]),
    "power_off": (0x81002F60, ["alt_power_off"]),
    "read64": (0x81004D70, ["alt_read64"]),
    "write64": (0x81004D84, ["alt_write64"]),
    "get_eaddr": (0x81005674, ["alt_get_eaddr"]),
    "measure_count_rate": (0x81004F40, ["alt_measure_count_rate"]),
    "read_prid": (0x81004E04, ["alt_read_prid_normalised"]),
    "create_initial_free_memory": (0x81003E4C, ["alt_create_initial_free_memory"]),
    "memory_size_bytes": (0x81003CEC, ["alt_memory_size_bytes"]),
    "add_free_descriptor": (0x810167A8, ["alt_add_free_descriptor"]),
    "split_descriptor_type": (0x81016568, ["alt_split_descriptor_type"]),
    "add_child": (0x8100C030, ["alt_add_child"]),
    "next_segment_header": (0x810254D8, ["alt_next_segment_header"]),
    "strcmp": (0x81046C34, ["alt_strcmp"]),
}
# Stock calls the rebuild does not make: no effect a request shows (an empty routine) or pure helpers it inlines.
STOCK_ONLY = {"noop_hook": 0x81002AF0, "hex_digit_char": 0x81002D28, "min_signed": 0x81045484}
TERMINAL = {"assert_fail", "blink_a", "blink_b", "power_off"}

# SGI's statics by address, and the rebuilt ones by symbol.
STATICS = {
    "first_start": (0x81054260, "start::FIRST_START"), "isa_ready": (0x81054264, "start::ISA_READY"),
    "icache_size": (0x81060030, "ICACHE_SIZE"), "dcache_size": (0x81060034, "DCACHE_SIZE"),
    "scache_size": (0x81060038, "SCACHE_SIZE"), "scache_copy": (0x8106003C, "SCACHE_SIZE_COPY"),
    "icache_line": (0x81060044, "ICACHE_LINE"), "dcache_line": (0x81060048, "DCACHE_LINE"),
    "scache_line": (0x8106004C, "SCACHE_LINE"), "memory_size": (0x81062590, "ip32_alt_copy::MEMORY_SIZE_CACHE"),
}

# name: (stock entry, rebuilt symbol or list, arguments, returns a value)
FUNCS = {
    "fn_022c40": (0x81022C40, "ip32_alt_copy_fn_022c40", "c", False),
    "fn_022c64": (0x81022C64, "ip32_alt_copy_fn_022c64", "s", False),
    "code_022c98": (0x81022C98, "unlisted_code_022c98", "", "str"),
    "name_serial0": (0x81022CA4, "console_name_serial0", "", "str"),
    "name_keyboard": (0x81022CB0, "console_name_keyboard", "", "str"),
    "name_pointer": (0x81022CBC, "console_name_pointer", "", "str"),
    "fn_022cc8": (0x81022CC8, "ip32_alt_copy_fn_022cc8", "b", False),
    "code_022d00": (0x81022D00, "unlisted_code_022d00", "h", "byte"),
    "fn_022d30": (0x81022D30, "ip32_alt_copy_fn_022d30", "b", False),
    "harreset": (0x81022DDC, "cpu_harreset_022ddc", "", False),
    "softreset": (0x81022E08, "cpu_softreset_022e08", "", False),
    "fn_022e3c": (0x81022E3C, "ip32_alt_copy_fn_022e3c", "", False),
    "fn_022eb8": (0x81022EB8, "ip32_alt_copy_fn_022eb8", "w", False),
    "fn_022ff0": (0x81022FF0, "ip32_alt_copy_fn_022ff0", "", False),
    "fn_02308c": (0x8102308C, "ip32_alt_copy_fn_02308c", "", True),
    "code_02324c": (0x8102324C, "unlisted_code_02324c", "dws", False),
    "fn_0232c4": (0x810232C4, "ip32_alt_copy_fn_0232c4", "o", False),
    "fn_023330": (0x81023330, "ip32_alt_copy_fn_023330", "v", True),
    "code_023358": (0x81023358, "unlisted_code_023358", "ec", False),
    "fn_0233ac": (0x810233AC, "ip32_alt_copy_fn_0233ac", "n", False),
    "fn_023478": (0x81023478, "ip32_alt_copy_fn_023478", "n", False),
    "fn_023540": (0x81023540, "ip32_alt_copy_fn_023540", "n", False),
    "fn_023574": (0x81023574, "ip32_alt_copy_fn_023574", "t", False),
    "fn_023664": (0x81023664, "ip32_alt_copy_fn_023664", "", True),
    "fn_0236bc": (0x810236BC, "ip32_alt_copy_fn_0236bc", "p", False),
    "fn_023888": (0x81023888, "ip32_alt_copy_fn_023888", "", True),
    "code_023890": (0x81023890, "unlisted_code_023890", "", True),
    "fn_023ad4": (0x81023AD4, "ip32_alt_copy_fn_023ad4", "", False),
    "fn_023bac": (0x81023BAC, "ip32_alt_copy_fn_023bac", "wwww", False),
    "fn_023c04": (0x81023C04, "ip32_alt_copy_fn_023c04", "xyl", False),
    "fn_023c4c": (0x81023C4C, "ip32_alt_copy_fn_023c4c", "m", False),
    "fn_023cd4": (0x81023CD4, "ip32_alt_copy_fn_023cd4", "", True),
}
# Scenarios that reach what the plain ones cannot: name -> (routine, what changes). The clock measurement reports no
# ticks (the divide traps); the flash stays busy a few reads after each byte.
VARIANTS = {
    "fn_02308c_zero": ("fn_02308c", "zero_ticks"),
    "code_02324c_busy": ("code_02324c", "busy_flash"),
}
TABLE_RATES = [1000000, 2000000, 4000000, 8000000, 12000000, 16000000, 20000000, 25000000, 30000000, 33000000, 36000000,
               40000000, 50000000, 66666000, 75000000, 87370000, 90000000, 97500000, 100000000, 112500000, 120000000,
               125000000, 137500000, 150000000, 162500000, 175000000, 200000000, 212500000, 225000000]
FAMILIES = [4, 9, 0x0E, 0x20, 0x21, 0x23, 0x27, 5, 0x28, 0x10, 0x00, 0xFF, 0x22, 0x24]
SEGMENT_NAMES = ["env", "version", "sloader", "post1", "firmware", "versionX", "ver", ""]


def se(a):
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a


def ph(a):
    return a & 0x1FFFFFFF


def load_stock(path):
    return open(path, "rb").read().ljust(ALT_END - 0x81000000, b"\0")


def load_ours(path):
    d = open(path, "rb").read()
    phoff, = struct.unpack(">I", d[28:32])
    phentsize, phnum = struct.unpack(">HH", d[42:46])
    buf = bytearray(ALT_END - 0x81000000)
    for i in range(phnum):
        t, off, va, pa, fsz, msz, fl, al = struct.unpack(">8I", d[phoff + i * phentsize:phoff + (i + 1) * phentsize])
        if t == 1 and (va < 0x81060000 or ALT_TEXT <= va < ALT_END) and fsz:
            buf[va - 0x81000000:va - 0x81000000 + fsz] = d[off:off + fsz]
    return bytes(buf)


def symbols(path):
    out = {}
    for line in open(path):
        p = line.rstrip("\n").split(" ", 2)
        if len(p) == 3:
            out[p[2]] = int(p[0], 16)
    return out


def find(sym, suffix):
    hits = [a for n, a in sym.items() if n.endswith("::" + suffix) or n == suffix]
    return hits[0] if hits else None


class World:
    """One build under Unicorn: its image, the addresses that stop the run, the statics and the chips."""

    def __init__(self, image, hooks, statics, area, track=False):
        self.mu = mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        mu.ctl_set_cpu_model(UC_CPU_MIPS64_VR5432)
        mu.mem_map(0, RAM)
        self.image = image
        self.hooks = hooks                       # address -> name
        self.statics = statics                   # name -> address
        self.area = area
        mu.mmio_map(ISA_PA, ISA_LEN, self.isa_r, None, self.isa_w, None)
        mu.mmio_map(CRIME_PA, CRIME_LEN, self.crime_r, None, self.crime_w, None)
        mu.mmio_map(FLASH_PA, FLASH_LEN, self.flash_r, None, self.flash_w, None)
        self.unreached = None                    # address of the build's word that names the path `unreached` stopped at
        for a in hooks:
            mu.hook_add(UC_HOOK_CODE, self.stop_at_hook, None, se(a), se(a))
        self.hit = None
        self.skip = None
        self.blocks = set()
        if track:
            mu.hook_add(UC_HOOK_BLOCK, self.note_block)

    def note_block(self, uc, address, size, ud):
        self.blocks.update(range(address & 0xFFFFFFFF, (address & 0xFFFFFFFF) + size, 4))

    def stop_at_hook(self, uc, addr, size, ud):
        if addr & 0xFFFFFFFF == self.skip:       # the routine under test is itself one the copy calls out to
            self.skip = None
            return
        self.hit = addr & 0xFFFFFFFF
        uc.emu_stop()

    # The clock chip: registers answer from the seed; every access is logged.
    def isa_r(self, uc, off, size, ud):
        reg = off >> 8
        r = self.rng.random()
        if reg == 0x0C:
            v = self.rng.choice([0x00, 0x80, 0x80, 0xFF, 0x7F])
        elif r < 0.25:
            v = 0
        elif r < 0.4:
            v = self.rng.choice([1, 2, 3, 0x10, 0x20, 0x40, 0x80])
        else:
            v = self.rng.getrandbits(8)
        self.log.append(("isa_r", reg, v))
        return v

    def isa_w(self, uc, off, size, val, ud):
        self.log.append(("isa_w", off >> 8, val & 0xFF))

    def crime_r(self, uc, off, size, ud):
        v = self.banks.get(off, 0)
        self.log.append(("crime_r", off, size, v))
        return v

    def crime_w(self, uc, off, size, val, ud):
        self.log.append(("crime_w", off, size, val))

    # The flash window: a byte reads back as written, but with bit 7 inverted for `flash_wait` reads after each write.
    def flash_r(self, uc, off, size, ud):
        v = self.flash.get(off, 0)
        if self.flash_left > 0:
            self.flash_left -= 1
            v ^= 0x80
        self.log.append(("flash_r", off, v))
        return v

    def flash_w(self, uc, off, size, val, ud):
        self.flash[off] = val & 0xFF
        self.flash_left = self.flash_wait
        self.log.append(("flash_w", off, val & 0xFF))

    def r32(self, a):
        return struct.unpack(">I", bytes(self.mu.mem_read(ph(a), 4)))[0]

    def w32(self, a, v):
        self.mu.mem_write(ph(a), struct.pack(">I", v & 0xFFFFFFFF))

    def w8(self, a, v):
        self.mu.mem_write(ph(a), bytes([v & 0xFF]))

    def rd(self, a, n):
        return bytes(self.mu.mem_read(ph(a), n))

    def cstr(self, a, limit=200):
        out = b""
        while len(out) < limit:
            c = self.rd(a + len(out), 1)
            if c == b"\0":
                break
            out += c
        return out.decode("latin-1")

    def norm(self, v):
        """An argument as the two builds can be compared: image addresses by their text, stack addresses alike."""
        if IMAGE[0] <= v < IMAGE[1]:
            return ("str", self.cstr(v, 80))
        if STACK - 0x2000 <= v < STACK:
            return "STACK"
        return v

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def setreg(self, n, v):
        self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % n), se(v & 0xFFFFFFFF))

    def pool_node(self):
        n = self.nodes
        self.nodes += 1
        a = POOL + POOL_NODE * n
        self.mu.mem_write(ph(a), bytes(POOL_NODE))
        return a

    def fmt(self, text, args):
        out, i = "", 0
        for m in re.finditer(r"%(08x|0x|0|s|d|x)|%%|[^%]+", text):
            tok = m.group(0)
            if tok == "%%":
                out += "%"
            elif tok.startswith("%"):
                kind = m.group(1)
                a = args[i] if i < len(args) else 0
                i += 1
                if kind == "s":
                    out += self.cstr(a)
                elif kind == "d":
                    out += str(a - (1 << 32) if a & 0x80000000 else a)
                elif kind == "08x":
                    out += "%08x" % a
                else:
                    out += "%x" % a
            else:
                out += tok
        return out

    def count_args(self, text):
        return len(re.findall(r"%(?!%)", text.replace("%%", "")))

    def handle(self, name, a):
        """What a call out does in this scenario: record it, answer it. Returns (v0, v1)."""
        rng = self.rng
        log = self.log
        if name == "serial_tx_raw":
            log.append((name, a[0] & 0xFF))
        elif name == "printf":
            text = self.cstr(a[0])
            n = self.count_args(text)
            log.append((name, text) + tuple(self.norm(x) for x in a[1:1 + min(n, 3)]))
        elif name == "sprintf":
            text = self.cstr(a[1])
            n = self.count_args(text)
            args = a[2:2 + n] if n <= 2 else (a[2:4] + self.stack_args(n - 2))
            res = self.fmt(text, args)
            self.mu.mem_write(ph(a[0]), res.encode("latin-1") + b"\0")
            log.append((name, text) + tuple(self.norm(x) for x in args))
        elif name == "puts_raw_console":
            log.append((name, self.cstr(a[0])))
        elif name == "panic":
            log.append((name, self.cstr(a[0])))
        elif name == "assert_fail":
            log.append((name, self.cstr(a[0]), self.cstr(a[1]), a[2]))
        elif name in ("blink_a", "blink_b"):
            log.append((name,))
        elif name == "io_sync":
            log.append((name,))
        elif name == "delay_us":
            log.append((name, a[0]))
        elif name == "power_off":
            log.append((name, a[0]))
        elif name == "read64":
            hi, lo = rng.getrandbits(32), rng.getrandbits(32)
            log.append((name, a[0], hi, lo))
            return hi, lo
        elif name == "write64":
            log.append((name, a[0], a[1], a[2]))
        elif name == "get_eaddr":
            data = bytes(rng.getrandbits(8) for _ in range(6))
            self.mu.mem_write(ph(a[0]), data)
            log.append((name, self.norm(a[0]), data.hex()))
        elif name == "measure_count_rate":
            ticks, count = self.clock
            self.w32(a[0], ticks)
            log.append((name, self.norm(a[0])))
            return count, 0
        elif name == "read_prid":
            v = (rng.choice(FAMILIES) << 8) | rng.randrange(256)
            log.append((name,))
            return v, 0
        elif name == "create_initial_free_memory":
            log.append((name,))
        elif name == "memory_size_bytes":
            v = rng.choice([0, 0x2000000, 0x6000000, 0x8000000, 0x10000000, 0x14000000, 0x20000000, 0x7FFFF000,
                            0x1FFF, 0x30000000, 0x80000000, 0xFFFFFFFF])
            log.append((name,))
            return v, 0
        elif name in ("add_free_descriptor", "split_descriptor_type"):
            log.append((name, a[0], a[1], a[2]))
        elif name == "add_child":
            tmpl = [self.r32(a[1] + 4 * i) for i in range(9)]
            tmpl[8] = self.cstr(tmpl[8]) if tmpl[8] else 0
            parent = ("node", (a[0] - POOL) // POOL_NODE) if POOL <= a[0] < POOL + POOL_NODE * POOL_NODES else a[0]
            log.append((name, parent, tuple(tmpl)))
            if rng.random() < 0.15:
                return 0, 0
            node = self.pool_node()
            self.mu.mem_write(ph(node), struct.pack(">9I", *[self.r32(a[1] + 4 * i) for i in range(9)]))     # AddChild copies the template
            return node, 0
        elif name == "next_segment_header":
            cur = a[1]
            area = "AREA" if a[0] == self.area else a[0]
            log.append((name, area, cur))
            if cur == 0:
                return (self.segs[0] if self.segs else 0), 0
            if cur in self.segs:
                i = self.segs.index(cur) + 1
                return (self.segs[i] if i < len(self.segs) else 0), 0
            return 0, 0
        elif name == "strcmp":
            s1, s2 = self.cstr(a[0], 400).encode("latin-1"), self.cstr(a[1], 400).encode("latin-1")
            log.append((name, s1[:24], s2[:24]))
            for x, y in zip(s1 + b"\0", s2 + b"\0"):
                if x != y:
                    return (x - y) & 0xFFFFFFFF, 0
            return 0, 0
        elif name == "hex_digit_char":                                     # pure: stock calls it, the rebuild inlines it
            n = a[0]
            return ((n + 48) if (n & 0xFFFF) < 10 else (n + 87)) & 0xFF, 0
        elif name == "min_signed":
            x = a[0] - (1 << 32) if a[0] & 0x80000000 else a[0]
            y = a[1] - (1 << 32) if a[1] & 0x80000000 else a[1]
            return min(x, y) & 0xFFFFFFFF, 0
        elif name == "noop_hook":
            pass
        return 0, 0

    def stack_args(self, n):
        sp = self.reg(29)
        return [self.r32(sp + 0x10 + 4 * i) for i in range(n)]

    def run(self, entry, args, has_ret, loops=False, mode=""):
        self.loops = loops
        self.log = []
        self.nodes = 0
        sp0 = STACK - 0x400
        for i, a in enumerate(args[:4]):
            self.setreg(4 + i, a)
        self.setreg(29, sp0)
        self.setreg(31, SENT)
        self.mu.mem_write(ph(SENT), bytes(8))
        pc = entry
        self.skip = entry if entry in self.hooks else None
        calls = 0
        while True:
            self.hit = None
            try:
                self.mu.emu_start(se(pc), se(SENT + 4), count=BUDGET)      # past the return, so a delay slot runs
            except UcError as e:
                if mode == "zero_ticks" and "EXCEPTION" in str(e):      # the divide traps (`break`) and the routine stops
                    return ("stopped",)
                return ("fault", str(e)[:30])
            if self.hit is None:
                break
            name = self.hooks[self.hit]
            v0, v1 = self.handle(name, [self.reg(4), self.reg(5), self.reg(6), self.reg(7)])
            calls += 1
            if name in TERMINAL:
                return ("terminal", name)
            if calls >= CALL_CAP and self.loops:
                return ("cap",)
            if calls >= 3000:
                return ("budget",)
            pc = self.reg(31)
            self.setreg(2, v0)
            self.setreg(3, v1)
        pcnow = self.mu.reg_read(UC_MIPS_REG_PC) & 0xFFFFFFFF
        if pcnow != SENT + 4:
            if mode == "zero_ticks" and self.unreached and self.r32(self.unreached):     # the rebuild stops where stock traps
                return ("stopped",)
            return ("budget",)
        v0 = self.reg(2)
        if has_ret == "byte":
            v0 &= 0xFF
        elif has_ret == "str":
            v0 = self.cstr(v0)
        return ("done", v0) if has_ret else ("done",)


def prepare(w, rng, name, kind, ours_sym, mode=""):
    """Lay out the machine for one scenario, then return the argument list."""
    w.mu.mem_write(ph(0x81000000), w.image)
    w.mu.mem_write(ph(0x81060000), bytes(0x81080000 - 0x81060000))
    w.mu.mem_write(ph(STACK - 0x2000), bytes(0x2000))
    w.mu.mem_write(ph(POOL), bytes(0x2000))
    w.mu.mem_write(ph(BUF), bytes(0x1000))
    w.mu.mem_write(ph(SEGS), bytes(0x10000))
    w.rng = random.Random(rng.getrandbits(32))
    st = w.statics
    for n in ("first_start", "isa_ready"):
        v = rng.choice([0, 1])
        w.w32(st[n], v)
        w.w8(st[n], v)
    for n in ("icache_size", "dcache_size", "scache_size", "scache_copy"):
        w.w32(st[n], rng.choice([0, 0x4000, 0x8000, 0x10000, 0x100000, 0x200000, 0x400000, 0x1000, 0x3000]))
    for n in ("icache_line", "dcache_line", "scache_line"):
        w.w32(st[n], rng.choice([0, 1, 2, 16, 32, 64, 128, 3, 100, 0x2000000]))
    w.w32(st["memory_size"], 0xDEADBEEF)
    w.flash, w.flash_left, w.flash_wait = {}, 0, (rng.choice([1, 2, 3, 7]) if mode == "busy_flash" else 0)
    # CRIME bank registers: bank 0 first, the rest the same as it, or not, with either size bit.
    bank0 = (rng.getrandbits(32), rng.choice([0x00, 0x100, 0x1FF, 0x2A]) | (rng.getrandbits(32) & ~0x1FF))
    w.banks = {}
    for b in range(8):
        words = bank0 if b == 0 or rng.random() < 0.4 else (
            rng.choice([bank0[0], rng.getrandbits(32)]), rng.choice([0x00, 0x100, bank0[1], rng.getrandbits(32)]))
        w.banks[0x208 + 8 * b], w.banks[0x20C + 8 * b] = words
    # The clock measurement.
    if rng.random() < 0.5:
        target = rng.choice(TABLE_RATES) + rng.choice([0, 0, 1, -1, 1000, -1000, 400000, 3999000, 3999744, 3999745, 4000500])
    else:
        target = rng.choice([0, 1, 3_000_000, 70_000_000, 233_000_000, 280_000_000, 0x7FFFFFFF, rng.randrange(1 << 28)])
    ticks = rng.choice([1, 2, 7, 100, 23496, 23500, 1000])
    w.clock = (ticks, (max(target, 0) // max(1, 66666500 // ticks)) & 0xFFFFFFFF)
    if mode == "zero_ticks":
        w.clock = (0, w.clock[1])
    # The flash's segment list.
    w.segs = []
    version_at = None
    for i in range(rng.choice([0, 1, 2, 3, 4])):
        base = SEGS + SEG_STEP * i
        text = rng.choice(SEGMENT_NAMES)
        w.mu.mem_write(ph(base + 0x14), text.encode() + b"\0")
        bare = text == "version" and rng.random() < 0.15       # no marker: the search runs out at its assertion
        if not bare and (text == "version" or rng.random() < 0.2):
            at = rng.choice([0, 1, 5, 0x40, 0x200, 0x3F7, 0x3F8, 0x3F9, 0x3FF])
            w.mu.mem_write(ph(base + 0x40 + at), b"VSEGOK\0")
            if at + 8 <= 0x3F9:
                w.mu.mem_write(ph(base + 0x40 + at + 8), b"payload\0")
        w.segs.append(base)
    # Values the routines read or write through pointers.
    for i in range(0x40):
        w.w8(BUF + 0x400 + i, rng.getrandbits(8))
    node = POOL + 0x1000
    w.mu.mem_write(ph(node), bytes(POOL_NODE))
    out = []
    for c in kind:
        out.append({
            "c": rng.choice([0, 0x41, 0xFF, 0x141, 0x1FF, 0x7A]),
            "s": BUF + 0x400,
            "b": BUF + 0x100,
            "h": rng.choice([-3, 0, 5, 9, 10, 11, 15, 16, 30]) & 0xFFFF,
            "w": rng.choice([0, 1, 2]),
            "d": BUF + 0x200,
            "o": rng.choice([0, 1, 5]),
            "m": rng.choice([0, 0x10, 0x20, 0x30, 0xFF, 0x1234]),
            "e": rng.choice([0, 1, 3]),
            "n": node,
            "t": node,
            "p": POOL + 0x1100,
            "x": BUF + 0x440,
            "y": BUF + 0x480,
            "l": rng.choice([0, 1, 840, 0xFFFFF]),
            "v": rng.choice([-5, 0, 1, 2, 3, 4, 5, 16, 17, 31, 32, 33, 1000, 0x7FFFFFFF, 0x80000000, 0x1000, 4096, 0x3FFF]) & 0xFFFFFFFF,
        }[c])
    for c in kind:
        pass
    if kind == "dws":                                  # the flash writer: destination, word, page counter
        out = [BUF + 0x300 + rng.randrange(4), rng.getrandbits(32), BUF + 0x2F0]
        w.w32(BUF + 0x2F0, rng.choice([0, 1, 0xFC, 0xFD, 0xFE, 0xFF, 0xF0, 0x100, 0x7FFFFFFF]))
        if mode == "busy_flash":
            out[0] = FLASH_VA + rng.randrange(4)
            w.w32(BUF + 0x2F0, rng.choice([0xFC, 0xFD, 0xFE, 0xFF]))
    if kind == "ec":                                   # the CRC step: the bit and the register's address
        out = [rng.choice([0, 1, 2, 3]), BUF + 0x2E0]
        w.w8(BUF + 0x2E0, rng.getrandbits(8))
    if kind == "t":                                    # a cache node: its type
        w.w32(node + 4, rng.choice([3, 4, 7, 3, 4, 7, 8, 0, 9]))
    if kind == "xyl":
        w.mu.mem_write(ph(BUF + 0x440), b"expr text\0")
        w.mu.mem_write(ph(BUF + 0x480), b"file.c\0")
    if name == "fn_022c64":
        w.mu.mem_write(ph(BUF + 0x400), b"component\0")
    return out


def snapshot(w, name, args):
    """Memory the routines own, as the two builds can be compared."""
    parts = [w.rd(BUF + 0x100, 0x40), w.rd(BUF + 0x200, 0x40), w.rd(BUF + 0x2E0, 0x30), w.rd(BUF + 0x300, 0x10)]
    pool = bytearray(w.rd(POOL, POOL_NODE * POOL_NODES))
    for k in range(POOL_NODES):
        v = struct.unpack(">I", pool[k * POOL_NODE + 0x20:k * POOL_NODE + 0x24])[0]
        if v:
            text = w.cstr(v, 40).encode("latin-1") if IMAGE[0] <= v < IMAGE[1] else b""
            pool[k * POOL_NODE + 0x20:k * POOL_NODE + 0x24] = (b"S" + text)[:4].ljust(4, b"\0")
            parts.append(text)
    parts.append(bytes(pool))
    single = bytearray(w.rd(POOL + 0x1000, POOL_NODE))
    v = struct.unpack(">I", single[0x20:0x24])[0]
    if v:
        text = w.cstr(v, 40).encode("latin-1") if IMAGE[0] <= v < IMAGE[1] else b""
        single[0x20:0x24] = (b"S" + text)[:4].ljust(4, b"\0")
        parts.append(text)
    parts.append(bytes(single))
    parts.append(bytes(1 if any(w.rd(w.statics[n], 4)) else 0 for n in ("first_start", "isa_ready")))
    parts.append(struct.pack(">I", w.r32(w.statics["memory_size"])))
    return b"".join(parts)


def main():
    seeds, only, show, missed = 60, [], False, False
    args = sys.argv[1:]
    while args:
        if args[0] == "--seeds":
            seeds = int(args[1]); args = args[2:]
        elif args[0] == "--only":
            only.append(args[1]); args = args[2:]
        elif args[0] == "--show":
            show = True; args = args[1:]
        elif args[0] == "--missed":
            missed = True; args = args[1:]
        else:
            raise SystemExit("usage: ip32_alt_copy_compare.py [--seeds N] [--only NAME]... [--show] [--missed]")
    stock_img = load_stock("/work/fw418.flat")
    our_img = load_ours("/work/firmware.elf")
    sym = symbols("/work/firmware.nm")

    stock_hooks = {a: n for n, (a, _) in EXTERN.items()}
    stock_hooks.update({a: n for n, a in STOCK_ONLY.items()})
    our_hooks = {}
    for n, (_, suffixes) in EXTERN.items():
        for s in suffixes:
            a = find(sym, s)
            if a is None:
                print("no symbol for", s)
            else:
                our_hooks[a] = n
    stock_statics = {n: a for n, (a, _) in STATICS.items()}
    our_statics = {}
    for n, (_, s) in STATICS.items():
        our_statics[n] = find(sym, s)
        if our_statics[n] is None:
            print("no symbol for", s)
    sw = World(stock_img, stock_hooks, stock_statics, AREA_STOCK, track=True)
    ow = World(our_img, our_hooks, our_statics, find(sym, "flash_segment_find::FLASH_AREA"))
    ow.unreached = find(sym, "UNREACHED_NAME")
    names = [n for n in list(FUNCS) + list(VARIANTS) if not only or n in only]
    bad = total = skipped = 0
    for name in names:
        base, mode = VARIANTS.get(name, (name, ""))
        sentry, osym, kind, has_ret = FUNCS[base]
        oentry = find(sym, "ip32_alt_copy::" + osym)
        if oentry is None:
            print("%-16s no symbol in the rebuilt image (%s)" % (name, osym))
            skipped += 1
            continue
        mism = 0
        for seed in range(seeds):
            results = []
            for world, entry in ((sw, sentry), (ow, oentry)):
                rng = random.Random(seed * 104729 + sum(map(ord, name)))
                a = prepare(world, rng, base, kind, osym, mode)
                status = world.run(entry, a, has_ret, base == "fn_022eb8", mode)
                results.append((status, tuple(world.log), snapshot(world, name, a)))
                world.last_statics = {n: world.rd(x, 4).hex() for n, x in sorted(world.statics.items())}
            total += 1
            if results[0] != results[1]:
                mism += 1
                bad += 1
                if mism <= 2:
                    s, o = results
                    print("%-16s seed %d differs" % (name, seed))
                    if s[0] != o[0]:
                        print("   status stock %r ours %r" % (s[0], o[0]))
                    if s[1] != o[1]:
                        k = next((j for j in range(min(len(s[1]), len(o[1]))) if s[1][j] != o[1][j]), min(len(s[1]), len(o[1])))
                        print("   log differs at %d of %d/%d: stock %r ours %r" % (k, len(s[1]), len(o[1]), s[1][k:k + 2], o[1][k:k + 2]))
                    if s[2] != o[2]:
                        k = next(j for j in range(min(len(s[2]), len(o[2]))) if s[2][j] != o[2][j])
                        print("   memory differs at +%#x: stock %02x ours %02x" % (k, s[2][k], o[2][k]))
                    if show:
                        print("   statics stock", sw.last_statics, "ours", ow.last_statics)
                        print("   stock", s[1][:30])
                        print("   ours ", o[1][:30])
        print("%-16s %d scenarios, %d differ" % (name, seeds, mism))
    print("scenarios %d, differing %d, routines without a symbol %d" % (total, bad, skipped))
    import json
    ends = {}
    try:
        for m in json.load(open("/work/firmware-modules.json"))["modules"]:
            if m["id"] == "ip32-alt-copy":
                ends = {int(f["entry"], 16): int(f["end"], 16) for f in m["functions"]}
    except OSError:
        pass
    print("stock instructions run, per routine (words of the routine reached):")
    for name in names:
        if name in VARIANTS:
            continue
        sentry = FUNCS[name][0]
        end = ends.get(sentry)
        if end:
            n = (end - sentry) // 4
            hit = sum(1 for a in range(sentry, end, 4) if a in sw.blocks)
            print("  %-16s %3d of %3d  %3d%%" % (name, hit, n, 100 * hit // n))
            if missed and hit < n:
                print("    not reached: " + " ".join("%#x" % a for a in range(sentry, end, 4) if a not in sw.blocks))
    sys.exit(1 if bad else 0)


main()
