"""Unicorn parity tests for crates/prom-unpack across O32 and N64, big- and little-endian.

Set PROM_UNPACK_DIR (holding {mips,mipsel}-r4000.{bin,syms} and {mips64,mips64el}-r10000.{bin,syms})
and SHOJI_PACK_BIN (compiled tools/shoji-pack binary) to run the MIPS assembly suite.
"""
import lzma
import os
import struct
import subprocess
import tempfile
import unittest
from pathlib import Path

BIN_DIR = os.environ.get("PROM_UNPACK_DIR")
PACK_BIN = os.environ.get("SHOJI_PACK_BIN")
TARGETS = (
    ("mips-r4000", False, False),
    ("mipsel-r4000", False, True),
    ("mips64-r10000", True, False),
    ("mips64el-r10000", True, True),
)


def swap32(data):
    return b"".join(data[i : i + 4][::-1] for i in range(0, len(data), 4))


def swizzle(data, lane_xor):
    if lane_xor == 0:
        return data
    pad = (-len(data)) % (lane_xor + 1)
    src = data + bytes(pad)
    out = bytearray(len(src))
    for i, b in enumerate(src):
        out[i ^ lane_xor] = b
    return bytes(out)


def parse_syms(path):
    out = {}
    for line in Path(path).read_text().splitlines():
        parts = line.split()
        if len(parts) >= 3:
            out[parts[-1]] = int(parts[0], 16)
    return out


class _RefEnc:
    """Minimal SHJP v1 range encoder used to synthesize deterministic all-flag test vectors."""

    def __init__(self, rate):
        self.low = 0
        self.range = 0xFFFFFFFF
        self.cache = 0
        self.cache_size = 1
        self.rate = rate
        self.out = bytearray()

    def _shift(self):
        if self.low < 0xFF000000 or (self.low >> 32) != 0:
            temp = self.cache
            carry = (self.low >> 32) & 0xFF
            while True:
                self.out.append((temp + carry) & 0xFF)
                temp = 0xFF
                self.cache_size -= 1
                if self.cache_size == 0:
                    break
            self.cache = (self.low >> 24) & 0xFF
        self.cache_size += 1
        self.low = (self.low << 8) & 0xFFFFFFFF

    def bit(self, probs, idx, b):
        p = probs[idx]
        bound = (self.range >> 11) * p
        if b == 0:
            self.range = bound
            probs[idx] = p + ((2048 - p) >> self.rate)
        else:
            self.low += bound
            self.range -= bound
            probs[idx] = p - (p >> self.rate)
        if self.range < 0x01000000:
            self.range <<= 8
            self._shift()

    def direct(self, val, bits):
        for i in range(bits - 1, -1, -1):
            self.range >>= 1
            if (val >> i) & 1:
                self.low += self.range
            if self.range < 0x01000000:
                self.range <<= 8
                self._shift()

    def tree(self, probs, base, bits, sym):
        m = 1
        for i in range(bits - 1, -1, -1):
            b = (sym >> i) & 1
            self.bit(probs, base + m, b)
            m = (m << 1) | b

    def tree_rev(self, probs, base, bits, sym):
        m = 1
        for i in range(bits):
            b = (sym >> i) & 1
            self.bit(probs, base + m, b)
            m = (m << 1) | b

    def finish(self):
        for _ in range(5):
            self._shift()
        return bytes(self.out)


def synth_shjp_all_flags(preset_bytes, rate=4):
    """Synthesize a valid SHJP v1 stream exercising prev_op, configurable rate (1/16 or 1/32),
    far-delta slots (including >=58 direct+align), ordinary match, short rep0, rep1..rep3, and matched literals."""
    operands = bytes((i & 7) | ((i & 3) << 3) | ((i & 7) << 5) for i in range(256))
    prev_op = bytes(i & 7 for i in range(64))
    probs = [1024] * (1860 + 0x300 * 28)
    enc = _RefEnc(rate=rate)
    buf = bytearray(preset_bytes)
    pos = len(buf)
    state = 0
    reps = [0, 0, 0, 0]
    anchor = 0

    def lit_tree_base(p):
        lane = p & 3
        if lane == 0:
            prev_c = prev_op[buf[p - 4] >> 2] if p >= 4 else 0
            idx = prev_c & 7
        else:
            lbl = operands[buf[p & ~3]]
            if lane == 1:
                idx = 8 + (lbl & 7)
            elif lane == 2:
                idx = 16 + ((lbl >> 3) & 3)
            else:
                idx = 20 + (lbl >> 5)
        return 1860 + idx * 0x300

    def emit_lit(byte):
        nonlocal pos, state
        ps = pos & 3
        enc.bit(probs, state * 16 + ps, 0)
        base = lit_tree_base(pos)
        if state < 7:
            sym = 1
            for i in range(7, -1, -1):
                b = (byte >> i) & 1
                enc.bit(probs, base + sym, b)
                sym = (sym << 1) | b
        else:
            mb = buf[pos - reps[0] - 1]
            offs = 0x100
            sym = 1
            for i in range(7, -1, -1):
                mb_bit = (mb >> i) & 1
                b = (byte >> i) & 1
                enc.bit(probs, base + offs + (mb_bit * offs) + sym, b)
                sym = (sym << 1) | b
                if mb_bit != b:
                    offs = 0
        buf.append(byte)
        pos += 1
        state = 0 if state < 4 else (state - 3 if state < 10 else state - 6)

    def emit_len(coder_base, ps, length):
        lv = length - 2
        if lv < 8:
            enc.bit(probs, coder_base, 0)
            enc.tree(probs, coder_base + 2 + ps * 8, 3, lv)
        elif lv < 16:
            enc.bit(probs, coder_base, 1)
            enc.bit(probs, coder_base + 1, 0)
            enc.tree(probs, coder_base + 130 + ps * 8, 3, lv - 8)
        else:
            enc.bit(probs, coder_base, 1)
            enc.bit(probs, coder_base + 1, 1)
            enc.tree(probs, coder_base + 258, 8, lv - 16)

    def emit_dist(dist, length, use_far=False):
        nonlocal anchor
        enc_val = dist
        if use_far:
            delta = (dist - anchor) // 4
            enc_val = (delta << 1) if delta >= 0 else ((-delta << 1) - 1)
        if enc_val < 4:
            slot = enc_val
        else:
            bits = enc_val.bit_length() - 1
            slot = (bits << 1) + ((enc_val >> (bits - 1)) & 1)
        raw_slot = (slot + 44) if use_far else slot
        enc.tree(probs, 432 + min(length - 2, 3) * 64, 6, raw_slot)
        if slot >= 4:
            footer = (slot >> 1) - 1
            base_d = (2 | (slot & 1)) << footer
            rem = enc_val - base_d
            if slot < 14:
                enc.tree_rev(probs, 688 + base_d - slot - 1, footer, rem)
            else:
                enc.direct(rem >> 4, footer - 4)
                enc.tree_rev(probs, 816, 4, rem & 15)
        if dist >= 8192:
            anchor = dist

    def emit_match(dist, length, use_far=False):
        nonlocal pos, state
        ps = pos & 3
        enc.bit(probs, state * 16 + ps, 1)
        enc.bit(probs, 192 + state, 0)
        reps[3], reps[2], reps[1], reps[0] = reps[2], reps[1], reps[0], dist
        emit_len(832, ps, length)
        state = 7 if state < 7 else 10
        emit_dist(dist, length, use_far=use_far)
        for _ in range(length):
            buf.append(buf[pos - dist - 1])
            pos += 1

    def emit_short_rep0():
        nonlocal pos, state
        ps = pos & 3
        enc.bit(probs, state * 16 + ps, 1)
        enc.bit(probs, 192 + state, 1)
        enc.bit(probs, 204 + state, 0)
        enc.bit(probs, 240 + state * 16 + ps, 0)
        state = 9 if state < 7 else 11
        buf.append(buf[pos - reps[0] - 1])
        pos += 1

    def emit_rep(idx, length):
        nonlocal pos, state
        ps = pos & 3
        enc.bit(probs, state * 16 + ps, 1)
        enc.bit(probs, 192 + state, 1)
        if idx == 0:
            enc.bit(probs, 204 + state, 0)
            enc.bit(probs, 240 + state * 16 + ps, 1)
        else:
            enc.bit(probs, 204 + state, 1)
            if idx == 1:
                enc.bit(probs, 216 + state, 0)
                d = reps[1]
            elif idx == 2:
                enc.bit(probs, 216 + state, 1)
                enc.bit(probs, 228 + state, 0)
                d = reps[2]
                reps[2] = reps[1]
            else:
                enc.bit(probs, 216 + state, 1)
                enc.bit(probs, 228 + state, 1)
                d = reps[3]
                reps[3] = reps[2]
                reps[2] = reps[1]
            reps[1] = reps[0]
            reps[0] = d
        emit_len(1346, ps, length)
        state = 8 if state < 7 else 11
        for _ in range(length):
            buf.append(buf[pos - reps[0] - 1])
            pos += 1

    # Exercise all 4 literal lanes, far anchor setup, far-delta (+12, -20, and +1200 hitting slot 62 direct+align), reps 0..3, matched literals.
    for b in b"\x3c\x04\xbf\xc0\x24\x84\x00\x10":
        emit_lit(b)
    emit_match(9000, 12, use_far=False)          # sets anchor = 9000 (>= 8192)
    emit_lit(0x8C)                               # matched literal (state >= 7)
    emit_lit(0x82)
    emit_match(9012, 8, use_far=True)            # far-delta +3 words (+12 B, spec_pos)
    emit_match(10212, 6, use_far=True)           # far-delta +300 words (+1200 B, raw slot 62 -> direct+align)
    emit_match(10192, 18, use_far=True)          # far-delta -5 words (-20 B), long len >= 16
    emit_match(12, 5, use_far=False)             # near match
    emit_short_rep0()                            # short rep0
    emit_rep(0, 6)
    emit_rep(1, 10)                              # mid len (8..15)
    emit_rep(2, 4)
    emit_rep(3, 7)
    for b in b"\x00\x00\x00\x00\x03\xe0\x00\x08":
        emit_lit(b)
    flags = (1 if rate == 4 else 0) | 2 | 4
    stream = bytes([1, flags, 1]) + operands + prev_op + enc.finish()
    return stream, bytes(buf[len(preset_bytes) :])


def synth_bad_dist_streams():
    """Valid-header LZMA1 streams whose first match or short-rep0 references a distance >= pos."""
    # Case 1: 1 literal (pos=1), then match with dist=4 >= pos=1 -> hits .Lcopy_match .Lfail.
    probs = [1024] * (1860 + 0x300 * 8)
    enc = _RefEnc(rate=5)
    enc.bit(probs, 0, 0)                         # literal at pos=0, state=0
    sym = 1
    for i in range(7, -1, -1):
        b = (0x41 >> i) & 1
        enc.bit(probs, 1860 + sym, b)
        sym = (sym << 1) | b
    enc.bit(probs, 1, 1)                         # is_match at pos=1, state=0
    enc.bit(probs, 192, 0)                       # ordinary match
    enc.bit(probs, 832, 0)                       # len low
    enc.tree(probs, 832 + 2 + 8, 3, 0)           # len = 2
    enc.tree(probs, 432, 6, 4)                   # slot=4 -> base_d=4 (dist=4 >= pos=1)
    enc.tree_rev(probs, 688 + 4 - 4 - 1, 1, 0)
    bad_match = enc.finish()

    # Case 2: short rep0 at pos=0 (rep0=0 >= pos=0) -> hits .Lis_rep .Lfail.
    probs2 = [1024] * (1860 + 0x300 * 8)
    enc2 = _RefEnc(rate=5)
    enc2.bit(probs2, 0, 1)                       # is_match
    enc2.bit(probs2, 192, 1)                     # is_rep
    enc2.bit(probs2, 204, 0)                     # rep0
    enc2.bit(probs2, 240, 0)                     # short rep0
    bad_rep = enc2.finish()
    return bad_match, bad_rep


def run_uc(bin_path, sym_path, fn_name, is64, little, args_words, mem_setup, out_addr, out_len, expect_rc=0, max_insns=60_000_000):
    from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, mips_const as mc

    code = Path(bin_path).read_bytes()
    syms = parse_syms(sym_path)
    mode = UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if little else UC_MODE_BIG_ENDIAN)
    mu = Uc(UC_ARCH_MIPS, mode)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_R4000)
    mu.mem_map(0x00000000, 0x01000000)
    kseg0 = 0xFFFFFFFF80000000
    mu.mem_write(0x00010000, code)
    for pa, data in mem_setup:
        mu.mem_write(pa, data)
    fmt = ("<" if little else ">") + ("Q" if is64 else "I")
    args_pa = 0x00008000
    mask = (1 << 64) - 1 if is64 else 0xFFFFFFFF
    mu.mem_write(args_pa, b"".join(struct.pack(fmt, w & mask) for w in args_words))
    sp = kseg0 + 0x0000F000
    ra = kseg0 + 0x00000100
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    mu.reg_write(mc.UC_MIPS_REG_SP, sp)
    mu.reg_write(mc.UC_MIPS_REG_RA, ra)
    mu.reg_write(mc.UC_MIPS_REG_A0, kseg0 + args_pa)
    sregs = (
        mc.UC_MIPS_REG_S0, mc.UC_MIPS_REG_S1, mc.UC_MIPS_REG_S2, mc.UC_MIPS_REG_S3,
        mc.UC_MIPS_REG_S4, mc.UC_MIPS_REG_S5, mc.UC_MIPS_REG_S6, mc.UC_MIPS_REG_S7, mc.UC_MIPS_REG_FP,
    )
    sent = [(0x1111222233330000 if is64 else 0x11110000) + i for i in range(len(sregs))]
    for r, v in zip(sregs, sent):
        mu.reg_write(r, v)
    start_pc = 0xFFFFFFFF00000000 | (syms[fn_name] & 0xFFFFFFFF)
    mu.emu_start(start_pc, ra, count=max_insns)
    assert mu.reg_read(mc.UC_MIPS_REG_PC) == ra, f"{fn_name} did not return"
    rc = mu.reg_read(mc.UC_MIPS_REG_V0) & 0xFFFFFFFF
    want_rc = expect_rc & 0xFFFFFFFF
    assert rc == want_rc, f"{fn_name} rc={rc:#x}, want {want_rc:#x}"
    assert mu.reg_read(mc.UC_MIPS_REG_SP) == sp, "SP clobbered"
    for r, v in zip(sregs, sent):
        got_r = mu.reg_read(r) if is64 else (mu.reg_read(r) & 0xFFFFFFFF)
        assert got_r == v, f"callee-saved reg clobbered: got {got_r:#x}, want {v:#x}"
    return bytes(mu.mem_read(out_addr, out_len)) if out_len else b"", mu


@unittest.skipUnless(BIN_DIR and PACK_BIN, "PROM_UNPACK_DIR and SHOJI_PACK_BIN not set")
class PromUnpackMipsTests(unittest.TestCase):
    def _bin(self, name):
        return Path(BIN_DIR) / f"{name}.bin", Path(BIN_DIR) / f"{name}.syms"

    def test_word_identity_between_big_and_little_endian(self):
        for be_name, le_name in (("mips-r4000", "mipsel-r4000"), ("mips64-r10000", "mips64el-r10000")):
            be = (Path(BIN_DIR) / f"{be_name}.bin").read_bytes()
            le = (Path(BIN_DIR) / f"{le_name}.bin").read_bytes()
            self.assertEqual(be, swap32(le), f"{be_name} != swap32({le_name})")

    def test_plain_lzma1_ring_lane_xor_and_tick_on_all_four_targets(self):
        raw = bytes(((i * 37 + (i >> 3) * 13) & 0xFF) for i in range(24576))
        f = [{"id": lzma.FILTER_LZMA1, "lc": 1, "lp": 2, "pb": 2, "dict_size": 1 << 14}]
        stream = lzma.compress(raw, format=lzma.FORMAT_RAW, filters=f)
        for name, is64, little in TARGETS:
            with self.subTest(target=name):
                bpath, spath = self._bin(name)
                base = 0xFFFFFFFF80000000 if is64 else 0x80000000
                lane_xor = 7 if is64 else 3
                sw_in = swizzle(stream, lane_xor)
                in_pa, out_pa, probs_pa, tick_pa, cnt_pa = 0x100000, 0x200000, 0x400000, 0x004000, 0x005000
                # Tick callback: increment counter at 0($a0), then clobber every caller-saved register ($1..$15, $24..$25).
                clobber = [0x34005A5A | (r << 16) for r in (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 24, 25)]
                tick_words = [0x8C880000, 0x25080001, 0xAC880000, *clobber, 0x03E00008, 0x00000000]
                tick_code = struct.pack(("<" if little else ">") + f"{len(tick_words)}I", *tick_words)
                args = [
                    base + in_pa, base + in_pa + len(stream), base + out_pa, len(raw),
                    base + probs_pa, 0, 0x3FFF, lane_xor, 0, base + tick_pa, base + cnt_pa,
                ]
                ring_out, mu = run_uc(
                    bpath, spath, "shjp_decode_mips", is64, little, args,
                    [(in_pa, sw_in), (tick_pa, tick_code), (cnt_pa, bytes(4))],
                    out_pa, 0x4000,
                )
                # Final 16 KiB of 24 KiB output wrapped into ring[0..0x4000].
                want_ring = bytearray(0x4000)
                for idx, val in enumerate(raw):
                    want_ring[idx & 0x3FFF] = val
                self.assertEqual(ring_out, bytes(want_ring))
                ticks = struct.unpack("<I" if little else ">I", bytes(mu.mem_read(cnt_pa, 4)))[0]
                self.assertEqual(ticks, 6)

    def test_shjp_all_flags_preset_and_shoji_pack_round_trip(self):
        preset = bytes(((i * 19 + (i >> 5) * 7) & 0xFF) for i in range(12288))
        shjp_fast, want_fast = synth_shjp_all_flags(preset, rate=4)
        shjp_slow, want_slow = synth_shjp_all_flags(preset, rate=5)

        # Also encode synthetic MIPS code where operand distributions depend on opcode, so shoji-pack picks SHJP v1.
        with tempfile.TemporaryDirectory() as td:
            p = Path(td)
            mips = bytearray()
            x = 0x13579BDF
            for _ in range(8192):
                x = (x * 1664525 + 1013904223) & 0xFFFFFFFF
                kind = (x >> 24) & 7
                r1 = (x >> 16) & 31
                imm = (x >> 8) & 0xFF
                if kind == 0:      # lui $r, 0x8000..0x8003
                    w = (0x3C << 26) | (r1 << 16) | (0x8000 | (imm & 3))
                elif kind == 1:    # lw/sw $r, small_off($sp)
                    w = (0x8F << 24) | ((0xA0 | (r1 & 0x1F)) << 16) | ((imm & 0x3F) << 2)
                elif kind == 2:    # jal 0x8001xxxx
                    w = 0x0C004000 | ((x >> 10) & 0x0FFF)
                elif kind == 3:    # addiu $r, $r, -4..+4
                    w = (0x24 << 24) | ((r1 & 7) << 21) | ((r1 & 7) << 16) | ((0xFFF8 + (imm & 15)) & 0xFFFF)
                elif kind == 4:    # addu/or/and/subu (SPECIAL: funct in low byte)
                    w = ((r1 & 7) << 21) | (((imm >> 3) & 7) << 16) | ((imm & 7) << 11) | (0x21 + (imm & 3))
                elif kind == 5:    # beq/bne with small signed branch target
                    w = ((0x10 + (imm & 4)) << 24) | ((r1 & 7) << 21) | ((imm & 0x1F) + 1)
                elif kind == 6:    # lbu/sb off($a0..$a3)
                    w = ((0x90 + (imm & 4)) << 24) | ((4 + (r1 & 3)) << 21) | ((r1 & 15) << 16) | (imm & 0x1F)
                else:              # sll/srl small shift
                    w = ((r1 & 15) << 16) | ((r1 & 15) << 11) | ((imm & 15) << 6) | ((imm & 1) << 1)
                mips.extend(struct.pack(">I", w))
            (p / "in.bin").write_bytes(mips)
            subprocess.check_call([PACK_BIN, "encode", str(p / "in.bin"), str(p / "out.shjp"), "--fast"], stdout=subprocess.DEVNULL)
            packed = (p / "out.shjp").read_bytes()
            self.assertEqual(packed[0], 1, "expected shoji-pack to pick SHJP v1")

        for name, is64, little in TARGETS:
            with self.subTest(target=name):
                bpath, spath = self._bin(name)
                base = 0xFFFFFFFF80000000 if is64 else 0x80000000
                mask = (1 << 64) - 1 if is64 else 0xFFFFFFFF
                in_pa, out_pa, probs_pa = 0x100000, 0x200000, 0x400000
                for shjp_vec, want_vec in ((shjp_fast, want_fast), (shjp_slow, want_slow)):
                    args = [
                        base + in_pa, base + in_pa + len(shjp_vec), base + out_pa, len(preset) + len(want_vec),
                        base + probs_pa, len(preset), mask, 0, 0, 0, 0,
                    ]
                    got, _ = run_uc(
                        bpath, spath, "shjp_decode_mips", is64, little, args,
                        [(in_pa, shjp_vec), (out_pa, preset)],
                        out_pa + len(preset), len(want_vec),
                    )
                    self.assertEqual(got, want_vec)

                args2 = [
                    base + in_pa, base + in_pa + len(packed), base + out_pa, len(mips),
                    base + probs_pa, 0, mask, 0, 0, 0, 0,
                ]
                got2, _ = run_uc(
                    bpath, spath, "shjp_decode_mips", is64, little, args2,
                    [(in_pa, packed)], out_pa, len(mips),
                )
                self.assertEqual(got2, bytes(mips))

    def test_jbig_and_chime_with_base_and_lane_xor(self):
        # Non-byte-aligned 37x19 bitmap (row_bytes=5).
        w, h, rb = 37, 19, 5
        jbig_raw = bytearray(h * rb)
        for y in range(h):
            for x in range(w):
                if ((x ^ y) & 3) == 0 or (x + y) % 7 == 0:
                    jbig_raw[y * rb + (x >> 3)] |= 1 << (7 - (x & 7))
        chime_base = bytes((i * 7) & 0xFF for i in range(512))
        chime_target = bytes(((i * 7) ^ ((i // 4) & 0x0F) ^ (((i // 8) & 0x0F) << 4)) & 0xFF for i in range(512))

        with tempfile.TemporaryDirectory() as td:
            p = Path(td)
            (p / "j.raw").write_bytes(jbig_raw)
            out = subprocess.check_output([PACK_BIN, "jbig", str(p / "j.raw"), str(p / "j.bin"), str(w), str(h), str(rb)], text=True)
            rate = 3 if "rate=1/8" in out else (4 if "rate=1/16" in out else 5)
            jstream = (p / "j.bin").read_bytes()
            (p / "cb.bin").write_bytes(chime_base)
            (p / "ct.bin").write_bytes(chime_target)
            subprocess.check_call([PACK_BIN, "chime", str(p / "ct.bin"), str(p / "c.bin"), "--base", str(p / "cb.bin")], stdout=subprocess.DEVNULL)
            cstream = (p / "c.bin").read_bytes()

        for name, is64, little in TARGETS:
            with self.subTest(target=name):
                bpath, spath = self._bin(name)
                base = 0xFFFFFFFF80000000 if is64 else 0x80000000
                lane_xor = 7 if is64 else 3
                in_pa, out_pa, probs_pa = 0x100000, 0x200000, 0x400000
                jargs = [base + in_pa, base + in_pa + len(jstream), lane_xor, base + out_pa, w, h, rb, rate, base + probs_pa]
                got_j, _ = run_uc(bpath, spath, "shjp_jbig_mips", is64, little, jargs, [(in_pa, swizzle(jstream, lane_xor))], out_pa, len(jbig_raw))
                self.assertEqual(got_j, bytes(jbig_raw))

                cargs = [base + in_pa, base + in_pa + len(cstream), lane_xor, base + out_pa, len(chime_target), base + probs_pa]
                got_c, _ = run_uc(
                    bpath, spath, "shjp_chime_mips", is64, little, cargs,
                    [(in_pa, swizzle(cstream, lane_xor)), (out_pa, chime_base)], out_pa, len(chime_target),
                )
                self.assertEqual(got_c, chime_target)

    def test_fail_closed_error_paths(self):
        raw = bytes(((i * 37 + (i >> 3) * 13) & 0xFF) for i in range(4096))
        f = [{"id": lzma.FILTER_LZMA1, "lc": 1, "lp": 2, "pb": 2, "dict_size": 1 << 14}]
        lzma_mid = lzma.compress(raw, format=lzma.FORMAT_RAW, filters=f)
        lzma_mid = lzma_mid[: len(lzma_mid) // 2]
        preset = bytes(((i * 19) & 0xFF) for i in range(12288))
        shjp_full, want_full = synth_shjp_all_flags(preset, rate=4)
        shjp_mid = shjp_full[: 323 + (len(shjp_full) - 323) // 2]
        bad_match, bad_rep = synth_bad_dist_streams()
        for name, is64, little in (("mips-r4000", False, False), ("mips64el-r10000", True, True)):
            with self.subTest(target=name):
                bpath, spath = self._bin(name)
                base = 0xFFFFFFFF80000000 if is64 else 0x80000000
                mask = (1 << 64) - 1 if is64 else 0xFFFFFFFF
                in_pa, out_pa, probs_pa = 0x100000, 0x200000, 0x400000
                cases = [
                    ("unknown_mode", bytes([2, 0, 0, 0, 0, 0]), 16, 0, probs_pa),
                    ("unknown_flag", bytes([1, 8, 0, 0, 0, 0]), 16, 0, probs_pa),
                    ("truncated_lzma_hdr", bytes([0, 0, 0]), 64, 0, probs_pa),
                    ("truncated_shjp_hdr", bytes([1, 0, 0]) + bytes(40), 64, 0, probs_pa),
                    ("truncated_lzma_mid", lzma_mid, len(raw), 0, probs_pa),
                    ("truncated_shjp_mid", shjp_mid, len(preset) + len(want_full), len(preset), probs_pa),
                    ("bad_dist_match", bad_match, 16, 0, probs_pa),
                    ("bad_dist_short_rep", bad_rep, 16, 0, probs_pa),
                    ("misaligned_probs", bytes([0, 0, 0, 0, 0, 0]), 16, 0, probs_pa + 1),
                    ("preset_gt_limit", bytes([0, 0, 0, 0, 0, 0]), 8, 16, probs_pa),
                    ("empty_input", b"", 16, 0, probs_pa),
                ]
                for label, payload, limit, p_len, ppa in cases:
                    with self.subTest(case=label):
                        args = [base + in_pa, base + in_pa + len(payload), base + out_pa, limit, base + ppa, p_len, mask, 0, 0, 0, 0]
                        mem = [(in_pa, payload)] + ([(out_pa, preset)] if p_len else [])
                        run_uc(bpath, spath, "shjp_decode_mips", is64, little, args, mem, 0, 0, expect_rc=-1)
                # Truncated JBIG and chime fail closed too.
                run_uc(bpath, spath, "shjp_jbig_mips", is64, little, [base + in_pa, base + in_pa + 3, 0, base + out_pa, 16, 8, 2, 4, base + probs_pa], [(in_pa, b"\0\0\0")], 0, 0, expect_rc=-1)
                run_uc(bpath, spath, "shjp_chime_mips", is64, little, [base + in_pa, base + in_pa + 3, 0, base + out_pa, 16, base + probs_pa], [(in_pa, b"\0\0\0")], 0, 0, expect_rc=-1)


if __name__ == "__main__":
    unittest.main()
