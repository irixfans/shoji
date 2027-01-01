"""Run by hand.rs on the linked image (ELF, ORDER): what each hand-written routine establishes."""
import os
import struct
import subprocess
import unittest

import unicorn
from unicorn import mips_const as mc

ELF = os.environ["ELF"]
LE = os.environ["ORDER"] == "mipsel"
E = "<" if LE else ">"


def symbols():
    out = subprocess.run(["mips-linux-gnu-nm", ELF], check=True, capture_output=True, text=True).stdout
    return {f[2]: int(f[0], 16) & 0xFFFFFFFF for f in (l.split() for l in out.splitlines()) if len(f) == 3}


SYM = symbols()


def machine():
    uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | (unicorn.UC_MODE_LITTLE_ENDIAN if LE else unicorn.UC_MODE_BIG_ENDIAN))
    uc.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    uc.mem_map(0, 0x2000000)
    with open(ELF, "rb") as f:
        data = f.read()
    phoff, phentsize, phnum = struct.unpack_from(E + "I", data, 28)[0], *struct.unpack_from(E + "HH", data, 42)
    for k in range(phnum):
        kind, off, v, _, size, _ = struct.unpack_from(E + "IIIIII", data, phoff + k * phentsize)
        if kind == 1:
            uc.mem_write(v & 0x1FFFFFFF, data[off:off + size])
    return uc


def ext(v):
    return v | 0xFFFFFFFF00000000 if v >> 31 == 1 else v


def get(uc, r):
    return uc.reg_read(mc.UC_MIPS_REG_0 + r) & 0xFFFFFFFF


def put(uc, r, v):
    uc.reg_write(mc.UC_MIPS_REG_0 + r, ext(v))


def words(uc, at, n=1):
    got = struct.unpack(E + str(n) + "I", bytes(uc.mem_read(at & 0x1FFFFFFF, 4 * n)))
    return got[0] if n == 1 else list(got)


def poke(uc, at, *values):
    uc.mem_write(at & 0x1FFFFFFF, struct.pack(E + str(len(values)) + "I", *values))


def call(uc, name, *args, count=2000):
    for n, v in enumerate(args):
        put(uc, 4 + n, v)
    put(uc, 29, 0x80400000)
    put(uc, 31, 0x80500000)
    uc.emu_start(ext(SYM[name]), ext(0x80500000), count=count)
    assert uc.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF == 0x80500000, name + " did not return"
    return get(uc, 2)


class Entry(unittest.TestCase):
    def test_clears_ram_marks_a_first_start_and_calls_for_ever_on_its_own_stack(self):
        uc = machine()
        # SGI's data ends here, and what of ours is loaded above its zero-filled data
        end = SYM["recomp_image_end"] & 0x1FFFFFFF
        high, top = (SYM[n] & 0x1FFFFFFF for n in ("recomp_high_start", "recomp_high_end"))
        self.assertEqual(end, 0x105FFE0)
        self.assertGreater(top - high, 0x6000)
        uc.mem_write(end, b"\xaa" * (high - end))
        uc.mem_write(top, b"\xaa" * (0x1400000 - top))
        kept = bytes(uc.mem_read(high, top - high))
        self.assertEqual(SYM["firmware_start"], 0x81000050)
        put(uc, 4, 7)
        put(uc, 5, 9)
        # no stack on entry: a store through it would fault
        put(uc, 29, 0x00000010)
        early = ext(SYM["early_init"])
        uc.emu_start(ext(0x81000000), early, count=20_000_000)
        self.assertEqual((get(uc, 4), get(uc, 5), get(uc, 29)), (7, 9, 0xA13FC000))
        # first start, top of RAM, not restarting; everything else up to 64 bytes short of 4 MB is zero
        self.assertEqual(words(uc, 0x81054260), 1)
        self.assertEqual(words(uc, 0x81054264), 0)
        want = bytearray(0x13FFFC0 - end)
        want[high - end:top - end] = kept
        want[0x1061830 - end:0x1061834 - end] = struct.pack(E + "I", 0xA1400000)
        self.assertTrue(bytes(uc.mem_read(end, len(want))) == want, "RAM above SGI's data")
        self.assertEqual(bytes(uc.mem_read(0x13FFFC0, 64)), b"\xaa" * 64)
        for _ in range(2):
            uc.emu_start(early, 0, count=1)
            uc.emu_start(uc.reg_read(mc.UC_MIPS_REG_PC), early, count=200)
            self.assertEqual((get(uc, 4), get(uc, 5), get(uc, 29)), (7, 9, 0xA13FC000))


class Restart(unittest.TestCase):
    def test_goes_to_the_flash_with_seven(self):
        uc = machine()
        put(uc, 29, 0x80400000)
        uc.emu_start(ext(SYM["restart_prom"]), ext(0xBFC00000), count=100)
        self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, 0xBFC00000)
        self.assertEqual((get(uc, 4), get(uc, 5)), (7, 0))


class CacheFill(unittest.TestCase):
    def test_builds_the_line_and_its_tag_from_the_uncached_alias(self):
        uc = machine()
        address, line, index = 0x80345674, 32, 0x80345660
        data = [0x1000 + n for n in range(line // 4)]
        poke(uc, 0x81060044, line)
        poke(uc, index, *data)
        seen = []

        def step(uc, pc, size, _):
            w = words(uc, pc)
            if w >> 26 == 0x2F:
                seen.append(("cache", w >> 16 & 31, (get(uc, w >> 21 & 31) + (w & 0xFFFF)) & 0xFFFFFFFF, pc >> 29 & 7))
            elif w >> 21 == 0x204 and w >> 11 & 31 in (28, 29):
                seen.append(("tag", w >> 11 & 31, get(uc, w >> 16 & 31), pc >> 29 & 7))

        uc.hook_add(unicorn.UC_HOOK_CODE, step)
        call(uc, "icache_fill_block", address)
        uncached = 5
        want = [("tag", 29, 0), ("cache", 0x00, index)]
        for n, w in enumerate(data):
            want += [("tag", 28, w), ("cache", 0x1C, index + 4 * n)]
        want += [("tag", 28, ((address << 3 & 0xFFFFFFFF) >> 15 << 8) | 0x48), ("cache", 0x08, index)]
        self.assertEqual(seen, [(*s, uncached) for s in want])


class CallOnStack(unittest.TestCase):
    def test_flushes_then_calls_on_the_stack_given(self):
        uc = machine()
        # the callee returns 0x77 if the flush came first: lui v0,0x8020; lw v0,8(v0); jr ra; addiu v0,v0,0x76
        poke(uc, 0x80600000, 0x3C028020, 0x8C420008, 0x03E00008, 0x24420076)
        put(uc, 29, 0x80400000)
        poke(uc, 0x80400010, 0x80700000)
        self.assertEqual(call(uc, "call_on_fresh_stack", 1, 2, 3, 0x80600000), 0x77)


class Exception_(unittest.TestCase):
    RECORD, FRAME, SAVED = 0x81061838, 0x81061A38, 0x80600000

    def enter(self, cause=0, status=2, active=0, setup=None):
        uc = machine()
        self.regs = [0x01010101 * n for n in range(32)]
        # regs, hi, lo, epc, status, cause, bad_vaddr, resume
        poke(uc, self.SAVED, *self.regs, 0x1234, 0x5678, 0x80300000, status, cause, 0xBAD0, 0)
        poke(uc, self.RECORD + 0x24, active)
        poke(uc, self.RECORD + 0x48, self.FRAME)
        uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, status | 1)
        if setup:
            setup(uc)
        call(uc, "recomp_exception", self.SAVED, count=10000)
        return uc

    def test_fills_sgi_s_frame_and_takes_back_what_the_handler_changed(self):
        uc = self.enter()
        frame = words(uc, self.FRAME, 32)
        want = list(self.regs)
        want[0], want[2], want[26], want[27] = 0, 0x1111, 0xBAD00BAD, 0xBAD11BAD
        self.assertEqual(frame, want)
        self.assertEqual(words(uc, self.FRAME + 0x100, 5), [0x80300008, 0x1234, 0x5678, 2, 0])
        self.assertEqual(words(uc, self.FRAME + 0x11C), 0xBAD0)
        self.assertEqual(words(uc, self.FRAME + 0x12C), 1)
        self.assertEqual([words(uc, self.RECORD + at) for at in (0x04, 0x20, 0x24, 0x48)], [0x80300000, 1, 0, self.FRAME])
        # the handler ran out of exception level with interrupts off
        self.assertEqual(words(uc, 0x8020000C) & 3, 0)
        saved = words(uc, self.SAVED, 35)
        self.assertEqual(saved[2], 0x1111)
        self.assertEqual(saved[34], 0x80300008)
        self.assertEqual([saved[n] for n in (1, 4, 29, 31)], [self.regs[n] for n in (1, 4, 29, 31)])

    def test_a_nested_exception_keeps_the_first_frame(self):
        uc = self.enter(active=1, setup=lambda uc: poke(uc, self.FRAME + 16, 0x4444))
        self.assertEqual(words(uc, self.FRAME + 16), 0x4444)
        self.assertEqual(words(uc, self.SAVED + 16), 0x4444)

    def test_break_1_goes_to_the_debugger_s_hook(self):
        def setup(uc):
            poke(uc, 0x80300000, 0x0001000D)
            poke(uc, 0x80001010, 0x80001100)
            poke(uc, 0x80001104, 0x80700000)

        uc = self.enter(cause=9 << 2, setup=setup)
        self.assertEqual(words(uc, self.SAVED + 4 * 38), 0x80700000)
        self.assertEqual(words(uc, 0x8020000C), 0)


class BusFlush(unittest.TestCase):
    def test_reads_three_doublewords_in_order_and_writes_nothing(self):
        for name in ("drain_write_buffers", "flush_caller"):
            uc = machine()
            for page in (0x14000000, 0x1F310000):
                uc.mem_map(page, 0x1000)
            seen = []
            uc.hook_add(
                unicorn.UC_HOOK_MEM_READ | unicorn.UC_HOOK_MEM_WRITE,
                lambda uc, kind, at, size, value, _: seen.append((kind == unicorn.UC_MEM_WRITE, at, size)),
                begin=0x14000000,
                end=0x1FFFFFFF,
            )
            call(uc, name)
            self.assertEqual(seen, [(False, at, 8) for at in (0x14000008, 0x14000200, 0x1F310008)], name)


class Read64(unittest.TestCase):
    def test_returns_the_doubleword_from_one_load(self):
        uc = machine()
        uc.mem_write(0x200100, struct.pack(E + "Q", 0x8123456789ABCDEF))
        seen = []
        uc.hook_add(
            unicorn.UC_HOOK_MEM_READ | unicorn.UC_HOOK_MEM_WRITE,
            lambda uc, kind, at, size, value, _: seen.append((kind == unicorn.UC_MEM_WRITE, at, size)),
            begin=0x200000,
            end=0x2001FF,
        )
        call(uc, "read64_halves", 0x80200100)
        first, second = get(uc, 2), get(uc, 3)
        high, low = (second, first) if LE else (first, second)
        self.assertEqual((high, low), (0x81234567, 0x89ABCDEF))
        self.assertEqual(seen, [(False, 0x200100, 8)])


def secondary(uc, size):
    """Emulates the tags of a secondary cache of `size` bytes, which Unicorn lacks."""
    tags, lo = {}, [0, 0]

    def step(uc, pc, _size, _):
        w = words(uc, pc)
        if w >> 26 == 0x2F:
            at = (get(uc, w >> 21 & 31) + (w & 0xFFFF)) % size
            if w >> 16 & 31 == 0x0B:
                tags[at] = lo[0]
            elif w >> 16 & 31 == 0x07:
                lo[0] = tags.get(at, 0)
        elif w >> 21 == 0x204 and w >> 11 & 31 == 28:
            lo[0] = get(uc, w >> 16 & 31)
        elif w >> 21 == 0x200 and w >> 11 & 31 == 28:
            put(uc, w >> 16 & 31, lo[0])
            uc.reg_write(mc.UC_MIPS_REG_PC, ext(pc + 4))

    uc.hook_add(unicorn.UC_HOOK_CODE, step)


def trace(uc):
    """Every CACHE, SYNC and tag register write, with the segment it ran from."""
    seen = []

    def step(uc, pc, _size, _):
        w, seg = words(uc, pc), pc >> 29 & 7
        if w >> 26 == 0x2F:
            offset = (w & 0xFFFF) - ((w & 0x8000) << 1)
            seen.append(("cache", w >> 16 & 31, (get(uc, w >> 21 & 31) + offset) & 0xFFFFFFFF, seg))
        elif w == 0x0F:
            seen.append(("sync", seg))
        elif w >> 21 == 0x204 and w >> 11 & 31 in (28, 29):
            seen.append(("tag", w >> 11 & 31, get(uc, w >> 16 & 31), seg))

    uc.hook_add(unicorn.UC_HOOK_CODE, step)
    return seen


def indexes(size, line):
    """The index addresses of one way, from the last line down."""
    return range(0x80000000 + size - line, 0x80000000 - 1, -line)


class CacheFlush(unittest.TestCase):
    # way size and line size of the instruction, data and secondary caches
    SIZES = {0x81060030: 0x80, 0x81060044: 0x20, 0x81060034: 0x40, 0x81060048: 0x10, 0x81060038: 0x100,
             0x8106004C: 0x40, 0x81060064: 0x80, 0x81060060: 0x40, 0x81060068: 0x100}

    def flush(self, name, sizes=SIZES):
        uc = machine()
        for at, value in sizes.items():
            poke(uc, at, value)
        seen = trace(uc)
        call(uc, name)
        # all of it ran from the uncached alias
        self.assertEqual({s[-1] for s in seen[1 if name == "cache_flush_by_index" else 0:]}, {5})
        return [s[:-1] for s in seen]

    def test_r5000_invalidates_both_primary_caches_by_index(self):
        want = [("cache", 0x00, a) for a in indexes(0x80, 0x20)] + [("cache", 0x01, a) for a in indexes(0x40, 0x10)]
        self.assertEqual(self.flush("cache_flush_l1"), want)

    def test_r4000_also_invalidates_the_secondary_cache_when_there_is_one(self):
        primary = [("cache", 0x00, a) for a in indexes(0x80, 0x20)] + [("cache", 0x01, a) for a in indexes(0x40, 0x10)]
        want = primary + [("cache", 0x03, a) for a in indexes(0x100, 0x40)]
        self.assertEqual(self.flush("cache_flush_all"), want)
        self.assertEqual(self.flush("cache_flush_all", {**self.SIZES, 0x81060038: 0}), primary)

    def test_syncs_before_each_line(self):
        want = []
        for op, size, line in ((0x00, 0x80, 0x20), (0x01, 0x40, 0x10)):
            for a in indexes(size, line):
                want += [("sync",), ("cache", op, a)]
        self.assertEqual(self.flush("flush_all_caches"), want)

    def test_r10000_invalidates_both_ways_with_a_barrier_after_each_index(self):
        def ways(op, size, line):
            return [("cache", o, a + way) for a in indexes(size, line) for o, way in ((op, 0), (op, 1), (0x14, 0))]

        primary = ways(0x00, 0x80, 0x20) + ways(0x01, 0x40, 0x10)
        for sizes, rest in ((self.SIZES, ways(0x03, 0x100, 0x40)), ({**self.SIZES, 0x81060068: 0}, [])):
            got = self.flush("cache_flush_by_index", sizes)
            # first, a barrier on the uncached code itself
            self.assertEqual((got[0][:2], got[0][2] >> 29), (("cache", 0x14), 5))
            self.assertEqual(got[1:], primary + rest)


class SecondaryTag(unittest.TestCase):
    def test_marks_the_primary_line_and_both_secondary_ways_of_its_own_address_and_returns(self):
        uc, address = machine(), 0x80345660
        seen = trace(uc)
        call(uc, "scache_init_tag", address)
        self.assertEqual(words(uc, 0x80200600), address)
        lo = (address & 0x1FFFFFFF) >> 18 << 13 | 0xC00 | address & 0x3000
        want = [("cache", 0x03, address + 1), ("cache", 0x03, address), ("tag", 29, 0x80000000), ("tag", 28, lo), ("cache", 0x0B, address)]
        self.assertEqual([s[:-1] for s in seen], want)


class Division(unittest.TestCase):
    def test_truncates_the_quotient_and_keeps_the_remainder_below_the_divisor(self):
        top = (1 << 53) - 1
        for a, b in ((0x18000, 0x10000), (0x1FFFF, 0x10000), (0x30000, 0x10000), (0xFFFF, 0x10000), (top, 0x10000),
                     (top, top), (top - 1, top), (top + 1, 0x10001), (0x123456789ABCD, 0xFEDCBA98), (0x123456789ABCD, 0x1FEDCBA98)):
            uc = machine()
            poke(uc, 0x80400010, b >> 32, b & 0xFFFFFFFF)
            call(uc, "udivmod64_fp", 0x80200000, 0x80200008, a >> 32, a & 0xFFFFFFFF)
            q, r = (h << 32 | l for h, l in (words(uc, at, 2) for at in (0x80200000, 0x80200008)))
            self.assertEqual((q, r), divmod(a, b), (hex(a), hex(b)))


class SecondaryInit(unittest.TestCase):
    GLOBALS = (0x8106004C, 0x8106005C, 0x81072130, 0x81060038)

    def init(self, config, size):
        uc = machine()
        secondary(uc, size)
        seen = trace(uc)
        stores = []

        def store(uc, kind, at, n, value, _):
            if uc.reg_read(mc.UC_MIPS_REG_PC) >> 29 & 7 == 5:
                stores.append(at & 0x1FFFFFFF)

        uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, store)
        call(uc, "secondary_cache_init", config, count=20000)
        return uc, seen, stores

    def test_finds_the_size_where_the_tag_at_index_0_is_overwritten(self):
        for config, line, size in ((0x000000, 4, 0x80000), (0xC00000, 32, 0x100000), (0x400000, 8, 0x400000)):
            uc, seen, stores = self.init(config, size)
            self.assertEqual([words(uc, at) for at in self.GLOBALS], [line, line - 1, line - 1, size])
            # the uncached code writes nothing else, so nothing of its own lands in the cache being set up
            self.assertEqual(sorted(stores), sorted(at & 0x1FFFFFFF for at in self.GLOBALS))
            self.assertEqual({s[-1] for s in seen}, {5})
            got = [s[:-1] for s in seen]
            want = [("tag", 29, 0), ("cache", 0x00, 0x80000000), ("cache", 0x01, 0x80000000), ("cache", 0x03, 0x80000000),
                    ("tag", 28, 0x08000000), ("cache", 0x0B, 0x80000000)]
            for at in range(0x80000000 + 0x80000, 0x80000000 + size + 1, 0x80000):
                want += [("cache", 0x01, at), ("cache", 0x03, at), ("tag", 28, at >> 17 << 13), ("cache", 0x0B, at),
                         ("cache", 0x07, 0x80000000)]
            self.assertEqual(got, want)

    def test_keeps_the_tag_register_clear_of_the_cache_operations_using_it(self):
        uc = machine()
        secondary(uc, 0x80000)
        ran = []
        uc.hook_add(unicorn.UC_HOOK_CODE, lambda uc, pc, n, _: ran.append(words(uc, pc)))
        call(uc, "secondary_cache_init", 0, count=20000)
        stores = [n for n, w in enumerate(ran) if w >> 26 == 0x2F and w >> 16 & 31 == 0x0B]
        loads = [n for n, w in enumerate(ran) if w >> 26 == 0x2F and w >> 16 & 31 == 0x07]
        self.assertTrue(stores and loads)
        for n in stores:
            self.assertNotEqual(ran[n - 1] >> 21, 0x204)
        for n in loads:
            self.assertFalse([w for w in ran[n + 1 : n + 3] if w >> 21 == 0x200])

    def test_does_nothing_when_config_reports_no_secondary_cache(self):
        uc, seen, stores = self.init(0x020000, 0x80000)
        self.assertEqual((seen, stores), ([], []))


class CacheSetup(unittest.TestCase):
    FLUSH, MATCH, COHERENT = 0x810600F0, 0x810600F4, 0x81060070
    # secondary size, the two line sizes, the mask's copy
    SC = (0x81060038, 0x8106003C, 0x8106004C, 0x8106005C, 0x81072130)

    def run_with(self, name, config):
        uc = machine()
        secondary(uc, 0x100000)

        def step(uc, pc, size, _):
            w = words(uc, pc)
            if w >> 21 == 0x200 and w >> 11 & 31 == 16:
                put(uc, w >> 16 & 31, config)
                uc.reg_write(mc.UC_MIPS_REG_PC, ext(pc + 4))

        uc.hook_add(unicorn.UC_HOOK_CODE, step)
        call(uc, name, count=20000)
        return uc

    def test_r4000_initialises_the_secondary_cache_with_config_and_installs_its_routines(self):
        uc = self.run_with("cache_init_with_sc", 0x00C00020)
        self.assertEqual([words(uc, at) for at in (0x80200200, 0x80200208)], [0x00C00020, 30])
        self.assertEqual([words(uc, at) for at in (0x8106004C, 0x81060038)], [32, 0x100000])
        self.assertEqual(
            [words(uc, at) for at in (self.FLUSH, self.MATCH, self.COHERENT)],
            [SYM["cache_flush_all"], SYM["cache_tag_match_sc"], 1],
        )

    def test_r5000_sizes_the_secondary_cache_config_reports(self):
        for config, size in ((0x000000, 0x80000), (0x200000, 0x200000)):
            uc = self.run_with("cache_init_maybe_sc", config)
            self.assertEqual(words(uc, 0x80200200), config)
            self.assertEqual(words(uc, 0x80200208), 20)
            self.assertEqual(words(uc, 0x81060060, 2), [0x2000, 0x4000])
            self.assertEqual([words(uc, at) for at in self.SC], [size, size, 32, 31, 31])
            self.assertEqual(words(uc, 0x810600C8, 10), [SYM["cache_op_noop"]] * 10)
            self.assertEqual(words(uc, 0x810600C4), 0)
            self.assertEqual(
                [words(uc, at) for at in (self.FLUSH, self.MATCH, self.COHERENT)],
                [SYM["cache_flush_l1"], SYM["dcache_tag_match"], 0],
            )

    def test_r5000_leaves_the_secondary_cache_alone_when_there_is_none_or_it_is_too_big(self):
        for config in (0x020000, 0x300000):
            uc = self.run_with("cache_init_maybe_sc", config)
            self.assertEqual([words(uc, at) for at in self.SC], [0] * 5)

    def test_the_rm7000_invalidates_its_secondary_tags_uncached_then_installs_its_routines(self):
        # Bit 31 clear: the on-chip secondary cache. Bit 17 clear: the external one, sized by bits 21:20. TE (bit 12) is on.
        for config, on_chip, size in ((0x00101000, True, 0x100000), (0x80101000, False, 0x100000),
                                      (0x00121000, True, 0), (0x80121000, False, 0)):
            uc = machine()
            state, seen = [config], []

            def step(uc, pc, _size, _):
                w, seg = words(uc, pc), pc >> 29 & 7
                if w >> 21 == 0x200 and w >> 11 & 31 == 16:
                    put(uc, w >> 16 & 31, state[0])
                    uc.reg_write(mc.UC_MIPS_REG_PC, ext(pc + 4))
                elif w >> 21 == 0x204 and w >> 11 & 31 == 16:
                    state[0] = get(uc, w >> 16 & 31)
                    seen.append(("config", state[0], seg))
                    uc.reg_write(mc.UC_MIPS_REG_PC, ext(pc + 4))

            uc.hook_add(unicorn.UC_HOOK_CODE, step)
            tags = trace(uc)
            poke(uc, 0x81060070, 1)
            call(uc, "init_caches", count=200000)
            self.assertEqual([s for s in seen], [("config", config | 8, 5), ("config", config & ~8, 5),
                                                 ("config", config & ~0x1008, 4)])
            self.assertEqual([s[:3] for s in tags if s[0] == "tag"], [("tag", 29, 0), ("tag", 28, 0)])
            lines = [s for s in tags if s[0] == "cache"]
            self.assertEqual(lines, [("cache", 0x0B, a, 5) for a in range(0x80000000, 0x80040000, 32)])
            self.assertEqual(words(uc, 0x80200208), 20)
            self.assertEqual(words(uc, 0x8106006C), 0x1000)
            self.assertEqual([words(uc, at) for at in (0x81060040, 0x81060050)], [0x40000, 32] if on_chip else [0, 0])
            self.assertEqual(words(uc, 0x81060070), 0 if size else 1)
            self.assertEqual([words(uc, at) for at in self.SC], [size, size, 32, 31, 31] if size else [0] * 5)
            self.assertEqual(words(uc, 0x810600C8, 10), [SYM["cache_op_noop"]] * 10)
            self.assertEqual(
                [words(uc, at) for at in (0x81060078, 0x810600A0, self.FLUSH, self.MATCH)],
                [SYM[n] for n in ("icache_invalidate_aliases", "dcache_flush_aliases", "flush_all_caches", "dcache_holds_addr")],
            )


class Registers(unittest.TestCase):
    def test_get_ra_and_read_sp_return_the_registers_the_caller_left(self):
        for name, want in (("get_ra", 0x80500000), ("recomp_read_sp", 0x80400000)):
            self.assertEqual(call(machine(), name), want, name)


class Vectors(unittest.TestCase):
    def test_the_four_vectors_jump_to_the_runtime_s_entry_and_the_caches_are_brought_up_to_date(self):
        uc = machine()
        for offset in (0x34, 0x38, 0x4C):
            poke(uc, 0x81061838 + offset, 0xAAAAAAAA)
        seen = trace(uc)
        call(uc, "init_trap_vectors")
        self.assertEqual([words(uc, 0x81061838 + at) for at in (0x34, 0x38, 0x4C)], [0, 0, 0])
        entry = SYM["exception_entry"]
        # the cache error vector runs with the caches in doubt, so it goes uncached
        for vector, target in ((0x000, entry), (0x080, entry), (0x100, entry | 0x20000000), (0x180, entry)):
            run = machine()
            run.mem_write(0, bytes(uc.mem_read(0, 0x200)))
            run.emu_start(ext(0x80000000 + vector), ext(target), count=8)
            self.assertEqual(run.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, target, hex(vector))
        lines = [a for a in range(0x80000000, 0x80000200, 32)]
        self.assertEqual([s[:3] for s in seen], [("cache", op, a) for a in lines for op in (0x15, 0x10)])


class Cp0Swap(unittest.TestCase):
    def test_writes_the_register_and_returns_what_it_held(self):
        for name, register in (("swap_cp0_status", 12), ("swap_cp0_cause", 13)):
            uc = machine()
            seen = []

            def step(uc, pc, size, _):
                w = words(uc, pc)
                if w >> 21 == 0x200 and w >> 11 & 31 == register:
                    put(uc, w >> 16 & 31, 0x1234)
                    uc.reg_write(mc.UC_MIPS_REG_PC, ext(pc + 4))
                elif w >> 21 == 0x204 and w >> 11 & 31 == register:
                    seen.append(get(uc, w >> 16 & 31))
                    uc.reg_write(mc.UC_MIPS_REG_PC, ext(pc + 4))

            uc.hook_add(unicorn.UC_HOOK_CODE, step)
            self.assertEqual(call(uc, name, 0x5678), 0x1234, name)
            self.assertEqual(seen, [0x5678], name)


class MenuActions(unittest.TestCase):
    def test_each_action_calls_its_routines_and_never_comes_back(self):
        firmware, stop, power_off, restart, reboot, tune, startup = range(1, 8)
        boot = [(tune, 0), (startup, None), (firmware, None)]
        want = {
            0: boot, 1: boot, 2: [(firmware, None)], 3: [(tune, 1), (stop, None)], 4: [(tune, 1), (power_off, 0)],
            5: [(tune, 1), (restart, None)], 6: [(reboot, None)], 7: boot[1:],
        }
        for action in range(9):
            uc = machine()
            put(uc, 4, action)
            put(uc, 29, 0x80400000)
            put(uc, 31, 0x80500000)
            uc.emu_start(ext(SYM["run_boot_action"]), ext(0x80500000), count=2000)
            log = words(uc, 0x80200304, 4)[: words(uc, 0x80200300)]
            # only the tune and the power-off take an argument
            got = [(w >> 16, w & 0xFFFF if w >> 16 in (tune, power_off) else None) for w in log]
            self.assertEqual(got, want.get(action, []), action)
            self.assertEqual(uc.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF == 0x80500000, action not in want, action)


class Kept(unittest.TestCase):
    def test_what_is_reached_only_by_address_is_in_the_image(self):
        for name in ("exception_entry", "recomp_exception", "icache_fill_block", "call_on_fresh_stack", "recomp_setjmp", "recomp_longjmp"):
            self.assertIn(name, SYM)


class Jumps(unittest.TestCase):
    def test_translated_callers_reach_setjmp_and_longjmp_by_address_name(self):
        self.assertEqual(call(machine(), "jumps"), 7)


class Reserved(unittest.TestCase):
    def test_a_little_endian_image_above_the_megabyte_is_listed_firmware_permanent(self):
        uc = machine()
        call(uc, "init_chain")
        start, end = (SYM[n] & 0x1FFFFFFF for n in ("recomp_high_start", "recomp_bss_end"))
        # FirmwarePermanent is type 7; a big-endian image stays inside what SGI's PROM lists so already
        want = [start, (end - start + 0xFFF) >> 12, 7] if LE else [0, 0, 0]
        self.assertEqual(words(uc, 0x80200500, 3), want)


class NtServices(unittest.TestCase):
    """The hook, run up to the layer, which keeps the services it was given."""

    VECTOR, STUB, TEXT, SERVICES = 0x80600000, 0x80601000, 0x80602000, 0x80200600
    GETENV, SETENV = 8, 11

    def setUp(self):
        uc = self.uc = machine()
        for page, size in ((0x16000000, 0x40000), (0x1FC00000, 0x80000)):
            uc.mem_map(page, size)
        uc.mem_write(0x1603000C, struct.pack(">I", 0x100000))
        # a segment `arcfw` whose layer keeps the services pointer: lui t0,0x8020; sw a0,0x600(t0); jr ra; nop
        body = struct.pack(E + "4I", 0x3C088020, 0xAD040600, 0x03E00008, 0)
        head = [0, 0, int.from_bytes(b"SHDR", "big"), 0x40 + len(body), 0, int.from_bytes(b"arcf", "big"), int.from_bytes(b"w\0", "big") << 16] + [0] * 9
        head[15] = -sum(head) & 0xFFFFFFFF
        uc.mem_write(0x1FC00000, struct.pack(">16I", *head) + body)
        self.asked = []
        for n in range(35):
            poke(uc, self.STUB + 8 * n, 0x03E00008, 0)
            poke(uc, self.VECTOR + 4 * n, self.STUB + 8 * n)
        poke(uc, 0x80001020, self.VECTOR)

        def getenv(uc, pc, *_):
            if pc & 0x1FFFFFFF == (self.STUB + 8 * 30) & 0x1FFFFFFF:
                name = self.string(get(uc, 4))
                self.asked.append(name)
                uc.mem_write(self.TEXT & 0x1FFFFFFF, b"v-" + name + b"\0")
                put(uc, 2, self.TEXT)

        uc.hook_add(unicorn.UC_HOOK_CODE, getenv)
        call(uc, "start_system", count=100000)
        # the structure is on run()'s stack, which the next call reuses
        self.services = words(uc, words(uc, self.SERVICES), 16)

    def string(self, at):
        return bytes(self.uc.mem_read(at & 0x1FFFFFFF, 64)).split(b"\0")[0]

    def service(self, n, *args):
        for i, a in enumerate(args):
            if isinstance(a, bytes):
                at = 0x80603000 + 64 * i
                self.uc.mem_write(at & 0x1FFFFFFF, a + b"\0")
                a = at
            put(self.uc, 4 + i, a)
        put(self.uc, 29, 0x80400000)
        put(self.uc, 31, 0x80500000)
        self.uc.emu_start(ext(self.services[n]), ext(0x80500000), count=100000)
        return get(self.uc, 2)


@unittest.skipUnless(LE, "NT starts on a little-endian CPU only")
class NtVariables(NtServices):
    """The layer's services keep NT's boot paths under their own names, beside the ones IRIX boots from."""

    def test_the_layer_reads_and_keeps_nt_s_boot_paths_apart(self):
        for name, stored in ((b"OSLoader", b"nt_OSLoader"), (b"SystemPartition", b"nt_SystemPartition"), (b"console", b"console")):
            self.assertEqual(self.string(self.service(self.GETENV, name)), b"v-" + stored)
            self.assertEqual(self.service(self.SETENV, name, b"x"), 0)
            # mode 2 keeps a name SGI's segment does not know
            self.assertEqual((words(self.uc, 0x80200408), bytes(self.uc.mem_read(0x20040C, 24)).split(b"\0")[0]), (2, stored))
        listed = [self.string(self.service(10, i)).split(b"=")[0] for i in range(self.service(9))]
        nt = [b"nt_" + n for n in (b"SystemPartition", b"OSLoader", b"OSLoadPartition", b"OSLoadFilename", b"OSLoadOptions")]
        self.assertEqual([n for n in listed if n.startswith((b"nt_", b"OS", b"System"))], nt)


@unittest.skipUnless(LE, "NT starts on a little-endian CPU only")
class NtDisks(NtServices):
    """Disks are read with the driver's own READ(10): the PROM's read path refuses one without an SGI volume header."""

    DISK, ADAPTER, UNIT, INFO = 0x80610000, 0x80611000, 0x80620000, 0x80630000
    DISK_COUNT, DISK_INFO, DISK_READ = 12, 13, 14

    def test_a_disk_is_opened_once_sized_by_the_drive_and_read_by_its_unit(self):
        uc, opened = self.uc, []
        poke(uc, self.DISK, 5, 0xF, 0, 0, 1)
        poke(uc, self.ADAPTER + 0x10, 0)
        poke(uc, 0x8106EF04, self.UNIT)
        poke(uc, self.UNIT + 0x31C, 2048)

        def arcs(uc, pc, *_):
            # each stub's first instruction only, not its delay slot
            n, slot = divmod((pc & 0x1FFFFFFF) - (self.STUB & 0x1FFFFFFF), 8)
            if slot:
                return
            if n == 9:
                put(uc, 2, 0)
            elif n == 10:
                put(uc, 2, self.DISK if get(uc, 4) == 0 else 0)
            elif n == 11:
                put(uc, 2, self.ADAPTER)
            elif n == 23:
                opened.append(self.string(get(uc, 4)))
                put(uc, 2, 0)

        uc.hook_add(unicorn.UC_HOOK_CODE, arcs, begin=ext(self.STUB), end=ext(self.STUB + 8 * 35))
        self.assertEqual([self.service(self.DISK_COUNT), self.service(self.DISK_COUNT)], [1, 1])
        self.assertEqual(opened, [b"dksc(0,1,10)"])
        self.assertEqual(self.service(self.DISK_INFO, 0, self.INFO), 0)
        self.assertEqual(words(uc, self.INFO, 6), [0, 1, 0, self.UNIT, 2048, 0x1234])
        self.assertEqual(self.service(self.DISK_READ, self.UNIT, 16, 0x80640000, 3), 0)
        self.assertEqual(words(uc, 0x80200420, 5), [self.UNIT, 0x80640000, 16, 3, 0x8105B5B8])


if __name__ == "__main__":
    unittest.main()
