"""Run SGI's program loader routines under Unicorn against scripted services.

A scenario is a list of text lines (see tests/arcs_loader_stock.txt, which the Rust test replays): memory and
variable setup, scripted answers for the services the routines call, the calls, and then this module
appends what the stock routine did: the return value, every service call and print in order, and the
watched variables and memory. Addresses written as @NAME are firmware statics of the stock image.
"""
import re
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

HEAP = 0x81400000

# Stock statics: name -> (address, size)
BUFFERS = {
    "LOAD_TABLE": (0x81060D40, 0x470),
    "PATH_TABLE": (0x81061200, 0x470),
    "PATH_BUFFER": (0x81061670, 0x100),
    "NO_HEADER": (0x810611B0, 0x50),
}
SCALARS = {
    "OPPOSITE_ENDIAN": 0x81060D20,
    "FIXED_ADDRESS": 0x81060D24,
    "LOAD_STARTED": 0x81060D28,
    "LOAD_LIST": 0x81060D2C,
    "LOAD_NEWEST": 0x81060D30,
    "DEBUG_NODE": 0x81060D34,
    "DEBUG_FILE": 0x81060D38,
    "DEBUG": 0x810720D0,
    "VERBOSE": 0x810720D4,
    "ENV_TABLE": 0x81072430,
}

# Services: name -> (stock entry, argument kinds). i int, s string, p pointer, q a 64-bit pair at the pointer.
SERVICES = {
    "Open": (0x8100E900, "sip"),
    "Read": (0x8100ECC0, "ipip"),
    "Seek": (0x8100F180, "iqi"),
    "Close": (0x8100F0B8, "i"),
    "idle_poll": (0x81016FE0, ""),
    "close_stale_descriptors": (0x8103A818, ""),
    "set_restart_flags": (0x81047F70, "i"),
    "flush_all_caches": (0x81004D18, ""),
    "split_descriptor_type": (0x81016568, "iii"),
    "free_descriptor_range": (0x81016684, "ii"),
    "strtab_init": (0x8103AA80, "p"),
    "strtab_get_entry": (0x8103AC18, "sp"),
    "strtab_delete": (0x8103ACD4, "sp"),
    "strtab_add": (0x8103ADD0, "ssp"),
    "strtab_delete_by_name": (0x8103AEFC, "sip"),
    "free_memory_descriptor": (0x8103F830, ""),
    "fits_free_memory": (0x8103F8B4, "ii"),
    "path_variable_list": (0x8103F350, "s"),
    "split_path_list": (0x8103E0D4, "pp"),
    "range_unusable": (0x81039980, "ii"),
    "default_path_variable": (0x81048D30, ""),
    "run_program": (0x810163A0, "ippii"),
    "prompt_retry": (0x81042870, "iss"),
    "error_text": (0x81046550, "i"),
    "load_elf32": (0x8102D308, "sipp"),
    "load_elf64": (0x810343C4, "sipp"),
    "reloc_load": (0x81022414, "iiipp"),
}
# Memory services every run has, with the formats the Rust model logs.
MEM_SERVICES = {"malloc": 0x8103B1E4, "free": 0x8103B484, "malloc_aligned_dma": 0x8103B734, "free_dma": 0x8103B75C}
PRINTS = {"printf_console": 0x810442DC, "printf_buffered": 0x81044454, "putchar": 0x810439D4}
ROUTINES = {
    "loader_list_init": 0x81014830,
    "load": 0x81014858,
    "load_top": 0x81014928,
    "invoke": 0x8101499C,
    "invoke_private": 0x81014C48,
    "execute": 0x81014C6C,
    "execute_top": 0x81014DB8,
    "note_pages": 0x81014DE0,
    "loadbin": 0x81014E24,
    "load_omagic": 0x810154C4,
    "load_reloc_file": 0x81015818,
    "loadit": 0x8101594C,
    "start_program": 0x81015B08,
    "add_node": 0x81015B64,
    "free_node": 0x81015CC4,
    "cannot_load": 0x81015E2C,
}
# Routines that return nothing the Rust code reports.
VOID = {"loader_list_init", "cannot_load"}


def num(s):
    return int(s, 0) & 0xFFFFFFFF


class Scenario:
    def __init__(self):
        self.vars = {}
        self.rets = {}
        self.file = b""
        self.pos = 0
        self.paths = []
        self.env = {}
        self.watch_mem = []
        self.watch_vars = []
        self.malloc_fail = None
        self.allocs = 0
        self.heap = HEAP
        self.log = []


def resolve(tok):
    """@NAME or @NAME+off or a number to a stock address."""
    if tok.startswith("@"):
        name, _, off = tok[1:].partition("+")
        if name in BUFFERS:
            base = BUFFERS[name][0]
        elif name in SCALARS:
            base = SCALARS[name]
        else:
            raise KeyError(name)
        return base + (num(off) if off else 0)
    return num(tok)


def static_symbol(addr):
    for name, (base, size) in BUFFERS.items():
        if base <= addr < base + size:
            return "@%s+%x" % (name, addr - base)
    return None


def symbolize(addr):
    sym = static_symbol(addr)
    if sym:
        return sym
    if 0x807F0000 <= addr < 0x80800100:
        return "$stack"
    return "%#x" % addr


def symbolize_words(addr):
    sym = static_symbol(addr)
    if sym:
        return sym
    return "$stack" if 0x807F0000 <= addr < 0x80800100 else None


def dump(data):
    """Hex of the bytes, a word that points at a static buffer as <@NAME+off>."""
    out = []
    for i in range(0, len(data), 4):
        chunk = data[i:i + 4]
        sym = symbolize_words(struct.unpack(">I", chunk)[0]) if len(chunk) == 4 else None
        out.append("<%s>" % sym if sym else chunk.hex())
    return "".join(out)


class World:
    def __init__(self, image):
        self.fw = Fw(0x81000000, image)
        self.sc = Scenario()
        mu = self.fw.mu
        for name, (addr, kinds) in SERVICES.items():
            self.hook(addr, lambda uc, n=name, k=kinds: self.service(n, k))
        for name, addr in MEM_SERVICES.items():
            self.hook(addr, lambda uc, n=name: self.memory(n))
        for name, addr in PRINTS.items():
            self.hook(addr, lambda uc, n=name: self.printing(n))
        self.hook(0x81040850, lambda uc: self.setv0(self.sc.env.get(self.cstr(self.reg(4)), 0)))

    def hook(self, addr, fn):
        a = addr | 0xFFFFFFFF00000000

        def cb(uc, address, size, user):
            fn(uc)
            ra = uc.reg_read(mc.UC_MIPS_REG_31) & 0xFFFFFFFF
            uc.reg_write(mc.UC_MIPS_REG_PC, se(ra))

        self.fw.mu.hook_add(UC_HOOK_CODE, cb, begin=a, end=a)

    # -- memory
    def r32(self, a):
        return struct.unpack(">I", bytes(self.fw.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]

    def rb(self, a, n):
        return bytes(self.fw.mu.mem_read(a & 0x1FFFFFFF, n))

    def w32(self, a, v):
        self.fw.w32(a, v)

    def cstr(self, a):
        return self.fw.cstr(a)

    def reg(self, i):
        return self.fw.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % i)) & 0xFFFFFFFF

    def setv0(self, v):
        self.fw.mu.reg_write(mc.UC_MIPS_REG_2, se(v & 0xFFFFFFFF))

    def stack_arg(self, n):
        return self.r32(self.reg(29) + 0x10 + 4 * (n - 4))

    def arg(self, n):
        return self.reg(4 + n) if n < 4 else self.stack_arg(n)

    # -- services
    def ret(self, name, default=0):
        seq = self.sc.rets.get(name)
        if not seq:
            return default
        return seq.pop(0) if len(seq) > 1 else seq[0]

    def fmt(self, kind, v):
        if kind == "i":
            return "%#x" % v
        if kind == "s":
            return '"%s"' % self.cstr(v).hex() if v else "null"
        if kind == "p":
            return symbolize(v)
        if kind == "q":
            return "%#x:%#x" % (self.r32(v), self.r32(v + 4))
        raise ValueError(kind)

    def service(self, name, kinds):
        sc = self.sc
        args = [self.arg(i) for i in range(len(kinds))]
        shown = " ".join(self.fmt(k, a) for k, a in zip(kinds, args))
        sc.log.append(("%s %s" % (name, shown)).rstrip())
        rc = self.ret(name)
        if name == "Open":
            if rc == 0:
                self.w32(args[2], sc.vars.get("FD", 3))
        elif name == "Read":
            if rc == 0:
                k = max(0, min(args[2], len(sc.file) - sc.pos))
                self.fw.wb(args[1], sc.file[sc.pos : sc.pos + k])
                sc.pos += k
                self.w32(args[3], k)
            else:
                self.w32(args[3], 0)
        elif name == "Seek":
            if rc == 0:
                sc.pos = self.r32(args[1] + 4)
        elif name == "split_path_list":
            for i, p in enumerate(sc.paths):
                self.w32(args[1] + 4 * i, p)
        elif name == "strtab_init":
            self.w32(args[0] + 0x46C, 0)
        elif name in ("strtab_delete", "strtab_add"):
            if rc == 0:
                self.w32(args[-1] + 0x46C, self.r32(args[-1] + 0x46C) + 1)
        self.setv0(rc)

    def memory(self, name):
        sc = self.sc
        if name in ("malloc", "malloc_aligned_dma"):
            n = self.reg(4)
            sc.allocs += 1
            if sc.malloc_fail is not None and sc.allocs > sc.malloc_fail:
                a = 0
            else:
                a = sc.heap
                sc.heap += (n + 7) & ~7
            sc.log.append("malloc %#x -> %#x" % (n, a))
            self.setv0(a)
        elif name == "free":
            sc.log.append("free %#x" % self.reg(4))
        else:
            sc.log.append("free_dma %#x" % self.reg(4))

    def format(self, fmt, args):
        out = b""
        i = 0
        args = list(args)
        while i < len(fmt):
            c = fmt[i : i + 1]
            if c != b"%":
                out += c
                i += 1
                continue
            i += 1
            plus = fmt[i : i + 1] == b"+"
            if plus:
                i += 1
            conv = fmt[i : i + 1]
            v = args.pop(0)
            if conv == b"d":
                sv = v - (1 << 32) if v & 0x80000000 else v
                out += (b"+" if plus and sv >= 0 else b"") + str(sv).encode()
            elif conv == b"x":
                out += b"%x" % v
            else:
                out += self.cstr(v)
            i += 1
        return out

    def printing(self, name):
        sc = self.sc
        if name == "putchar":
            text = bytes([self.reg(4) & 0xFF])
        elif name == "printf_console":
            fmt = self.cstr(self.reg(4))
            n = fmt.count(b"%")
            text = self.format(fmt, [self.arg(1 + i) for i in range(n)])
        else:
            fmt = self.cstr(self.reg(4))
            ap = self.reg(5)
            n = fmt.count(b"%")
            text = self.format(fmt, [self.r32(ap + 4 * i) for i in range(n)])
        sc.log.append("printf " + text.hex())

    # -- running
    def call(self, name, args):
        sc = self.sc
        sc.log = []
        addr = ROUTINES[name]
        fw = self.fw
        # a5th argument on the stack
        for i, a in enumerate(args[4:]):
            fw.w32(STACK - 0x100 + 0x10 + 4 * i, a)
        fw.call(addr, args[:4])
        return fw.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF

    def get_scalar(self, name):
        return self.r32(SCALARS[name])

    def set_scalar(self, name, v):
        if name == "FD":
            self.sc.vars["FD"] = v
        else:
            self.w32(SCALARS[name], v)


def run_scenario(image, lines):
    """Execute the scenario's lines on a fresh machine; the lines to append to the fixture."""
    w = World(image)
    sc = w.sc
    out = []
    for line in lines:
        out.append(line)
        f = line.split()
        if not f or f[0].startswith("#"):
            continue
        op = f[0]
        if op == "VAR":
            w.set_scalar(f[1], resolve(f[2]))
        elif op == "W32":
            w.w32(resolve(f[1]), resolve(f[2]))
        elif op == "WB":
            w.fw.wb(resolve(f[1]), bytes.fromhex(f[2]))
        elif op == "SVC":
            sc.rets[f[1]] = [resolve(x) for x in f[2].split(",")]
        elif op == "FILE":
            sc.file = bytes.fromhex(f[1])
            sc.pos = 0
        elif op == "PATHS":
            sc.paths = [resolve(x) for x in f[1:]]
        elif op == "ENV":
            sc.env[f[1].encode()] = resolve(f[2])
        elif op == "MALLOCFAIL":
            sc.malloc_fail = int(f[1])
        elif op == "WATCHMEM":
            sc.watch_mem.append((f[1], resolve(f[1]), int(f[2], 0)))
        elif op == "WATCHVAR":
            sc.watch_vars.extend(f[1:])
        elif op == "CALL":
            args = [resolve(x) for x in f[2:]]
            try:
                rv = w.call(f[1], args)
            except Exception as e:  # noqa
                raise RuntimeError("%s %s: %s pc=%#x" % (f[1], f[2:], e, w.reg(0)))
            out.append("RET -" if f[1] in VOID else "RET %#x" % rv)
            for l in sc.log:
                out.append("LOG " + l)
            if sc.watch_vars:
                out.append("VARS " + " ".join("%s=%#x" % (n, w.get_scalar(n)) for n in sc.watch_vars))
            for tok, a, n in sc.watch_mem:
                out.append("MEM %s %s" % (tok, dump(w.rb(a, n))))
        else:
            raise ValueError(line)
    return out
