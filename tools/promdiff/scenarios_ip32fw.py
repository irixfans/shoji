"""Scenarios for the O2 firmware rebuild (`run.py --machine ip32fw`): its routines against SGI's 4.18 firmware segment.

Inputs are synthetic. The segment runs from RAM at 0x81000000, and the rebuild keeps SGI's chunk addresses but not its function
layout, so each scenario runs SGI's routine and the rebuild's item the address map names for it (o2image.py). Buffers live outside
the image, at BUF, since the rebuild's data is not where SGI's is.
"""
import struct

from harness import Scenario, Stub

ALL = []

BUF = 0xFFFFFFFF80200000
RAM = [(BUF, BUF + 0x10000)]


def add(scn):
    ALL.append(scn)
    return scn


def pattern(n, salt=0):
    return bytes((i * 7 + 3 + salt) & 0xFF for i in range(n))


# ---- memmove(src, dst, n): the copy in either direction, aligned or not, in words or bytes

for nm, s, d, n in (("none", 0, 0x200, 0), ("same-place", 0x100, 0x100, 64), ("aligned", 0, 0x200, 100), ("short", 0, 0x200, 15),
                    ("sixteen", 0, 0x200, 16), ("both-misaligned-alike", 1, 0x201, 100), ("misaligned-differently", 1, 0x202, 100),
                    ("forward-overlap", 0, 0x20, 100), ("backward-overlap", 0x20, 0, 100), ("forward-overlap-misaligned", 1, 0x23, 100),
                    ("backward-overlap-misaligned", 0x23, 1, 100), ("long", 0, 0x800, 1024), ("one-byte", 3, 0x203, 1)):
    add(Scenario(name="memmove." + nm, function=0x40AE0, args=(BUF + s, BUF + d, n), ram=RAM, init=[(BUF, pattern(0x1000))], out=[(BUF, 0x1000)],
                 ret_bits=0, note="a copy that takes the word loop, the byte loop or the backward copy by overlap and alignment"))

# ---- memset_zero(dst, n)

for nm, d, n in (("none", 0x100, 0), ("one", 0x101, 1), ("eleven", 0x100, 11), ("twelve", 0x100, 12), ("misaligned-thirteen", 0x101, 13),
                 ("a-block", 0x100, 32), ("a-block-and-tail", 0x103, 71), ("long", 0x102, 300)):
    add(Scenario(name="memset_zero." + nm, function=0x40D28, args=(BUF + d, n), ram=RAM, init=[(BUF, b"\xAA" * 0x1000)], out=[(BUF, 0x1000)],
                 ret_bits=0, note="the word and byte loops over each alignment and length"))

# ---- the case-insensitive comparisons and the upper-casing they use

TO_UPPER = 0x45FE0
for nm, c in (("lower", ord("q")), ("upper", ord("Q")), ("digit", ord("7")), ("nul", 0), ("a", ord("a")), ("z", ord("z")), ("brace", ord("{")),
              ("at", ord("@")), ("high", 0xE9), ("max", 0xFF), ("del", 0x7F)):
    add(Scenario(name="to_upper_via_table." + nm, function=TO_UPPER, args=(c,), ret_bits=32, note="a letter becomes upper case, anything else is returned as it is"))

STRINGS = BUF + 0x400
PAIRS = (("equal", b"Hello", b"Hello"), ("equal-ignoring-case", b"HeLLo World", b"hEllO wORLD"), ("empty", b"", b""), ("first-empty", b"", b"a"),
         ("second-empty", b"a", b""), ("prefix", b"abc", b"abcd"), ("longer", b"abcd", b"abc"), ("less", b"abc", b"abd"), ("greater", b"Abe", b"abd"),
         ("high-bytes", b"\xe9a", b"\xc9A"), ("high-bit-order", b"\x80", b"a"), ("differs-in-case-only-at-a-symbol", b"a[", b"a{"))
for nm, a, b in PAIRS:
    init = [(STRINGS, a + b"\0"), (STRINGS + 0x100, b + b"\0")]
    add(Scenario(name="strcasecmp." + nm, function=0x46014, args=(STRINGS, STRINGS + 0x100), ram=RAM, init=init, ret_bits=32, real=(TO_UPPER,),
                 note="the signed difference of the first pair that differs once upper-cased"))
    for n in (0, 2, 5, 40):
        add(Scenario(name="strncasecmp.%s.%d" % (nm, n), function=0x460C0, args=(STRINGS, STRINGS + 0x100, n), ram=RAM, init=init, ret_bits=32,
                     real=(TO_UPPER,), note="the same, over at most n bytes"))



# ---- setjmp and longjmp: the 13-word buffer and the return through it

JMP = BUF + 0x2000
add(Scenario(name="setjmp.saves-the-registers", function=0x464C0, args=(JMP,), ram=RAM, out=[(JMP, 52)], ret_bits=32,
             regs={25: 0xFFFFFFFF80123450, 30: 0xFFFFFFFF80654320}, note="return address, sp, fp, s0 to s7, fp again and t9, in word order"))

STACK_WORD = 0x80EFC000                   # a sp inside the run's stack
LONGJMP_BUF = struct.pack(">13I", 0x8105FFF0, STACK_WORD, 0x80ABCDE0, *(0x80000100 + i for i in range(8)), 0x80ABCDE0, 0x80123450)
for nm, val in (("a-value", 5), ("zero-gives-one", 0), ("negative", 0xFFFFFFFF)):
    add(Scenario(name="longjmp." + nm, function=0x464FC, args=(JMP, val), ram=RAM, init=[(JMP, LONGJMP_BUF)], ret_bits=32,
                 note="the saved registers come back and the saved return address is taken with the value, or 1 for 0"))

# ---- add_64(a, b, out): the sum of two big-endian word pairs. SGI's returns whether the signed sum overflowed; the rebuild's compiled code
# leaves no result, since all four of its callers ignore it, so only the stores are compared.

PAIRS64 = BUF + 0x2100
for nm, a, b in (("small", (0, 1), (0, 2)), ("carry", (0, 0xFFFFFFFF), (0, 1)), ("carry-into-the-sign", (0x7FFFFFFF, 0xFFFFFFFF), (0, 1)),
                 ("positive-overflow", (0x7FFFFFFF, 0), (0x7FFFFFFF, 0)), ("negative-overflow", (0x80000000, 0), (0x80000000, 0)),
                 ("opposite-signs", (0x80000000, 0), (0x7FFFFFFF, 0xFFFFFFFF)), ("both-negative", (0xFFFFFFFF, 0xFFFFFFFF), (0xFFFFFFFF, 0xFFFFFFFF)),
                 ("low-words-wrap-twice", (0, 0x80000000), (0, 0x80000000))):
    init = [(PAIRS64, struct.pack(">II", *a)), (PAIRS64 + 8, struct.pack(">II", *b)), (PAIRS64 + 0x10, b"\xEE" * 8)]
    add(Scenario(name="add_64." + nm, function=0x3E620, args=(PAIRS64, PAIRS64 + 8, PAIRS64 + 0x10), ram=RAM, init=init, out=[(PAIRS64, 0x18)], ret_bits=0,
                 note="the 64-bit sum and the overflow flag"))
add(Scenario(name="add_64.result-over-the-first", function=0x3E620, args=(PAIRS64, PAIRS64 + 8, PAIRS64), ram=RAM, out=[(PAIRS64, 0x10)], ret_bits=0,
             init=[(PAIRS64, struct.pack(">II", 1, 0xFFFFFFFF)), (PAIRS64 + 8, struct.pack(">II", 0, 1))]))
add(Scenario(name="add_64.result-over-the-second", function=0x3E620, args=(PAIRS64, PAIRS64 + 8, PAIRS64 + 8), ram=RAM, out=[(PAIRS64, 0x10)], ret_bits=0,
             init=[(PAIRS64, struct.pack(">II", 1, 0xFFFFFFFF)), (PAIRS64 + 8, struct.pack(">II", 0, 1))]))


# ---- the string table: 1136 bytes, 47 pointer slots, storage from 188, free pointer at 1128, count at 1132. The compiler tied the rebuild's
# routines to the environment table's static, so each side holds the table at its own address (ours_init) and the pointers in it are
# compared as offsets into it (rebase).

ENV = "env_core::ENV_TABLE"
TAB_SIZE = 1136
TAB = BUF + 0x1000
STRTAB = {"set": 0x3AA94, "find": 0x3AB0C, "get": 0x3AC18, "delete": 0x3ACD4, "add": 0x3ADD0}
PRINTF = 0x442DC
NAME_AT, VALUE_AT, OUT_AT = BUF + 0x400, BUF + 0x500, BUF + 0x600
REAL = (STRTAB["find"], STRTAB["add"], STRTAB["delete"], 0x460C0, TO_UPPER)


def table(base, entries, junk=0):
    """A string table at `base` (a 32-bit address) holding `entries` as NAME=VALUE text; `junk` bytes of dead text sit before the live strings."""
    t = bytearray(TAB_SIZE)
    at = 188 + junk
    t[188:188 + junk] = b"x" * junk
    for i, e in enumerate(entries):
        struct.pack_into(">I", t, 4 * i, (base + at) & 0xFFFFFFFF)
        t[at:at + len(e) + 1] = e + b"\0"
        at += len(e) + 1
    struct.pack_into(">I", t, 1128, (base + at) & 0xFFFFFFFF)
    struct.pack_into(">I", t, 1132, len(entries))
    return bytes(t)


def cstr(m, a):
    """The NUL-terminated text at `a`, so a message is logged by its words and not by where each image keeps it."""
    out = bytearray()
    while len(out) < 64 and (b := m.model.read(a + len(out), 1)) != b"\0":
        out += b
    return bytes(out)


MSG = Stub(ret=0, args=1, name="printf_console", view=lambda m, a: (cstr(m, a[0]),))

BASE = [b"PATH=/bin", b"console=d", b"Eaddr=08:00:69:00:00:01", b"OSLoadOptions=auto"]
FULL = [b"V%d=%d" % (i, i * 7) for i in range(46)]


def strtab(name, fn, args, entries, note, junk=0, strings=(), ret=32, **kw):
    """`fn` over a table of `entries`: the strings the arguments point to sit at NAME_AT and VALUE_AT, and the table and the name buffer are compared after.
    The compiler tied the rebuild's `strtab_find` to the static, so it takes no table argument; the others do."""
    args = tuple(TAB if a == "t" else a for a in args)
    own = (lambda p: tuple(a for a in args if a != TAB)) if fn == "find" else (lambda p: tuple(p.sym(ENV) if a == TAB else a for a in args))
    init = [(NAME_AT, strings[0] + b"\0"), (VALUE_AT, (strings[1] if len(strings) > 1 else b"") + b"\0"), (OUT_AT, b"\xAA" * 96)]
    add(Scenario(name="strtab_%s.%s" % (fn, name), function=STRTAB[fn], args=args, ram=RAM, init=init + [(TAB, table(TAB & 0xFFFFFFFF, entries, junk))],
                 ours_init=lambda p: init + [(p.sym(ENV), table(p.sym(ENV) & 0xFFFFFFFF, entries, junk))],
                 ours_args=own,
                 out=[(TAB, TAB_SIZE), (OUT_AT, 96)], ours_out=lambda p: [(p.sym(ENV), TAB_SIZE), (OUT_AT, 96)],
                 rebase=((ENV, TAB & 0xFFFFFFFF, TAB_SIZE),), ret_bits=ret, real=REAL, stubs={PRINTF: MSG}, note=note, **kw))


for nm, name, ents in (("first", b"PATH", BASE), ("middle", b"eaddr", BASE), ("last", b"OSLOADOPTIONS", BASE), ("absent", b"missing", BASE),
                       ("name-is-a-prefix-of-another", b"consol", BASE), ("name-longer-than-the-entry", b"console=dx", BASE), ("empty-table", b"PATH", [])):
    for out_nm, out in (("with-name-out", OUT_AT), ("without", 0)):
        strtab(nm + "." + out_nm, "find", (NAME_AT, "t", out), ents, "removes the entry NAME= in any case; its stored spelling goes to the buffer", strings=(name,), ret=0)
strtab("long-name-is-not-copied", "find", (NAME_AT, "t", OUT_AT), [b"A" * 90 + b"=1"] + BASE, "an entry name of 79 or more characters is removed but not copied out",
       strings=(b"A" * 90,), ret=0)
strtab("name-of-78-is-copied", "find", (NAME_AT, "t", OUT_AT), [b"B" * 78 + b"=1"] + BASE, "78 characters is the longest name that is copied out", strings=(b"b" * 78,), ret=0)

strtab("name-of-79-is-not-copied", "find", (NAME_AT, "t", OUT_AT), [b"C" * 79 + b"=1"] + BASE, "79 characters is the shortest name that is not copied out", strings=(b"c" * 79,), ret=0)
strtab("name-of-79-and-an-entry-of-80-without-equals", "find", (NAME_AT, "t", OUT_AT), [b"D" * 80] + BASE, "a prefix match with no '=' after it removes nothing", strings=(b"d" * 79,), ret=0)

for nm, name, ents in (("present", b"CONSOLE", BASE), ("absent", b"nothing", BASE), ("prefix-only", b"consol", BASE), ("empty", b"PATH", [])):
    strtab(nm, "get", (NAME_AT, "t"), ents, "the whole NAME=VALUE string of the entry, or null", strings=(name,))

for nm, name, value, ents, junk in (("new", b"newvar", b"1", BASE, 0), ("empty-value", b"x", b"", BASE, 0), ("into-empty", b"a", b"b", [], 0),
                                    ("last-slot", b"v", b"w", FULL[:45], 0), ("table-full", b"v", b"w", FULL, 0),
                                    ("storage-just-fits", b"n", b"v" * 880, BASE, 0), ("compaction-makes-room", b"n", b"v" * 600, BASE, 400),
                                    ("compaction-is-not-enough", b"n", b"v" * 900, BASE, 400), ("no-space", b"n", b"v" * 2000, BASE, 0)):
    strtab(nm, "add", (NAME_AT, VALUE_AT, "t"), ents, "appends NAME=VALUE; -1 when the slots or the storage are full, compacting once first", junk=junk, strings=(name, value),
           budget=400000)

for nm, name, value, ents in (("replace-keeps-the-old-spelling", b"path", b"/usr/bin", BASE), ("new", b"fresh", b"2", BASE), ("replace-last", b"osloadoptions", b"manual", BASE),
                              ("into-empty", b"a", b"b", [])):
    strtab(nm, "set", (NAME_AT, VALUE_AT, "t"), ents, "drops an entry of that name in any case and appends NAME=VALUE", strings=(name, value), budget=400000)

for nm, s, ents, junk in (("appends", b"WHOLE=string", BASE, 0), ("empty-string", b"", BASE, 0), ("table-full", b"a=b", FULL, 0), ("compaction", b"c=" + b"d" * 600, BASE, 500)):
    strtab(nm, "delete", (NAME_AT, "t"), ents, "appends the string as an entry", junk=junk, strings=(s,), budget=400000)


# ---- private vector 1(dst, size): up to 324 bytes of the default variable table, 27 rows of name, default and 0. Each image keeps the
# strings at its own addresses, so the buffer is compared with every pointer shown as the string it names, and its stores by width and order.

PV1 = 0xB0EC
PV1_BUF = BUF + 0x3000


def pointer_strings(model, out):
    """`out` with each word that points into the firmware segment replaced by the text it names."""
    shown = bytearray()
    for i in range(0, len(out[0]) - 3, 4):
        word = struct.unpack_from(">I", out[0], i)[0]
        if 0x81000000 <= word < 0x81060000:
            text = bytearray()
            while (b := model.read(0xFFFFFFFF00000000 | (word + len(text)), 1)) != b"\0":
                text += b
            shown += b"<" + text + b">"
        else:
            shown += out[0][i:i + 4]
    return [bytes(shown) + out[0][len(out[0]) - len(out[0]) % 4:]]


# No size ends inside a pointer: a partial pointer is bytes of an address, which each image places differently.
for nm, n in (("none", 0), ("one-word", 4), ("ends-in-a-zero-word", 11), ("one-row", 12), ("a-few-rows", 100), ("all-but-a-byte", 323), ("the-table", 324),
              ("past-the-table", 325), ("far-past-the-table", 1000), ("a-negative-size", 0xFFFFFFFF)):
    add(Scenario(name="private_vector_1." + nm, function=PV1, args=(PV1_BUF, n), ram=RAM, init=[(PV1_BUF, b"\xAA" * 400)], out=[(PV1_BUF, 400)],
                 out_view=pointer_strings, opaque=((PV1_BUF, PV1_BUF + 400),), real=(0x40AE0,), ret_bits=32,
                 note="copies min(size, 324) bytes of the table and returns the bytes left out; the size is unsigned"))
