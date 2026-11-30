"""Scenarios for the Indy and Indigo2 PROM rebuild's package y: 25 routines no slice runs (docs/research/specs/spec-ip24prom-y.md).

Routines that never return are cut where they loop by patching one word of both images with `jr ra`, so the run sees what the routine does until then.
"""
import random

from harness import Scenario, SENTINEL, STACK_TOP, Stub
from scenarios_ip24 import BUF, R32, RAM, RAMG, TESTS, add, mix, patch_word, seeded, test_text

JR_RA = 0x03E00008
SP0 = STACK_TOP - 0x1000
DEVB = 0xFFFFFFFFBFBE9000                      # a window of byte registers for the register test
ST_BYTE = 0xFFFFFFFFBFBD988B                   # the byte whose bit 1 the exception vector tests
ST_WORD = 0xFFFFFFFFBFBD9850
MCW0 = 0xFFFFFFFFBFBE002C
HAL_ST = 0xFFFFFFFFBFBD8010
PORT = 0xFFFFFFFFBFBD9833
CPUCTRL = 0xFFFFFFFFBFA00004


def rdev(seed):
    def dev(m, ea, w):
        k = m.state[ea] = m.state.get(ea, 0) + 1
        return mix(seed, ea + k * 0x1000003, w)
    return dev


DUMP_CP0 = {(14, 0): 0xFFFFFFFF9FC12345, (13, 0): 0x8, (4, 0): 0x123450, (8, 0): 0x7FFF0000, (2, 0): 0x1000, (3, 0): 0x2000, (10, 0): 0x4000}


def one(name, function, note, seed=1, **kw):
    kw.setdefault("ret_bits", 0)
    kw.setdefault("dev_default", rdev(seed))
    kw.setdefault("cp0", DUMP_CP0 if function in (0x0E40, 0x0F18, 0x0F20, 0x0F28) else {})
    add(Scenario(name="y." + name, function=function, note=note, **kw))


# 0x00e40, 0x00f18, 0x00f20, 0x00f28: the exception vector handlers and the register dump. The dump is cut after its first stores (0x00f58) or
# before its unaligned reads (0x1028), which the harness cannot model.
CUT_EARLY = patch_word(0x0F58, JR_RA)
CUT_LATE = patch_word(0x1028, JR_RA)
for fn, code in ((0x0E40, 1), (0x0F18, 2), (0x0F20, 3), (0x0F28, 4)):
    extra = {ST_BYTE: 0} if fn == 0x0E40 else {}
    one("dump_code_%d" % code, fn, "enters the dump with code %d; the code and 0xf1f1 go to the console word, then the exception registers" % code,
        patch=[CUT_EARLY], dev=extra, regs={"fp": 0})
    one("dump_code_%d_long" % code, fn, "the dump runs on to the third bus read", seed=code, patch=[CUT_LATE], dev=extra, regs={"fp": 0})
for i, fp in enumerate((SENTINEL, 0xFFFFFFFF9FC7FFF0)):
    one("dump_jump_to_fp.%d" % i, 0x0F28, "a nonzero fp is the target: the routine jumps there and clears fp", regs={"fp": fp}, ret_bits=R32)
one("general_exception_return", 0x0E40, "bit 1 of both status words set: 0xf3 goes to the byte and the exception returns",
    dev={ST_BYTE: 2, ST_WORD: 2})
for i, reads in enumerate(([0, 1], [0, 0, 0, 1], [8, 1], [0xFFFFFFFF, 1])):
    one("general_exception_poll.%d" % i, 0x0E40, "bit 1 of the second word clear: the bus registers are written and the control word is polled until bit 0 sets",
        seed=i, patch=[patch_word(0x0F08, JR_RA)], dev={ST_BYTE: 2, ST_WORD: 0, MCW0: reads})

# 0x015e8: the stop-and-blink loop, cut after one pass with the wait shortened
for i, n in enumerate((3, 1, 0x40)):
    one("blink_forever.%d" % i, 0x15E8, "Status is set, the byte is written and bit 4 of the word at 0xbfbd9870 toggles; one pass, wait of %d counts" % n,
        patch=[patch_word(0x1624, 0x3C0A0000), patch_word(0x1628, 0x354A0000 | n), patch_word(0x1638, JR_RA)])

# 0x01ee0: sets bit 9 of the controller word for ever, cut after one write
for i, v in enumerate((0, 0x3D402014, 0xFFFFFFFF, 0x200)):
    one("halt_with_cpuctrl_bit9.%d" % i, 0x1EE0, "the word read back from 0xbfa00004 is written with bit 9 set", dev={CPUCTRL: v}, patch=[patch_word(0x1F24, JR_RA)])

# 0x02884: two paths of the board-class note
for i, (r, a, b) in enumerate(((0, 1, 2), (1, 0xFFFFFFFF, 7), (5, 0, 0), (0xFFFFFFFF, 3, 4))):
    add(Scenario(name="y.note_board_class.%d" % i, function=0x2884, args=(a, b), ret_bits=R32, stubs={0x0C500: Stub(r, 0), 0x3CAC0: Stub(9, 2)},
                 note="a nonzero 0x0c500 prints with 33, zero with 25; the result is 0"))

# 0x02c60
for i, r in enumerate((0, 1, 3)):
    add(Scenario(name="y.report_and_arm.%d" % i, function=0x2C60, ret_bits=0, stubs={0x3EE0C: Stub(r, 0), 0x3CAC0: Stub(0, 1), 0x15AA0: Stub(0, 2), 0x42064: Stub(0, 2)},
                 note="the string is printed only when 0x3ee0c is zero; then two calls with constants"))

# 0x02d60 and 0x02e80: indirect register writes with a busy wait on bit 0 of the status word
for i, st in enumerate(([0], [1, 0], [1, 1, 1, 0], [0xFFFFFFFE, 1, 0, 1, 0], [1])):
    if st == [1]:
        continue
    one("audio_init_sequence.%d" % i, 0x2D60, "five index and data writes, each waiting for bit 0 of the status to clear", seed=i, dev={HAL_ST: st})
    one("audio_reset_pair.%d" % i, 0x2E80, "two index and data writes, each waiting for bit 0 of the status to clear", seed=i, dev={HAL_ST: st})
for n, pat in enumerate(([1, 1, 0] * 8, [1, 0] * 8, [0, 1, 1, 0] * 4)):
    one("audio_init_sequence.busy_each_wait.%d" % n, 0x2D60, "bit 0 set at the first read of each wait, so every wait loop runs", seed=n, dev={HAL_ST: pat})
    one("audio_reset_pair.busy_each_wait.%d" % n, 0x2E80, "bit 0 set at the first read of each wait, so every wait loop runs", seed=n, dev={HAL_ST: pat})

# 0x02f0c: a channel word built in the frame, whatever the frame held
for i, (a, f, c, old) in enumerate(((0x80100000, 0, 0, b"\x00\x00\x00\x00"), (0xFFFFFFFF, 1, 1, b"\xFF\xFF\xFF\xFF"), (0x1FFFFFFF, 3, 2, b"\xC0\x40\x80\x7F"),
                                    (0x12345678, 0x10, 0x3F, b"\x55\xAA\x55\xAA"), (0xA0000000, 0xFFFFFFFF, 4, b"\x00\xC0\xFF\x00"))):
    one("set_dma_channel.%d" % i, 0x2F0C, "the address and the byte-built word go to the channel's two registers", args=(a, f, c), seed=i,
        init=[(SP0 - 16 + 12, old)])

# 0x02ff4: a descriptor chain over buffers that cross pages
CH = BUF + 0x400
for i, (buf, n) in enumerate(((0x00100000, 0x100), (0x00100F00, 0x300), (0x00100000, 0x1000), (0x00100FFF, 0x2001), (0x00100234, 0x5000), (0x00100000, 0), (0x1FFFF000, 0x1001), (0xFFFFFFFF, 1))):
    add(Scenario(name="y.build_descriptor_chain.%d" % i, function=0x2FF4, args=(CH, buf, n), ram=RAM, fill=i + 1, ret_bits=R32, out=[(CH - 16, 16 * 8 + 16)],
                 note="one 16-byte descriptor per piece up to a page boundary; the last one flagged; a length of 0 touches the 16 bytes below the chain"))

# 0x032cc: the decoder, on real table copies from the image
SRC, DST, STATE = BUF + 0x100, BUF + 0x800, BUF + 0x40
ALLOC = (BUF + 0x2000, BUF + 0x3000)
for i, (n, idx, smp, seed) in enumerate(((0, 0, 0, 1), (2, 0, 0, 2), (1, 5, 100, 3), (7, 88, 32767, 4), (16, 0, -32768, 5), (33, 44, 1234, 6), (-3, 10, 0, 7), (64, 87, -20000, 8),
                                        (40, 30, 0, 9), (40, 0, 5, 10))):
    r = random.Random(seed)
    data = bytes(r.getrandbits(8) for _ in range(40))
    add(Scenario(name="y.adpcm_decode.%d" % i, function=0x32CC, args=(SRC, DST, n, STATE), ram=RAM, ret_bits=R32, real=(0x3DD10,),
                 init=[(SRC, data), (STATE, (smp & 0xFFFF).to_bytes(2, "big") + bytes([idx]))], out=[(DST, 4 * 80), (STATE, 4), (0xFFFFFFFFA874000C, 8)],
                 stubs={0x42CE0: Stub(lambda m, a: ALLOC[0] if a[0] == 356 else ALLOC[1], 1)}, budget=400000,
                 note="the two tables are allocated and copied, then each nibble moves the sample by its step and the step index by its code"))

# 0x03554 and 0x03650: a plain return and a word of flash
add(Scenario(name="y.nothing", function=0x3554, ret_bits=0, note="returns with no effect"))
add(Scenario(name="y.word_6db40", function=0x3650, ret_bits=R32, note="the word at 0x9fc6db40"))

# 0x03c34: poll the status byte, then send 8 and the caller's v1
for i, (reads, v1, n) in enumerate((([4], 0x5A, 0x8000), ([0, 0, 4], 0x11, 0x8000), ([0xFB], 0x22, 2), ([0xFF, 0], 0x33, 2), ([0, 4], 0xFFFFFFFFFFFFFF80, 0x8000))):
    add(Scenario(name="y.poll_status_byte.%d" % i, function=0x3C34, ret_bits=R32, regs={"v1": v1}, dev={PORT: reads}, budget=60000,
                 patch=[patch_word(0x3C3C, 0x34090000 | n)] if n != 0x8000 else [],
                 note="the byte is written 0 and read until bit 2 is set; then 8 and the caller's v1 are written; the pass count runs out otherwise"))

# 0x0477c: return through the uncached alias
for i, ra in enumerate((0xFFFFFFFF9FC7FFF0, 0xFFFFFFFFBFC7FFF0, 0x1FC7FFF0, 0xFFFFFFFF9FC7FFF0 | 0x20000000)):
    add(Scenario(name="y.return_uncached.%d" % i, function=0x477C, ret_bits=0, regs={"ra": ra}, note="the return address's segment bits are replaced by the uncached segment"))


# 0x04f30: the indexed byte registers, in a device window that can misbehave
class Banked:
    """Byte registers at DEVB: a selector at +0 picks the bank of the registers at +4, +8 and +12. `stuck` maps (offset, bank or None) to (and mask, or mask) on read."""

    def __init__(self, stuck=None):
        self.stuck = stuck or {}

    def read(self, m, ea, w):
        off = ea - DEVB
        sel = m.state.get("sel", 0)
        v = m.state.get((off, sel), 0xA5 ^ off)
        for key in ((off, sel), (off, None)):
            if key in self.stuck:
                z, o = self.stuck[key]
                v = v & z | o
        return v & 0xFF

    def write(self, m, ea, w, v):
        off = ea - DEVB
        if off == 0:
            m.state["sel"] = v & 0xFF
        else:
            m.state[(off, m.state.get("sel", 0))] = v & 0xFF


for name, stuck in (("clean", {}), ("high_bit_stuck", {(8, None): (0x7F, 0x80)}), ("bank_5_zero", {(8, 5): (0, 0)}),
                    ("byte_4_stuck_in_high_banks", {(4, s): (0xFE, 0x01) for s in range(128, 256)}), ("byte_12_bank_2", {(12, 2): (0x0F, 0x00)}),
                    ("all_stuck", {(4, None): (0, 0), (8, None): (0, 0), (12, None): (0, 0)})):
    dev = Banked(stuck)
    add(Scenario(name="y.register_pattern_test.%s" % name, function=0x4F30, args=(7, DEVB), ret_bits=R32, dev_default=dev.read, on_dev_write=dev.write, budget=300000,
                 note="patterns written and read back through each bank; the result counts the mismatches"))
dev = Banked({(8, None): (0x7F, 0x80)})
add(Scenario(name="y.padding_d_into_register_test", function=0x4F28, args=(7, DEVB), ret_bits=R32, dev_default=dev.read, on_dev_write=dev.write, budget=300000,
             note="two nops fall into the register test"))

# 0x065a0: two flag updates after a probe
for i, (r, h) in enumerate(((0, 0), (1, 0), (1, 2), (0xFFFFFFFF, 0x8000), (7, 0xFFFF), (3, 1))):
    add(Scenario(name="y.set_pending_flags.%d" % i, function=0x65A0, ram=RAMG, ret_bits=0, stubs={0x0CF58: Stub(r, 0)},
                 init=[(0xFFFFFFFFA8740C5C, h.to_bytes(2, "big")), (0xFFFFFFFFA8745AB0, b"\xEE" * 4)], out=[(0xFFFFFFFFA8740C5C, 2), (0xFFFFFFFFA8745AB0, 4)],
                 note="a nonzero 0x0cf58 sets the word to 1 and the halfword's bit 0, then clears its bit 1"))

# the padding routines: nops that run into the next routine
seeded("y.padding_a_into_2a50", 0x2A44, (0, 1, 2, 3, 4, 5), callees=(0x135D0, 0x15AA0, 0x3BC1C, 0x3E400, 0x403B0, 0x41F88, 0x42030, 0x420B0, 0x0CCF4), ram=RAMG, ret_bits=R32, budget=100000)
seeded("y.padding_e_into_6350", 0x6344, (0, 1, 2, 3), callees=(0x17520, 0x63C0, 0x8AF0), ram=RAMG, ret_bits=R32, budget=100000)
seeded("y.padding_f_into_63c0", 0x63B4, (0, 1, 2, 3), callees=(0x3CAC0, 0x3CC38, 0x3CE24, 0x3DBC8, 0x0ADF4), ram=RAMG, ret_bits=R32, budget=100000)
seeded("y.padding_c_into_power_on_tests", 0x482C, (0, 1, 2, 96), callees=TESTS,
       picks={0x3E400: (0, BUF, BUF + 0x10, BUF + 0x20, BUF + 0x30), 0x040B0: (0, 2, 3, 1), 0x08120: (0, 1, 0xFF, 0x100, 0xFFFF, 0x1000000), 0x04DF0: (0, 1), 0x06660: (0, 1),
              0x06B50: (0, 1), 0x1BEEC: (0, 1), 0x08230: (0, 1), 0x082D4: (0, 1), 0x08378: (0, 1), 0x0AFE4: (0, 1)},
       nargs={c: 2 for c in TESTS}, init=test_text, ret_bits=R32, budget=200000)
add(Scenario(name="y.padding_b_into_memory_test", function=0x4348, args=(BUF + 0x400, 0x1000), ram=RAM, ret_bits=R32, regs={"k1": SENTINEL}, stubs={0x03CD4: Stub(0, 3)},
             budget=400000, note="two nops fall into the memory test, which returns through k1"))
