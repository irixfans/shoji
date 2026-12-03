"""Seeded scenarios for 0x4ee80, 0x559cc, 0x55f48, 0x56e5c, 0x573dc and 0x58ac4.

The partition vote gets a table of 512-byte records and scripted callees; the memory configuration swap runs on scripted register
reads; the bank digit scan, the link power-fail workaround and the flag setter run with scripted callees, one scenario per branch;
the result text lookup reads SGI's own table."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios_ip27_unknown_h1 import BLK, HEADLESS, table
from scenarios_nw05 import seq

NEG1 = M64
MD_CONFIG = 0x9200_0000_01A0_0018


# ---- 0x4ee80: vote for a partition id ----
def vote(tag, listed, recs, found, note):
    def lister(r):
        def run(m, args):
            m.model.write(args[2], b"".join(struct.pack(">i", v) for v in listed))
            return 0
        return run

    def words(m, args):
        return (args[0], tuple(struct.unpack(">%di" % args[0], m.model.read(args[1], 4 * args[0]))))

    def init(r, a):
        out = table(r, BLK, recs)
        out += [(BLK + 512 * i + 40, bytes([d["part"]])) for i, d in enumerate(recs)]
        return out

    fuzz("ip27unkh2.fn_4ee80.vote_partition_id." + tag, 0x4EE80, 1, lambda r: (BLK, 2),
         {0x46E08: ("callrng", 3, lister), 0x3D4B4: ("callrngview", 2, lambda r: seq(found), words)},
         init=init, ret_bits=64, noise=False, note=note)


REC = [dict(part=4), dict(part=4), dict(part=9), dict(part=4, flags=HEADLESS), dict(part=9), dict(part=0x83)]
vote("nothing", [-1] * 6, REC, [1], "an empty list: -1 without a vote")
vote("only_headless", [3, -1, -1, -1, -1, -1], REC, [1], "one entry with bit 16 set keeps none: -1")
vote("first_wins", [0, 1, 2, -1, -1, -1], REC, [1], "the first kept entry's id wins; its comparison list is 1, 1, 0")
vote("second_wins", [2, -1, 0, 3, 5, 1], REC, [0, 1], "the second entry wins after the first fails; headless entries and holes are dropped")
vote("no_majority", [0, 2, 4, 5, -1, -1], REC, [0], "no vote ever wins: -1 after every entry has been tried")
vote("negative", [5, -1, -1, -1, -1, -1], REC, [1], "an id with bit 7 set comes back sign-extended")


# ---- 0x559cc: the memory configuration's bank fields ----
for k, (nasid, v, word) in enumerate(((0, 2, 0), (1, 0, 0xFFFF_FFFF_FFFF_FFFF), (5, 3, 0x0000_0003_0123_4567),
                                      (0x1F, 1, 0x1234_5678_9ABC_DEF0), (2, 2, 0x0000_0001_0000_0A5C))):
    fuzz("ip27unkh2.fn_559cc.swap_bank_size_fields.%d" % k, 0x559CC, 1, lambda r, n=nasid, x=v: (n, x), {},
         dev=lambda r, a, n=nasid, w=word: {MD_CONFIG + (n << 32): w}, ret_bits=0, noise=False,
         note="bits 33:32 are replaced by the argument and the four adjacent pairs of 3-bit fields swap")


# ---- 0x55f48: the disabled bank digits ----
def digits(tag, found, note):
    fuzz("ip27unkh2.fn_55f48.disabled_banks_word." + tag, 0x55F48, 1, lambda r: (FZ + 0x100,),
         {0x5566C: ("callrng", 2, lambda r: seq(found))}, ret_bits=64, noise=False, note=note)


digits("none", [0] * 8, "no digit found: zero, and bit 0 stays clear")
digits("all", [FZ + 0x100] * 8, "every digit found: bits 8:0 all set")
digits("first", [0x1234] + [0] * 7, "digit 0 only: bits 1 and 0")
digits("last", [0] * 7 + [0x1234], "digit 7 only: bits 8 and 0")
digits("mixed", [0, 7, 0, 0x99, 0, 0, 5, 0], "digits 1, 3 and 6: bits 2, 4, 7 and 0")


# ---- 0x56e5c: the link power-fail workaround ----
HUB_MACHINE = 0x9000_0000_1000_0090
NI_DIAG = 0x9200_0000_0160_0110
NI_STATUS = 0x9200_0000_0160_0008


def pfail(tag, kind, reads, note, machine=1, diag=0x0F0F, noise=False):
    """`reads` is what each call of the block read leaves: (code, word) in call order."""
    def read_stub(r):
        key = object()

        def run(m, args):
            k = m.state[key] = m.state.get(key, 0) + 1
            code, word = reads[min(k, len(reads)) - 1]
            m.model.write(args[3], struct.pack(">Q", word))
            return code
        return run

    fuzz("ip27unkh2.fn_56e5c.llp_pfail_workaround." + tag, 0x56E5C, 1, lambda r: (kind,),
         {0x45BC: (1, "z"), 0x53954: ("callrng", 4, read_stub), 0x5390C: (4, "z"), 0x57844: "printf"},
         dev=lambda r, a: {HUB_MACHINE: machine, NI_DIAG: diag}, ret_bits=0, noise=noise, note=note)


pfail("read_fails", 8, [(NEG1, 0)], "the first read fails: the message and nothing else")
pfail("zero_old_machine", 8, [(0, 0x30)], "nibble 0 and a zero machine word: only the delay and the clear-on-read register", machine=0)
pfail("zero_set", 8, [(0, 0xF0)], "nibble 0: bit 12 of the diagnostic parameters is set for kind 8 and 2 goes to the status register")
pfail("zero_clear", 3, [(0, 0x20)], "nibble 0 with another kind: bit 12 is cleared", diag=0xFFFF)
pfail("other_nibble", 8, [(0, 0x12)], "a nibble that is neither 0 nor 1: delay only")
pfail("one_peer_ready", 8, [(0, 0x31), (0, 0x41), (0, 0x2000), (0, 0x2000), (0, 0x5500), (0, 0x5500)],
      "nibble 1 and the peer's nibble 1: both devices' registers 48 get the 0x7000 field, then register 8 gets 14 on both")
pfail("one_peer_ready_clear", 2, [(0, 0x1), (0, 0x1), (0, 0xFFFF), (0, 0xFFFF), (0, 0xFFFF), (0, 0xFFFF)],
      "the same with the field cleared for another kind")
pfail("one_peer_other", 8, [(0, 0x1), (0, 0x2), (0, 0x1234)], "the peer's nibble is not 1: only the local device is written")
pfail("one_peer_fails", 5, [(0, 0x1), (NEG1, 0x1), (0, 0x8765)], "a failed peer read counts as nibble 0 whatever it left")


# ---- 0x573dc: the two discovery option bits of the flags register ----
for v in (0, 1, 2, 3, 0xFC, 0x5):
    fuzz("ip27unkh2.fn_573dc.set_discovery_flags.%d" % v, 0x573DC, 1, lambda r, x=v: (x,),
         {0x3F80: (0, "a"), 0x3F74: (1, "z")}, ret_bits=0, noise=False,
         note="each of bits 0 and 1 sets or clears bits 49 and 48 of what the flags register read back")


# ---- 0x58ac4: the text for a result code ----
for code in (0, 1, 17, 142, 253, 254, 255, 166, 256, M64 - 0xFF, 28):
    fuzz("ip27unkh2.fn_58ac4.error_code_text.%d" % (code & 0xFFFF), 0x58AC4, 1, lambda r, c=code: (c,), {}, ret_bits=64, noise=False,
         note="the first entry with the code byte, SGI's unknown text when none has it (also for 166 just past the table and for wider values)")
