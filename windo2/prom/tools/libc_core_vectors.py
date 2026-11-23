#!/usr/bin/env python3
"""Records stock calls of the libc-core routines of the 4.18 firmware as test vectors.

    python3 libc_core_vectors.py FLAT_IMAGE MODULE OUT.vec [big]

FLAT_IMAGE is the firmware segment laid out at its run-time addresses (0x81000000).
MODULE is string_mem, strtol, libgcc, strtab or heap. Needs unicorn, which
sgi-retools' toolchain container has:  tools/re-run --workspace DIR python3 THIS ...
`big` records tens of thousands of calls instead of a few hundred.

Each stock routine runs under Unicorn on the image; a call's return words, console
messages (printf is a no-op that is logged), stores outside the call stack in order, and
the memory regions it names are written one call per line:

  reset
  poke ADDR HEX
  call NAME ARG... | ret V0[ V1] | msgs HEX,HEX | st W:ADDR:VAL ... | mem ADDR:HEX ...

All numbers are hex without 0x. The Rust tests in the firmware crate replay a file against
the rebuilt routines (`ram::imp::run_vectors`).
"""
import random
import struct
import sys

from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_MIPS64, Uc, UcError
import unicorn.mips_const as mc

import struct


IMG = b''
RAMSZ = 64 << 20
LOAD_PHYS = 0x1000000
SEXT = 0xFFFFFFFF00000000
STORE_OPS = {0x28: 1, 0x29: 2, 0x2B: 4, 0x2A: 4, 0x2E: 4, 0x3F: 8}
RA = 0xFFFFFFFF81800000          # sentinel return address (phys 0x1800000)
SP = 0xFFFFFFFF813F0000
NAMES = "zero at v0 v1 a0 a1 a2 a3 t0 t1 t2 t3 t4 t5 t6 t7 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp s8 ra".split()
R = {n: getattr(mc, "UC_MIPS_REG_%d" % i) for i, n in enumerate(NAMES)}


def sx(v):
    v &= 0xFFFFFFFF
    return v | SEXT if v & 0x80000000 else v


class Stock:
    def __init__(self, fp=False, cpu=None):
        self.mu = mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        if cpu is not None:
            mu.ctl_set_cpu_model(cpu)
        mu.mem_map(0, RAMSZ)
        mu.mem_write(LOAD_PHYS, IMG)
        # a jr $31 landing pad: "jr ra; nop" is not needed, we stop at RA
        self.stores = []
        self.watch = set()
        self.hits = []
        self.pcs = 0
        self.max_insns = 20_000_000
        mu.hook_add(UC_HOOK_CODE, self._c)
        if fp:
            # CU1 | KX | FR
            mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x30000000)
        self.log = False

    def _w(self, uc, access, addr, size, value, user):
        value &= (1 << (8 * size)) - 1
        self.stores.append((size, addr & 0xFFFFFFFF, value))

    def _c(self, uc, addr, size, user):
        self.pcs += 1
        a32 = addr & 0xFFFFFFFF
        if a32 == (RA & 0xFFFFFFFF) or self.pcs > self.max_insns:
            uc.emu_stop()
            return
        if a32 in self.watch:
            self.hits.append((a32, [uc.reg_read(R[n]) & 0xFFFFFFFF for n in ('a0', 'a1', 'a2', 'a3')]))
        insn = struct.unpack('>I', uc.mem_read(a32 & 0x1FFFFFFF, 4))[0]
        op = insn >> 26
        if op in STORE_OPS:
            base, rt, off = (insn >> 21) & 31, (insn >> 16) & 31, insn & 0xFFFF
            off = off - 0x10000 if off & 0x8000 else off
            ea = (uc.reg_read(R[NAMES[base]]) + off) & 0xFFFFFFFF
            w = STORE_OPS[op]
            val = uc.reg_read(R[NAMES[rt]]) & ((1 << (8 * w)) - 1) if op not in (0x2A, 0x2E) else uc.reg_read(R[NAMES[rt]]) & 0xFFFFFFFF
            self.stores.append((w, ea, val, a32, op))

    def w32(self, addr, v):
        self.mu.mem_write(addr & 0x1FFFFFFF, struct.pack('>I', v & 0xFFFFFFFF))

    def r32(self, addr):
        return struct.unpack('>I', self.mu.mem_read(addr & 0x1FFFFFFF, 4))[0]

    def wb(self, addr, data):
        self.mu.mem_write(addr & 0x1FFFFFFF, bytes(data))

    def rb(self, addr, n):
        return bytes(self.mu.mem_read(addr & 0x1FFFFFFF, n))

    def cstr(self, addr):
        out = b''
        while True:
            c = self.rb(addr + len(out), 1)
            if c == b'\0':
                return out
            out += c

    def call(self, entry, args=(), stack_args=(), keep_stores=False):
        """o32 call: returns (v0, v1) as 32-bit values (sign-extended registers are cut)."""
        mu = self.mu
        sp = SP
        for i, a in enumerate(args[:4]):
            mu.reg_write(R[NAMES[4 + i]], sx(a))
        # outgoing argument area: 16 bytes of a0-a3 home, then stack args
        for i, a in enumerate(stack_args):
            self.w32(sp + 16 + 4 * i, a)
        mu.reg_write(R['sp'], sp)
        mu.reg_write(R['ra'], RA)
        self.stores = []
        self.hits = []
        self.pcs = 0
        try:
            mu.emu_start(sx(entry), 0, count=self.max_insns)
        except UcError as e:
            self.err = str(e)
            raise
        return (mu.reg_read(R['v0']) & 0xFFFFFFFF, mu.reg_read(R['v1']) & 0xFFFFFFFF)

    def call64(self, entry, args=(), stack_args=()):
        v0, v1 = self.call(entry, args, stack_args)
        return (v0 << 32) | v1

    def reg(self, n):
        return self.mu.reg_read(R[n])

    def nonstack(self, skip_pcs=()):
        """Stores that are not to the call stack, nor made by code in a skip range (lo, hi)."""
        lo, hi = 0x813F0000 - 0x4000, 0x813F0000 + 0x100
        return [s for s in self.stores if not (lo <= s[1] < hi) and not any(a <= s[3] < b for a, b in skip_pcs)]


PRINTF = 0x810442DC
MEMFN = [(0x81040AE0, 0x81040DC4)]      # stores made by the copy and clear are checked through `mem`
STACK_LO, STACK_HI = 0x813F0000 - 0x4000, 0x813F0000 + 0x100


class Scenario:
    def __init__(self, out):
        self.out = out
        self.fresh()

    def fresh(self, fp=False):
        self.s = Stock(fp=fp)
        self.s.wb(PRINTF, bytes.fromhex('03e0000800000000'))
        self.s.watch = {PRINTF}
        self.out.write('reset\n')
    def poke(self, addr, data):
        self.s.wb(addr, data)
        self.out.write('poke %x %s\n' % (addr, bytes(data).hex()))

    def word(self, addr, v):
        self.poke(addr, v.to_bytes(4, 'big'))

    def call(self, name, entry, args, mem=(), skip=(), ret64=False, void=False, nostores=False):
        s = self.s
        args = [a & 0xFFFFFFFF for a in args]
        a4 = [a & 0xFFFFFFFF for a in args[:4]]
        st = [a & 0xFFFFFFFF for a in args[4:]]
        v0, v1 = s.call(entry, a4, st)
        sts = [x for x in s.stores if not (STACK_LO <= x[1] < STACK_HI) and not any(a <= x[3] < b for a, b in skip)]
        for x in sts:
            assert nostores or x[4] in (0x28, 0x2B), (name, x)
        msgs = []
        for pc, regs in s.hits:
            msgs.append(s.cstr(regs[0]).hex())
        line = 'call %s %s | ret %s%s | msgs %s | st %s | mem %s' % (
            name, ' '.join('%x' % a for a in args), '-' if void else '%x' % v0, (' %x' % v1) if ret64 and not void else '', ','.join(msgs),
            '' if nostores else ' '.join('%x:%x:%x' % (x[0], x[1], x[2]) for x in sts),
            ' '.join('%x:%s' % (a, s.rb(a, n).hex()) for a, n in mem))
        self.out.write(line + '\n')
        return v0, v1


A = {
    'to_upper_via_table': 0x81045FE0, 'strcasecmp': 0x81046014, 'strncasecmp': 0x810460C0, 'strcat': 0x81046BE0,
    'strcmp': 0x81046C34, 'strcpy': 0x81046C90, 'strlen_046cc4': 0x81046CC4, 'strdup': 0x81046CF4,
    'unlisted_code_046d3c': 0x81046D3C, 'strncmp': 0x810472D0, 'strncpy': 0x8104735C,
    'libc_string_mem_fn_0473d4': 0x810473D4, 'strchr': 0x81047454, 'libc_string_mem_fn_04747c': 0x8104747C,
    'memcpy_words': 0x81040DC4,
    'digit_value': 0x8103E720, 'strtoul_base': 0x8103E778, 'libc_strtol_fn_03e948': 0x8103E948,
    'strtoull_base': 0x8103E968, 'atoi_hex_or_dec': 0x8103EC00, 'libc_strtol_fn_03ec24': 0x8103EC24,
    'libc_strtol_fn_03ecbc': 0x8103ECBC, 'libc_strtol_fn_03ed54': 0x8103ED54, 'add_64': 0x8103E620,
    'add_32_to_64': 0x8103E6BC, 'libc_strtol_fn_03e6f0': 0x8103E6F0, 'make_64_from_32': 0x8103E70C,
    'libc_strtol_fn_03e608': 0x8103E608, 'libc_strtol_fn_03e610': 0x8103E610,
    'count_leading_zeros_64': 0x81041AE0, 'divmod_64_shift_subtract': 0x81041B44, 'divide_64_signed': 0x81041CC0,
    'remainder_64_signed': 0x81041E70, 'divide_64_unsigned': 0x81041F94, 'remainder_64_unsigned': 0x81042138,
    'divide_64_unsigned_wrapper': 0x8104225C, 'shift_left_64': 0x81045E00, 'shift_right_64': 0x81045E94,
    'divide_64': 0x81045F28, 'mul_64': 0x81048160, 'divmod_64_unsigned_core': 0x810481A0,
    'divmod_64_fp_helper': 0x810482B0,
    'strtab_init': 0x8103AA80, 'strtab_set': 0x8103AA94, 'string_table_fn_03aaec': 0x8103AAEC,
    'strtab_find': 0x8103AB0C, 'strtab_get_entry': 0x8103AC18, 'strtab_delete': 0x8103ACD4,
    'strtab_add': 0x8103ADD0, 'strtab_delete_by_name': 0x8103AEFC, 'unlisted_code_03afe4': 0x8103AFE4,
    'strtab_rebuild_compact': 0x8103B034, 'strtab_from_list': 0x8103B0E4,
    'heap_init': 0x8103B150, 'malloc': 0x8103B1E4, 'heap_bump_alloc': 0x8103B434, 'free': 0x8103B484,
    'realloc': 0x8103B504, 'malloc_heap_fn_03b5d0': 0x8103B5D0, 'calloc': 0x8103B5F0, 'memalign': 0x8103B63C,
    'free_alias_a': 0x8103B714, 'malloc_aligned_dma': 0x8103B734, 'free_alias_b': 0x8103B75C,
}

BUF = 0x81500000


def rstr(alpha, maxlen):
    return bytes(rnd.choice(alpha) for _ in range(rnd.randint(0, maxlen)))


def put(addr, data):
    sc.poke(addr, data + b'\0')


def string_mem():
    alpha = b'abcABC xyzXYZ-0123_=' + bytes([0xc4, 0xe4, 0x7f])
    for c in range(-1, 256):
        if big or c % 7 == 0 or c in (-1, 0x41, 0x5a, 0x61, 0xc0, 0xff):
            sc.call('to_upper_via_table', A['to_upper_via_table'], [c & 0xFFFFFFFF])
    for _ in range(N):
        a, b = rstr(alpha, 8), rstr(alpha, 8)
        if rnd.random() < 0.4:
            b = a.swapcase() if rnd.random() < 0.5 else a + rstr(alpha, 2)
        put(BUF, a)
        put(BUF + 0x100, b)
        sc.call('strcasecmp', A['strcasecmp'], [BUF, BUF + 0x100])
        sc.call('strcmp', A['strcmp'], [BUF, BUF + 0x100])
        n = rnd.randint(-1, 10)
        sc.call('strncasecmp', A['strncasecmp'], [BUF, BUF + 0x100, n])
        sc.call('strncmp', A['strncmp'], [BUF, BUF + 0x100, n])
        sc.call('strlen_046cc4', A['strlen_046cc4'], [BUF])
        c = rnd.choice(list(alpha) + [0, 0x1ff, 0xffffffff])
        sc.call('strchr', A['strchr'], [BUF, c])
        sc.call('libc_string_mem_fn_04747c', A['libc_string_mem_fn_04747c'], [BUF, c])
        sc.call('unlisted_code_046d3c', A['unlisted_code_046d3c'], [BUF, BUF + 0x100])
        # copies into a dirty buffer
        dirty = bytes(rnd.randrange(1, 255) for _ in range(40))
        sc.poke(BUF + 0x200, dirty)
        sc.call('strcpy', A['strcpy'], [BUF + 0x200 + rnd.randint(0, 3), BUF], mem=[(BUF + 0x200, 40)])
        sc.poke(BUF + 0x200, dirty)
        put(BUF + 0x200, rstr(alpha, 6))
        sc.call('strcat', A['strcat'], [BUF + 0x200, BUF], mem=[(BUF + 0x200, 40)])
        sc.poke(BUF + 0x200, dirty)
        sc.call('strncpy', A['strncpy'], [BUF + 0x200, BUF, rnd.randint(-1, 12)], mem=[(BUF + 0x200, 40)])
        sc.poke(BUF + 0x200, dirty)
        put(BUF + 0x200, rstr(alpha, 6))
        sc.call('libc_string_mem_fn_0473d4', A['libc_string_mem_fn_0473d4'], [BUF + 0x200, BUF, rnd.randint(-1, 9)], mem=[(BUF + 0x200, 40)])
    # six-byte compares (the way the callers use it), aligned and not
    for _ in range(N):
        base = BUF + 0x300 + 4 * rnd.randint(0, 8)
        a = bytes(rnd.randrange(4) for _ in range(8))
        b = a if rnd.random() < 0.5 else bytes(rnd.randrange(4) for _ in range(8))
        sc.poke(base, a)
        sc.poke(base + 0x40, b)
        sc.call('memcpy_words', A['memcpy_words'], [base, base + 0x40, rnd.choice([0, 1, 4, 6, 8, 17, 30])])
    # strdup through the heap
    for _ in range(max(3, N // 20)):
        put(BUF, rstr(alpha, 12))
        sc.call('strdup', A['strdup'], [BUF], mem=[(0x81072120, 16)])


def strtol():
    for c in range(256):
        sc.call('digit_value', A['digit_value'], [c])
    digs = b'0123456789abcdefABCDEFxXbB-+ \tgzG.'
    for i in range(N):
        s = rstr(digs, 12)
        if rnd.random() < 0.5:
            s = rnd.choice([b'', b' ', b'-', b'0x', b'0b', b'0', b'-0x', b'  -']) + s
        if rnd.random() < 0.15:
            s = b'0x' + bytes(rnd.choice(b'0123456789abcdefABCDEF') for _ in range(rnd.randint(7, 11)))
        if rnd.random() < 0.1:
            s = rnd.choice([b'', b'-']) + bytes(rnd.choice(b'0123456789') for _ in range(rnd.randint(9, 12)))
        if rnd.random() < 0.1:
            s = rnd.choice([b'', b'-']) + rnd.choice([b'', b'0x']) + bytes(rnd.choice(b'0123456789abcdefF') for _ in range(rnd.randint(15, 24)))
        if i % 97 == 0:
            s = rnd.choice([b'-0x8000000000000000', b'0x8000000000000000', b'-9223372036854775808', b'18446744073709551615', b'18446744073709551616', b'-0x80000000', b'0xffffffffffffffffff'])
        put(BUF, s)
        sc.poke(BUF + 0x400, b'\xaa' * 16)
        sc.call('strtoul_base', A['strtoul_base'], [BUF, BUF + 0x400], mem=[(BUF + 0x400, 8)])
        sc.call('atoi_hex_or_dec', A['atoi_hex_or_dec'], [BUF])
        if len(s) <= 12 or s[:2] in (b'0x', b'0X'):
            sc.call('libc_strtol_fn_03ec24', A['libc_strtol_fn_03ec24'], [BUF, BUF + 0x400], mem=[(BUF + 0x400, 8)])
        sc.call('strtoull_base', A['strtoull_base'], [BUF, BUF + 0x400], mem=[(BUF + 0x400, 8)])
        if len(s) <= 12 or s[:2] in (b'0x', b'0X'):
            sc.call('libc_strtol_fn_03ecbc', A['libc_strtol_fn_03ecbc'], [BUF, BUF + 0x400], mem=[(BUF + 0x400, 8)])
    sc.call('strtoul_base', A['strtoul_base'], [0, BUF + 0x400], mem=[(BUF + 0x400, 8)])
    sc.call('strtoull_base', A['strtoull_base'], [0, BUF + 0x400], mem=[(BUF + 0x400, 8)])
    sc.call('libc_strtol_fn_03e608', A['libc_strtol_fn_03e608'], [])
    sc.call('libc_strtol_fn_03e610', A['libc_strtol_fn_03e610'], [])
    edge = [0, 1, 0x7fffffff, 0x80000000, 0xffffffff, 0x12345678, 0x80000001, 0x7ffffffe]
    for i in range(N * 2):
        v = [rnd.choice(edge) if rnd.random() < 0.5 else rnd.getrandbits(32) for _ in range(4)]
        pa, pb, po = BUF + 0x500, BUF + 0x510, BUF + 0x520
        sc.poke(pa, v[0].to_bytes(4, 'big') + v[1].to_bytes(4, 'big'))
        sc.poke(pb, v[2].to_bytes(4, 'big') + v[3].to_bytes(4, 'big'))
        sc.poke(po, b'\x5a' * 8)
        sc.call('add_64', A['add_64'], [pa, pb, po], mem=[(po, 8)])
        sc.poke(po, b'\x5a' * 8)
        sc.call('add_64', A['add_64'], [pa, pb, pa], mem=[(pa, 8)])
        sc.poke(pa, v[0].to_bytes(4, 'big') + v[1].to_bytes(4, 'big'))
        sc.call('add_64', A['add_64'], [pa, pb, pb], mem=[(pb, 8)])
        sc.poke(pb, v[2].to_bytes(4, 'big') + v[3].to_bytes(4, 'big'))
        sc.call('add_32_to_64', A['add_32_to_64'], [v[0], pb], mem=[(pb, 8)])
        sc.call('libc_strtol_fn_03e6f0', A['libc_strtol_fn_03e6f0'], [v[1], po], mem=[(po, 8)], void=True)
        sc.call('make_64_from_32', A['make_64_from_32'], [v[2], po], mem=[(po, 8)], void=True)


def libgcc():
    sc.fresh(fp=True)
    edge = [0, 1, 2, 3, 0xffffffff, 0x80000000, 0x7fffffff, 0x100000000, 0xffff, 0x10000, 0x10001, (1 << 53),
            (1 << 53) - 1, (1 << 53) + 1, (1 << 63), (1 << 63) - 1, (1 << 64) - 1, (1 << 64) - 2, 10, 16, 1000000007]

    def rv():
        r = rnd.random()
        if r < 0.3:
            return rnd.choice(edge)
        if r < 0.6:
            return rnd.getrandbits(rnd.randint(1, 64))
        return rnd.getrandbits(64)
    hl = lambda v: [v >> 32, v & 0xffffffff]
    for i in range(N * 3):
        n, d = rv(), rv()
        if d == 0 and rnd.random() < 0.9:
            d = 1 + rnd.getrandbits(rnd.randint(1, 40))
        sh = rnd.randint(0, 127)
        sc.call('count_leading_zeros_64', A['count_leading_zeros_64'], hl(n))
        sc.call('shift_left_64', A['shift_left_64'], hl(n) + [0, sh], ret64=True)
        sc.call('shift_right_64', A['shift_right_64'], hl(n) + [0, sh], ret64=True)
        sc.call('divide_64', A['divide_64'], hl(n) + [0, sh], ret64=True)
        sc.call('mul_64', A['mul_64'], hl(n) + hl(d), ret64=True)
        if d == 0:
            continue
        for name in ('divide_64_signed', 'remainder_64_signed', 'divide_64_unsigned', 'remainder_64_unsigned',
                     'divide_64_unsigned_wrapper'):
            sc.call(name, A[name], hl(n) + hl(d), ret64=True)
        # the pieces behind them
        q, r = BUF + 0x600, BUF + 0x610
        sc.poke(q, b'\xa5' * 8)
        sc.poke(r, b'\xa5' * 8)
        sc.call('divmod_64_shift_subtract', A['divmod_64_shift_subtract'], [q, r] + hl(n) + hl(d), mem=[(q, 8), (r, 8)], void=True, nostores=True)
        if d < (1 << 16) or (d < (1 << 32) and n < (1 << 32)):
            sc.call('divmod_64_unsigned_core', A['divmod_64_unsigned_core'], [q, r] + hl(n) + hl(d), mem=[(q, 8), (r, 8)], void=True, nostores=True)
        if d > n and d >= (1 << 16):
            sc.call('divmod_64_unsigned_core', A['divmod_64_unsigned_core'], [q, r] + hl(n) + hl(d), mem=[(q, 8), (r, 8)], void=True, nostores=True)
    for n in (0, 1, 2, 5, 1 << 31, 1 << 32, 3 << 40, (1 << 64) - 1):
        pass


def strtab():
    T = BUF + 0x1000
    names = [b'console', b'ConsoleIn', b'path', b'eaddr', b'OSLoadOptions', b'a', b'bb', b'abc']
    vals = [b'', b'd', b'serial(0)', b'08:00:69:00:00:01', b'x' * 40, b'y' * 120, b'z' * 300]
    for rep in range(max(2, N // 40)):
        sc.fresh()
        sc.call('strtab_init', A['strtab_init'], [T], mem=[(T, 1136)], void=True)
        for step in range(N // 2 if not big else 120):
            op = rnd.choice(['set', 'set', 'set', 'find', 'get', 'add', 'delete', 'replace', 'del_idx', 'compact', 'list'])
            nm = rnd.choice(names + [rstr(b'abcAB', 4)])
            if rnd.random() < 0.3:
                nm = nm.swapcase()
            va = rnd.choice(vals)
            put(BUF, nm)
            put(BUF + 0x100, va)
            m = [(T, 1136)] if (big or step % 16 == 0) else []
            if op == 'set':
                sc.call('strtab_set', A['strtab_set'], [BUF, BUF + 0x100, T], mem=m)
            elif op == 'find':
                sc.poke(BUF + 0x300, b'\0' * 100)
                sc.call('strtab_find', A['strtab_find'], [BUF, T, rnd.choice([0, BUF + 0x300])], mem=m + [(BUF + 0x300, 100)], void=True)
            elif op == 'get':
                sc.call('strtab_get_entry', A['strtab_get_entry'], [BUF, T])
            elif op == 'add':
                sc.call('strtab_add', A['strtab_add'], [BUF, BUF + 0x100, T], mem=m)
            elif op == 'delete':
                put(BUF + 0x100, nm + b'=' + va[:rnd.randint(0, len(va))])
                sc.call('strtab_delete', A['strtab_delete'], [BUF + 0x100, T], mem=m)
            elif op == 'replace':
                put(BUF + 0x100, nm + b'=' + va)
                sc.call('strtab_delete_by_name', A['strtab_delete_by_name'], [BUF + 0x100, rnd.randint(-1, 8), T], mem=m)
            elif op == 'del_idx':
                sc.call('unlisted_code_03afe4', A['unlisted_code_03afe4'], [rnd.randint(-1, 8), T], mem=m)
            elif op == 'compact':
                sc.call('strtab_rebuild_compact', A['strtab_rebuild_compact'], [T], mem=m, void=True)
            else:
                lst = BUF + 0x800
                strs = [nm + b'=' + va[:5], b'q=1', b'r=22']
                p = BUF + 0x900
                ptrs = []
                for s_ in strs:
                    put(p, s_)
                    ptrs.append(p)
                    p += 0x40
                sc.poke(lst, b''.join(x.to_bytes(4, 'big') for x in ptrs) + b'\0\0\0\0')
                sc.call('strtab_from_list', A['strtab_from_list'], [lst, T], mem=m)
        # a table that is nearly full
    sc.fresh()
    sc.call('strtab_init', A['strtab_init'], [T], void=True)
    for i in range(50):
        put(BUF, b'n%d' % i)
        put(BUF + 0x100, b'v' * (i % 7))
        sc.call('strtab_add', A['strtab_add'], [BUF, BUF + 0x100, T], mem=[(T, 1136)] if (big or i % 10 == 0) else [])
    # a table that runs out of storage before it runs out of slots
    sc.fresh()
    sc.call('strtab_init', A['strtab_init'], [T], void=True)
    for i in range(9):
        put(BUF, b'big%d' % i)
        put(BUF + 0x100, b'y' * 120)
        sc.call('strtab_add', A['strtab_add'], [BUF, BUF + 0x100, T], mem=[(T, 1136)] if i == 8 else [])


def heap():
    HEAP = 0x81073040
    for rep in range(max(2, N // 100)):
        sc.fresh()
        live = []
        sc.call('malloc', A['malloc'], [0])
        for step in range(N if not big else 400):
            op = rnd.choice(['malloc', 'malloc', 'malloc', 'free', 'free', 'realloc', 'calloc', 'memalign', 'dma', 'bump'])
            sz = rnd.choice([1, 3, 8, 13, 24, 64, 100, 200, 1000, 4000])
            if op == 'malloc':
                v0, _ = sc.call('malloc', A['malloc'], [sz], mem=[(0x81072120, 16)])
                if v0:
                    live.append(v0)
                    sc.poke(v0, bytes([rnd.randrange(256)] * min(sz, 16)))
            elif op == 'free' and live:
                p = live.pop(rnd.randrange(len(live)))
                nm_ = rnd.choice(['free', 'free_alias_a', 'free_alias_b'])
                sc.call(nm_, A[nm_], [p], mem=[(0x81072120, 16)], void=True)
            elif op == 'realloc':
                p = rnd.choice(live) if live and rnd.random() < 0.8 else rnd.choice([0, 0x81073100])
                v0, _ = sc.call('realloc', A['realloc'], [p, rnd.choice([0, sz])], skip=MEMFN, mem=[(0x81072120, 16), (HEAP, 0x400)])
                if p in live:
                    live.remove(p)
                if v0:
                    live.append(v0)
            elif op == 'calloc':
                v0, _ = sc.call('calloc', A['calloc'], [rnd.randint(1, 5), sz // 5 + 1], skip=MEMFN, mem=[(0x81072120, 16)])
                if v0:
                    live.append(v0)
            elif op == 'memalign':
                v0, _ = sc.call('memalign', A['memalign'], [sz, rnd.choice([1, 2, 4, 8, 16, 32, 64, 128, 3, 0])], mem=[(0x81072120, 16)])
                if v0:
                    live.append(v0)
            elif op == 'dma':
                sc.word(0x81072130, 63)
                v0, _ = sc.call('malloc_aligned_dma', A['malloc_aligned_dma'], [sz], mem=[(0x81072120, 16)])
                if v0:
                    live.append(v0)
            elif op == 'bump':
                sc.call('heap_bump_alloc', A['heap_bump_alloc'], [sz], mem=[(0x8107212c, 4)])
        sc.call('malloc_heap_fn_03b5d0', A['malloc_heap_fn_03b5d0'], [2, 6], skip=MEMFN)
    # exhaustion
    sc.fresh()
    for i in range(40):
        sc.call('malloc', A['malloc'], [0x30000], mem=[(0x81072120, 16)])
    # heap_init with the alignment mask already set
    sc.fresh()
    sc.word(0x81072130, 63)
    sc.word(0x81072120, 0x81073040)
    sc.poke(0x81073040, b'\xff' * 64)
    sc.call('heap_init', A['heap_init'], [], skip=MEMFN, mem=[(0x81072120, 16), (0x81073040, 64)], void=True)




def main():
    global IMG, out, sc, big, rnd, N, mod
    flat, mod, outp = sys.argv[1:4]
    big = len(sys.argv) > 4 and sys.argv[4] == 'big'
    IMG = open(flat, 'rb').read()
    rnd = random.Random(0x5eed + len(mod))
    N = 3000 if big else {"string_mem": 12, "libgcc": 12, "strtol": 20, "strtab": 30, "heap": 60}[mod]
    out = open(outp, 'w')
    sc = Scenario(out)
    {'string_mem': string_mem, 'strtol': strtol, 'libgcc': libgcc, 'strtab': strtab, 'heap': heap}[mod]()
    out.close()


main()
