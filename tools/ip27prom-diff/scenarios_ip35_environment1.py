"""Package environment-1 of the IP35 PROM rebuild: the PROM log and its flash windows, the error texts and the field copies in
ip35/prom/src/environment.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees are
stubs; the two error text routines jump into SGI's own text snippets, which run as they are.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word

FLASH = 0xC000_0000_1FC0_0000
POOL = FLASH + 0x76FA8
LOW = FLASH + 0x6EFA8
HIGH = FLASH + 0x7EFA8


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


OBJ = BUF + 0x1000
TEXT = BUF + 0x2000
OUT = BUF + 0x3000


def obj_words(**kw):
    """The log record words the routines read, by their offsets: w152=..., w160=..."""
    return [(OBJ + int(k[1:]), word(v)) for k, v in kw.items()]


# ---- 0x125fc, 0x33190, 0x1edd0: error texts; the table entries are SGI's own text snippets, stubbed so only the jump is compared
SNIPPETS = {a: Stub(ret=0x1000 + k, args=0) for k, a in enumerate((0x1265C, 0x1267C, 0x1269C, 0x126BC, 0x126DC, 0x126FC, 0x1271C, 0x1273C,
                                                                  0x331F0, 0x33210, 0x33230, 0x3324C, 0x3326C, 0x3328C, 0x332AC, 0x332CC, 0x332EC, 0x3330C, 0x3332C, 0x3334C))}
for i, code in enumerate([0, -1, -2, -3, -4, -5, -6, -7, -8, 1, 2, M64 >> 1, 1 << 63, M64 - 30, 100]):
    add(Scenario(name="env.flash_error_text.%d" % i, function=0x125FC, args=(code & M64,), stubs=SNIPPETS, note="the text of codes -7 to 0 through the table; any other code the undefined text"))
for i, code in enumerate([0, -1, -2, -3, -4, -5, -6, -7, -8, -9, -10, -11, -12, 1, 5, M64 >> 1, 1 << 63, M64 - 40]):
    add(Scenario(name="env.promlog_error_text.%d" % i, function=0x33190, args=(code & M64,), stubs=SNIPPETS, note="the text of codes -11 to 0 through the table; any other code the unknown text"))
for i, code in enumerate((0, 5, M64, 1 << 63)):
    add(Scenario(name="env.flash_error_text_of.%d" % i, function=0x1EDD0, args=(code,), stubs={0x125FC: Stub(ret=0x7000 + i, args=1)},
                 note="0x125fc on the code, whose answer is returned"))

# ---- 0x131d4: the windows rotate and the side flips
for i, (w160, w164, w168, w172, w176, w180) in enumerate([(0, 1, 2, 3, 4, 5), (1, 0x100, 0x200, 0x300, 0x400, 0x500), (0, M64 & 0xFFFFFFFF, 0, 1, 0x80000000, 7),
                                                           (5, 0x11111111, 0x22222222, 0x33333333, 0x44444444, 0x55555555), (0xFFFFFFFF, 9, 8, 7, 6, 5), (2, 0, 0, 0, 0, 0)]):
    add(Scenario(name="env.swap_log_windows.%d" % i, function=0x131D4, args=(OBJ,), ram=RAM, ret_bits=0,
                 init=obj_words(w160=w160, w164=w164, w168=w168, w172=w172, w176=w176, w180=w180), out=[(OBJ + 152, 40)],
                 note="the windows rotate through +164 to +180 and the word at +160 becomes 1 minus itself"))

# ---- 0x13160: one header written, an error printed with the flash text
for i, (r, w152, idx) in enumerate([(0, 0x20, 0), (7, 0x20, 1), (-1, 0x20, 1), (-6, 5, 0xFFFF), (-3, 0xFFFF, 3), (1 << 40, 0, 2), (-(1 << 40), 7, M64 & 0xFFFFFFFF)]):
    add(Scenario(name="env.write_log_header.%d" % i, function=0x13160, args=(OBJ, idx, BUF + 0x500), ram=RAM, init=obj_words(w152=w152),
                 stubs={0x1ED30: Stub(ret=r & M64, args=4), 0x1EDD0: Stub(ret=0x5550 + i, args=1), 0x680CC: Stub(ret=0, args=3)},
                 note="the address is the word at +152 plus the index shifted left 16; a negative answer prints the index and the text and gives -1"))

# ---- 0x1c410: copy the field after the name
TEXTS = [b"name=value;next=2\0", b"name=\0", b"name=;x\0", b"name:abc\0", b"name=a;b;c\0", b"name\0", b"name=;\0"]
for i, (txt, found) in enumerate([(t, f) for t in TEXTS for f in (True, False)]):
    hit = TEXT + 4 if found else 0
    add(Scenario(name="env.copy_field_value.%d" % i, function=0x1C410, args=(TEXT, BUF + 0x700, OUT), ram=RAM,
                 init=[(TEXT, b"xxxx" + txt), (OUT, b"\x77" * 32)], out=[(OUT, 32)],
                 stubs={0x62F48: Stub(ret=hit, args=2), 0x675A0: Stub(ret=4, args=1)},
                 note="the field after the name and one separator, up to a semicolon or the end; 1 when the name is found, else 0 and out untouched"))

# ---- 0x6dac: the text after Serial: in a node's variable record
SER = [b"Serial:ABC123;tail\0", b"Serial:;x\0", b"Serial:0123456789012345678901;\0"]
cases = [(0, 0), (0x123456, 1), (0x2468 << 33 | 0x1000, 1), ((0x7F << 33) | 0x10, 0), (1 << 40 | 0x1FFFFFFFF, 1), ((5 << 33) + 0xFFFFFFFFFF, 1)]
n = 0
for node_addr, name_given in cases:
    for j, txt in enumerate(SER):
        for outcome in ("copy", "no_name", "no_key"):
            if outcome == "no_name" and not name_given:
                continue
            node, addr = node_addr & ~0x1FFFFFFFF, node_addr & 0x1FFFFFFFF
            first = ([TEXT + 0x40, TEXT] if name_given else [TEXT]) if outcome != "no_name" else [0]
            if outcome == "no_key":
                first = [TEXT + 0x40, 0] if name_given else [0]
            n += 1
            add(Scenario(name="env.read_serial_field.%d" % n, function=0x6DAC, args=(node, addr, OUT, BUF + 0x800), ram=RAM,
                         init=[(TEXT, txt), (OUT, b"\x55" * 40), (BUF + 0x800, b"nm\0")], out=[(OUT, 40)],
                         stubs={0x667F0: Stub(ret=name_given, args=2), 0x62F48: Stub(ret=first, args=2), 0x675A0: Stub(ret=7, args=1)},
                         note="1 for a zero address; else with a name the search narrows to it first; the text after Serial: up to the semicolon is copied and terminated"))


# ---- 0x13738: step the cursor back to an entry of the wanted kind
def reads(script):
    """0x13d8c: each call gives the scripted result and kind word, and moves the cursor if the entry says so."""
    def f(m, a):
        i = m.state.get("rd", 0)
        m.state["rd"] = i + 1
        r, kind, cur = script[min(i, len(script) - 1)]
        m.model.write(a[0] + 184, word(kind << 28))
        if cur is not None:
            m.model.write(a[0] + 180, word(cur))
        return r & M64
    return f


rng = random.Random(7)
n = 0
for kind in (3, 98, 5, 1, 0):
    for w164, w168, w172, w176, w180 in [(0x1000, 0x2000, 0x3000, 0x4000, 0x3800), (0x1000, 0x2000, 0x3000, 0x4000, 0x1800), (0x1000, 0x2000, 0x3000, 0x4000, 0x3000),
                                          (0x1000, 0x2000, 0x3000, 0x4000, 0x1000), (0x1000, 0x2000, 0x3000, 0x4000, 0x4000), (0x1000, 0x2000, 0x3000, 0x4000, 0x2FC0),
                                          (0x1000, 0x2000, 0x3000, 0x4000, 0x3040), (0x1000, 0x2000, 0x3000, 0x4000, 0x2F00)]:
        for script in ([(0, kind, None)], [(0, 7, None), (0, kind, None)], [(0, 7, None), (-9, 7, None)], [(-3, 0, None)], [(0, 7, None), (0, 7, 0x1000 + 64), (0, kind, None)]):
            n += 1
            add(Scenario(name="env.find_previous_log_entry.%d" % n, function=0x13738, args=(OBJ, kind), ram=RAM,
                         init=obj_words(w164=w164, w168=w168, w172=w172, w176=w176, w180=w180) + [(OBJ + 184, word(0))], out=[(OBJ + 164, 24)],
                         stubs={0x13D8C: Stub(ret=reads(script), args=3)},
                         note="the cursor steps back 64 bytes per read until the entry kind matches, kind 98 stops after one, a window start gives -4, a read error is returned"))


# ---- 0x134d8: start the log
def headers(h0, h1, r0=0, r1=0):
    """0x1320c: the scripted header (magic, count) written to the buffer; the first call is header 0."""
    def f(m, a):
        magic, count = (h0, h1)[a[1] & 1]
        m.model.write(a[2] + 16, word(magic) + word(1) + word(count))
        return (r0, r1)[a[1] & 1] & M64
    return f


MAGIC = 0x504C4F49
buf_view = lambda m, a: (a[0], a[1], m.model.read(a[2], 28))
for i, (h0, h1, r0, r1, erase, wr, d1, d2) in enumerate([
        ((MAGIC, 5), (MAGIC, 9), 0, 0, 0, 0, 0, 0), ((MAGIC, 9), (MAGIC, 5), 0, 0, 0, 0, 0, 0), ((MAGIC, 7), (MAGIC, 7), 0, 0, 0, 0, 0, 0),
        ((MAGIC, 5), (0, 9), 0, 0, 0, 0, 0, 0), ((0, 5), (MAGIC, 9), 0, 0, 0, 0, 0, 0), ((0, 5), (0, 9), 0, 0, 0, 0, 0, 0),
        ((MAGIC, 0xFFFFFFFF), (MAGIC, 0), 0, 0, 0, 0, 0, 0), ((MAGIC, 5), (MAGIC, 9), -4, 0, 0, 0, 0, 0), ((MAGIC, 5), (MAGIC, 9), 0, -6, 0, 0, 0, 0),
        ((MAGIC, 5), (MAGIC, 9), 0, 0, -1, 0, 0, 0), ((MAGIC, 5), (MAGIC, 9), 0, 0, -7, 0, 0, 0), ((MAGIC, 5), (MAGIC, 9), 0, 0, 0, -3, 0, 0)]):
    for flag_zero in (False,):
        for w152 in (3, 31, 0, 30):
            add(Scenario(name="env.promlog_start.%d.%d" % (i, w152), function=0x134D8, args=(OBJ, 1), ram=RAM,
                         init=obj_words(w152=w152, w160=1, w164=0x4000), out=[(OBJ + 160, 28)],
                         stubs={0x1320C: Stub(ret=headers(h0, h1, r0, r1), args=3, view=lambda m, a: a[:2]),
                                0x58948: Stub(ret=lambda m, a: m.model.write(a[0], bytes([a[1] & 255]) * a[2]) or 0, args=3, view=lambda m, a: a[1:3]),
                                0x1ED4C: Stub(ret=erase & M64, args=2), 0x1EDD0: Stub(ret=0x3330, args=1), 0x680CC: Stub(ret=0, args=2),
                                0x13280: Stub(ret=0, args=1, view=lambda m, a: a[:1]), 0x13160: Stub(ret=wr & M64, args=3, view=buf_view)},
                         note="the header with the larger count among those with the magic, erased and rewritten as the first window; failures returned or printed"))
for i, (r1, r2) in enumerate([(0, 0), (0, 5), (-4, 0), (-4, 9), (1 << 40, -2)]):
    add(Scenario(name="env.promlog_start.compact.%d" % i, function=0x134D8, args=(OBJ, 0), ram=RAM,
                 stubs={0x14108: Stub(ret=[r1 & M64, r2 & M64], args=1)}, note="flag zero compacts twice, stopping at the first failure"))

# ---- 0x14960: ask, then open the log record
for i, (flags, node, answer, got, opened) in enumerate([
        (0, 3, b"y", 1, 0), (1, 3, b"Y", 1, 0), (4, 7, b"y", 1, 0), (5, 0x12345, b"y", 1, -5), (1, 0, b"n", 1, 0), (0, 0, b"y", 0, 0), (4, 0xFFFF8000, b"Y", 1, 0),
        (0, 9, b"\0", 1, 0), (5, 2, b"yes", 1, 0), (4, 1 << 40, b"y", 1, -1), (0, 0x7FFF, b"X", 1, 0), (1, 0x8000, b"y", 1, 0)]):
    def answerer(answer=answer, got=got):
        def f(m, a):
            m.model.write(a[0], answer + b"\0")
            return got
        return f

    def printed(m, a):
        return a[:2] if a[0] == POOL + 12776 else a[:1]

    add(Scenario(name="env.clear_logs.%d" % i, function=0x14960, args=(0x77, flags), ret_bits=0,
                 stubs={0x3D28C: Stub(ret=node, args=1), 0x6B5D0: Stub(ret=node, args=0), 0x680CC: Stub(ret=0, args=2, view=printed),
                        0x67DC8: Stub(ret=answerer(), args=4, view=lambda m, a: a[1:4]), 0x3336C: Stub(ret=opened & M64, args=3, view=lambda m, a: a[1:3])},
                 note="the prompt, the answer, and for y or Y the record opened in mode 5 or 20 for the node halfword; anything else aborts"))
