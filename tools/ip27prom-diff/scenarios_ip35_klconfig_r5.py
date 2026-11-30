"""Package ip35-klconfig-r5 of the IP35 PROM rebuild: the board slot address routines, the console port record reader, the
component builders and four small routines in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; one that takes a pointer into the caller's frame logs through a view, because the frames differ.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word
from scenarios_ip35_klconfig_2 import chain, windows

KSEG = 0x9600000000000000
FLASH = 0xC00000001FC00000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def cstr(m, addr, n=40):
    raw = bytes(m.model.read(addr, n))
    return raw.split(b"\0")[0].hex()


# ---- 0x4a4d4: bit 1 of the word at +284 of the 64-byte entry the low three bits of the index select
for i, (idx, w) in enumerate([(0, 0), (0, 2), (1, 0xFFFFFFFD), (3, 0xFFFFFFFF), (7, 2), (8, 2), (9, 0), (0x1F, 3), (M64, 0x80000002), (5, 1), (6, 0x12345678)]):
    base = BUF + 0x2000
    entry = base + ((idx & 7) << 6) + 284
    add(Scenario(name="klconfig.entry_flag_bit_1.%d" % i, function=0x4A4D4, args=(base, idx), ram=RAM,
                 init=[(base + 284 + 64 * k, word(0x1111 * (k + 1))) for k in range(8)] + [(entry, word(w))],
                 note="bit 1 of the selected entry's word, the other entries untouched"))

# ---- 0x45440: the address nibble into the low four bits of the word at +36, bits 19 and 8:4 set
for k in range(16):
    for j, w in enumerate((0, 0xFFFFFFFF, 0x12345670, 0x8000000F, 0xA5A5A5A5)):
        rec = KSEG + (k << 24) + 0x100
        add(Scenario(name="klconfig.set_record_address_nibble_and_flags.%d.%d" % (k, j), function=0x45440, args=(rec,),
                     ram=[(rec - 0x100, rec + 0x100)], ret_bits=0, init=[(rec + 32, word(0x11111111) + word(w) + word(0x22222222))],
                     out=[(rec + 32, 12)], note="the address nibble replaces the low four bits and the flag bits are set"))

# ---- 0x45208: a bounded string copy
SRC = BUF + 0x1000
DST = BUF + 0x1400
for i, (text, n) in enumerate([(b"hello", 0), (b"hello", 1), (b"hello", 5), (b"hello", 6), (b"hello", 40), (b"", 4), (b"", 0), (b"ab", 2),
                               (b"ab", 3), (b"abcdefgh", 3), (b"x" * 31, 31), (b"x" * 40, 31), (b"a\0bc", 4), (b"\xff\x80", 9)]):
    add(Scenario(name="klconfig.copy_string_bounded.%d" % i, function=0x45208, args=(DST, SRC, n), ram=RAM,
                 init=[(SRC, text + b"\0" + b"Q" * 64), (DST, b"\xAA" * 64)], out=[(DST, 64)],
                 note="up to n bytes, the end mark copied and the copy stopped after it; the destination returned"))

# ---- 0x3915c: two numbers from a text
POOLS = {-30904: 0x1C840, -30896: 0x683B8, -30984: 0x45238}
TXT = BUF + 0x1000
O1 = BUF + 0x1800
O2 = BUF + 0x1810


def copy16(m, a):
    m.model.write(a[0], bytes(m.model.read(a[1], 16)))
    return a[0]


def number(m, a):
    raw = bytes(m.model.read(a[0], 20))
    n = 0
    for c in raw:
        if not 0x30 <= c <= 0x39:
            break
        n = n * 10 + c - 0x30
    return n


def colon(m, a):
    raw = bytes(m.model.read(a[0], 20))
    k = raw.find(bytes([a[1] & 0xFF]))
    z = raw.find(b"\0")
    return a[0] + k if k >= 0 and (z < 0 or k < z) else 0


for i, text in enumerate([b"6:12", b"<06:07", b"0:0", b"00", b"<<3", b"123456789012345678", b"", b"0010:0020", b"5:", b":5", b"007:008:9",
                          b"300:511", b"<", b"<0:", b"000:0007", b"1:2:3:4:5:6:7:8:9:10", b"12", b"<45"]):
    add(Scenario(name="klconfig.parse_number_pair.%d" % i, function=0x3915C, args=(TXT, O1, O2), ram=RAM, ret_bits=0,
                 regs={"gp": GP}, init=[(TXT, text + b"\0" + b"Z" * 40), (O1, b"\xAA"), (O2, b"\xBB")] + [(GP + s, dword(FLASH + off)) for s, off in POOLS.items()],
                 out=[(O1, 1), (O2, 1)],
                 stubs={0x1C840: Stub(ret=copy16, args=3, view=lambda m, a: (cstr(m, a[1]), a[2])),
                        0x683B8: Stub(ret=number, args=2, view=lambda m, a: (cstr(m, a[0]), a[1])),
                        0x45238: Stub(ret=colon, args=2, view=lambda m, a: (cstr(m, a[0]), a[1]))},
                 note="up to 15 characters copied, a leading < and leading zeros skipped, the number before and after the first colon, the first repeated with none"))

# ---- 0x44d7c, 0x44e8c, 0x450e4: the component builders
REC = BUF + 0x3000
NEW = BUF + 0x3200
POOL_PTR = 0x1122334455667788
gp_init = [(GP - 29032, dword(POOL_PTR))]
IDS = [(0, 0), (1, 0x5A), (5, 0xFF), (0x7F, 0x01), (3, 0x80)]


def builders(name, function, args_of, kinds):
    for i, (node, byte) in enumerate(IDS):
        for kind in kinds:
            for mode in ("ok", "no_record", "no_parent"):
                args = args_of(node, byte, kind)
                stubs = {0x54A90: Stub(ret=0 if mode == "no_record" else REC, args=1),
                         0x54494: Stub(ret=0 if mode == "no_parent" else NEW, args=2),
                         0x54568: Stub(ret=0x7000 + node, args=2),
                         0x680CC: Stub(ret=0, args=2),
                         0x44E7C: Stub(ret=lambda m, a: 0x1FF if a[1] & 1 else 0x2A, args=2), 0x44E84: Stub(ret=0x55, args=1)}
                add(Scenario(name="klconfig.%s.%d.%s.%s" % (name, i, kind, mode), function=function, args=args, ram=RAM + [(args[0] & ~0xFFF, (args[0] & ~0xFFF) + 0x2000)],
                             regs={"gp": GP}, init=gp_init + [(REC, b"\xCC" * 192), (NEW, b"\xDD" * 192), (args[0], struct.pack(">I", 0xF2345678 ^ node) + word(0xB5000000 | node << 20))],
                             out=[(REC, 192), (NEW, 192)], stubs=stubs,
                             note="a record taken, the parent record filled in and appended; a failed take or parent gives 0 and a warning"))


builders("build_graphics_component", 0x44D7C, lambda n, b, k: ((n << 33) | (b << 24) | 0xABCDEF,), ("a",))
builders("build_xthd_component", 0x44E8C, lambda n, b, k: ((n << 33) | (b << 24) | 0xABCDEF,), ("a",))
for i, (node, byte) in enumerate(IDS):
    frm = KSEG + (node << 33) + (byte << 24) + 0x100
    for kind in (0x1D, 0x1C, 0, 0xFF, 0x11D):
        for mode in ("ok", "no_record", "no_parent"):
            stubs = {0x54A90: Stub(ret=0 if mode == "no_record" else REC, args=1),
                     0x54494: Stub(ret=0 if mode == "no_parent" else NEW, args=2),
                     0x54568: Stub(ret=0x7000 + node, args=2), 0x680CC: Stub(ret=0, args=2)}
            add(Scenario(name="klconfig.build_class_8_component.%d.%x.%s" % (i, kind, mode), function=0x450E4, args=(frm, kind), ram=RAM + [(frm - 0x100, frm + 0x200)],
                         regs={"gp": GP}, init=gp_init + [(REC, b"\xCC" * 192), (NEW, b"\xDD" * 192), (frm + 4, word(0xA5000000 | node << 4 | i * 0x11000000))],
                         out=[(REC, 192), (NEW, 192)], stubs=stubs,
                         note="class 0x83 for kind 29 and 0x84 otherwise, the kind and address byte stored, the nibble from the word at +4"))

# ---- 0x2c7c0, 0x2c9a8: the address a flagged board slot names
SLOT0 = 0x6000


def make_key(top, mid, b39, f35, f37, low, r):
    return (top << 48) | (mid << 40) | (b39 << 39) | (f37 << 37) | (f35 << 35) | (low << 32) | r.getrandbits(32)


CASES = [
    ("empty", [], {}),
    ("no_kind", [(1, 0x10, 0x10), (1, 0x20, 0x10)], {}),
    ("no_flag", [(1, 0x70, 0), (1, 0x70, 0xEF)], {0: 1, 1: 1}),
    ("no_slot", [(1, 0x70, 0x10)], {0: None}),
    ("slot_clear", [(1, 0x70, 0x10), (1, 0x75, 0x10)], {0: 0, 1: 0}),
    ("first", [(1, 0x70, 0x10)], {0: 0x20}),
    ("second", [(1, 0x30, 0), (1, 0x70, 0x10), (1, 0x70, 0x10)], {1: 0x20, 2: 0x20}),
    ("after_clear", [(1, 0x70, 0x10), (1, 0x70, 0x10), (1, 0x71, 0x10)], {0: 0, 1: 0xFF, 2: 0x20}),
    ("mixed", [(3, 0x11, 0), (1, 0x70, 0x00), (1, 0x72, 0x10), (1, 0x70, 0xFF)], {2: 0, 3: 0x2F}),
]
FIELDS = [(0, 0, 0, 0, 0), (0xFFFF, 0xFF, 1, 3, 3, 7), (0x8001, 0x12, 1, 0, 0, 5), (0x7FFF, 0x80, 0, 1, 1, 2), (0x1234, 0x56, 1, 2, 3, 0),
          (0x0001, 0x00, 0, 3, 0, 7), (0xA5A5, 0xC3, 1, 0, 2, 3), (0x00FF, 0xFF, 0, 0, 3, 1), (0x4000, 0x01, 1, 0, 0, 1), (0xBEEF, 0x7E, 0, 2, 1, 4)]
for fn, kind, label in ((0x2C7C0, 41, "41"), (0x2C9A8, 6, "6")):
    for node in (0, 2):
        for ci, (cname, kinds, slotflags) in enumerate(CASES):
            for fi in range(len(FIELDS)) if cname in ("first", "second", "after_clear", "mixed") else (0,):
                r = random.Random(1000 * fn + 100 * node + 10 * ci + fi)
                top, mid, b39, f35, f37, *rest = FIELDS[fi]
                key = make_key(top, mid, b39, f35, f37, rest[0] if rest else 0, r)
                base = KSEG + (node << 33)
                init = chain(node, [(f4, c5, f9) for f4, c5, f9 in kinds], node * 7 + ci)
                slots = {}
                for idx, flag in slotflags.items():
                    if flag is None:
                        continue
                    s = base + SLOT0 + 0x40 * idx
                    slots[base + 0x4000 + 0x100 * idx] = s
                    init += [(s + 2, bytes([flag])), (s + 24, bytes([0x31 + idx])), (s + 32, bytes([0x92 - idx])), (s + 36, half(0xB000 | (idx << 12) | 0x55))]
                def find_slot(m, a, slots=slots):
                    return slots.get(a[0], 0)

                def config_key(m, a, key=key):
                    return key
                add(Scenario(name="klconfig.flagged_slot_%s_address.%d.%s.%d" % (label, node, cname, fi), function=fn, args=(node,),
                             ram=RAM + windows(node), init=init, real=(0x44B34,),
                             stubs={0x58A88: Stub(ret=find_slot, args=3), 0x47B04: Stub(ret=config_key, args=5), 0x6B5D0: Stub(ret=node, args=0)},
                             note="the first board of kind 0x70 with flag bit 4 and a slot of kind %s with bit 5 set gives its key's address; 0 with none" % label))
    # -1 names the local node
    for li, local in enumerate((0, 3, 0xFFFF, 0x12340001)):
        n = local & 0xFFFF
        n = n - 0x10000 if n & 0x8000 else n
        if n < 0:
            continue
        base = KSEG + (n << 33)
        s = base + SLOT0
        init = chain(n, [(1, 0x70, 0x10)], 5) + [(s + 2, bytes([0x20])), (s + 24, b"\x07"), (s + 32, b"\x09"), (s + 36, half(0x3000))]
        key = (0x1234 << 48) | (0x5A << 40) | (1 << 39) | (2 << 37) | (0 << 35) | (5 << 32) | 0x89ABCDEF
        add(Scenario(name="klconfig.flagged_slot_%s_address.local.%d" % (label, li), function=fn, args=(M64,), ram=RAM + windows(n), init=init, real=(0x44B34,),
                     stubs={0x58A88: Stub(ret=s, args=3), 0x47B04: Stub(ret=key, args=5), 0x6B5D0: Stub(ret=local, args=0)},
                     note="-1 names the local node, its low 16 bits signed"))

# ---- 0x2cb90: the console port record
NODES = [(0, 0, 0, 0), (1, 2, 1, 2), (3, 3, 4, 4), (0, 5, 6, 7)]
RECORD = bytes((0x31 * i + 7) & 0xFF for i in range(56))
for ni, (a, b, c, d) in enumerate(NODES):
    for mode in ("kind6", "kind41", "none", "empty6", "empty41"):
        for fi, (f1, f2) in enumerate(((0, 0), (1 << 49, 1 << 48), (1 << 49, 0), (0, 1 << 48), (M64, M64))):
            if fi > 1 and ni > 0:
                continue
            base = lambda n: KSEG + (n << 33)
            init = [(GP - 31496, dword(0x0102030405060708)), (GP - 31480, dword(0x1112131415161718))]
            ta, tc = 0x3000, 0x3400
            init += [(base(a) + 0x2000 + 72, dword(ta)), (base(c) + 0x2000 + 72, dword(tc)), (base(b) + ta + 16, word(0x8000 + 0x100 * ni + 0x10 if ni != 3 else 0x7FFF0000))]

            def get_record(m, a_, mode=mode):
                m.model.write(a_[2], RECORD if mode in ("kind6", "kind41") else b"\0" * 56)
                return 0

            def clear56(m, a_):
                m.model.write(a_[0], b"\0" * 56)
                return 0

            board6 = {"kind6": 0x1A000, "empty6": 0x1A000}.get(mode, 0)
            board41 = {"kind41": 0x1B000, "empty41": 0x1B000}.get(mode, 0)
            locals_ = [a, b, c, d, a, b]
            add(Scenario(name="klconfig.read_console_port_record.%d.%s.%d" % (ni, mode, fi), function=0x2CB90, ret_bits=0,
                         ram=RAM + windows(a, b, c, d), regs={"gp": GP}, init=init,
                         stubs={0x6B5D0: Stub(ret=locals_, args=0), 0x64198: Stub(ret=clear56, args=2, view=lambda m, a_: (a_[1],)),
                                0x2C9A8: Stub(ret=board6, args=1), 0x2C7C0: Stub(ret=board41, args=1),
                                0x3A20: Stub(ret=[f1, f2], args=0),
                                0x4223C: Stub(ret=get_record, args=6, view=lambda m, a_: (a_[0], a_[1], a_[3], a_[4], a_[5])),
                                0x680CC: Stub(ret=0, args=1), 0x64BE8: Stub(ret=0, args=3, view=lambda m, a_: (a_[0], bytes(m.model.read(a_[1], 56)).hex(), a_[2])),
                                0x668B0: Stub(ret=0, args=1), 0x66810: Stub(ret=0, args=1), 0x697BC: Stub(ret=0, args=1), 0x3C9AC: Stub(ret=0, args=1)},
                         note="the destination from the tables of four node reads, the record read for the kind 6 slot else the kind 41 slot, copied and set up; a warning for an empty record or no slot"))
