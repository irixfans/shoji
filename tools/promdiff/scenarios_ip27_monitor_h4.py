"""Scenarios for the command line word scanner of the CPU PROM (0x33600): one token per run, from texts that reach each class of word, with the
copy, name lookup and number routines it calls stubbed so their arguments and the text they see are compared."""
import struct

from harness import M64, Scenario, Stub
from scenarios import GP, add

TXT = 0xFFFFFFFF80200000
ST = TXT + 0x400
OUT = TXT + 0x500
WIN = [(TXT, TXT + 0x1000)]
NAMES = {b"alpha": 0x1234, b"x9": 0xFFFFFFFFFFFFFFF0}


def text_at(m, p):
    out = bytearray()
    while len(out) < 40:
        c = m.model.read(p + len(out), 1)[0]
        if not c:
            break
        out.append(c)
    return bytes(out)


def copier(m, a):
    m.model.write(a[0], text_at(m, a[1]) + b"\0")
    return a[0]


def parse_number(m, a):
    t = text_at(m, a[0])
    n = 0
    k = 0
    base = 16 if t[:2] in (b"0x", b"0X") else 10
    k = 2 if base == 16 else 0
    while k < len(t) and chr(t[k]).lower() in "0123456789abcdef"[:base]:
        n = n * base + int(chr(t[k]), 16)
        k += 1
    m.model.write(a[1], struct.pack(">Q", a[0] + k))
    return n & M64


STUBS = {
    0x4CF50: Stub(copier, 2, "fn_4cf50", lambda m, a: (a[0], text_at(m, a[1]))),
    0x3DA24: Stub(copier, 3, "fn_3da24", lambda m, a: (a[0], text_at(m, a[1]), a[2])),
    0x3310C: Stub(lambda m, a: NAMES.get(text_at(m, a[0]), 0), 1, "fn_3310c", lambda m, a: (text_at(m, a[0]),)),
    0x57AFC: Stub(parse_number, 3, "fn_57afc", lambda m, a: (text_at(m, a[0]), a[2])),
}


def scan(name, text, ahead=0, note="", flag=0xAA):
    """`ahead` is the character read ahead on entry (the 32-bit word at +24): -1 for a spent line."""
    body = text.encode("latin-1") if isinstance(text, str) else text
    init = [(TXT + 0x40, body + b"\0\0\0\0"), (ST, struct.pack(">Q", TXT + 0x40)), (ST + 8, bytes(8)), (ST + 16, bytes(8)),
            (ST + 24, struct.pack(">i", ahead)), (ST + 28, bytes([flag])), (OUT, bytes(range(0x80, 0xC0)))]
    add(Scenario("ip27_monitor_h4.fn_33600.scan_command_word." + name, 0x33600, args=(OUT, ST), ram=WIN, init=init, regs={"gp": GP},
                 stubs=dict(STUBS), out=[(OUT, 0x40), (ST, 0x20)], note=note))


# end of line, spent line, comment, white space
scan("empty", "")
scan("blank_then_end", " \t\n ")
scan("comment", "  # hello")
scan("spent", "abc", ahead=-1)
scan("ahead_space_then_word", "  foo", ahead=0x20)
scan("ahead_newline_then_end", "\n", ahead=10)
scan("ahead_letter", "bc def", ahead=ord("a"))
scan("ahead_tab_end", "", ahead=9)
# single characters and the read-ahead
scan("single_char", "; x")
scan("single_char_at_end", ";")
scan("slash", "/a")
scan("dollar_other", "$x")
# two-character operators and the near misses
for pair in ("<<", "<=", "<x", ">>", ">=", ">x", "==", "=x", "!=", "!x", "++", "+x", "--", "-x", "&&", "&x", "||", "|x", "$f", "$g"):
    scan("op_%s" % "".join("%02x" % ord(c) for c in pair), pair + " rest")
scan("op_lt_at_end", "<")
scan("op_eq_at_end", "=")
# quoted strings and character constants, with each escape
for nm, t in (("plain", "\"abc\" x"), ("empty", "\"\""), ("unterminated", "\"abc"), ("single_quote_in_double", "\"it's\""), ("escapes", "\"\\b\\t\\n\\f\\r\\\\\\\"\""),
              ("other_escape", "\"\\q\""), ("trailing_backslash", "\"ab\\"), ("octal1", "\"\\7\""), ("octal2", "\"\\101\""), ("octal2_stop", "\"\\18\""),
              ("octal3_stop", "\"\\123x\""), ("octal_end", "\"\\1"), ("octal_big", "\"\\777\""), ("octal2_end", "\"\\12"), ("octal2_then_quote", "\"\\12\" x"), ("octal_nondigit", "\"\\1a\"")):
    scan("string_" + nm, t, note="a string of up to 31 characters is copied out with its escapes decoded")
scan("string_31", "\"" + "a" * 31 + "\" z")
scan("string_32", "\"" + "a" * 32 + "\" z")
scan("string_40", "\"" + "a" * 40 + "\"")
scan("string_escape_makes_32", "\"" + "a" * 30 + "\\n\"")
for nm, t in (("one", "'a'"), ("empty", "''"), ("eight", "'abcdefgh'"), ("nine", "'abcdefghi'"), ("unterminated", "'ab"), ("escape", "'\\n\\101'"),
              ("many", "'" + "x" * 33 + "'")):
    scan("char_" + nm, t, note="a character constant of up to eight characters is packed big-endian")
# words: names, labels, registers, numbers
scan("label_h", "h: x")
for ch in "hHimucpsnwbLPEXa0":
    scan("label_%02x" % ord(ch), ch + ":  tail", note="a one-letter label names a token, and any other letter is an error")
scan("label_low_char", "!:")
scan("single_letter_then_space", "q ")
scan("single_letter_end", "q")
scan("name_known", "alpha beta")
scan("name_unknown", "nothere beta")
scan("name_x9", "x9;")
scan("name_underscore", "_a_b tail")
scan("name_31", "n" * 31 + " z")
scan("name_32", "n" * 32 + " z")
scan("name_40", "n" * 40)
scan("name_digit_inside", "a1b2 c")
scan("name_then_colon", "ab: c")
for t in ("AT", "ATx", "AX", "A0", "a0", "a7", "a8", "at", "atx", "a0x", "aa", "k0", "k1", "k2", "k", "kx", "v0", "v1", "v2", "t0", "t3", "t4", "t7", "t8", "t9", "ta0", "ta3", "ta4", "ta0x",
          "tax", "tb", "t10", "s0", "s7", "s8", "s9", "sp", "spx", "s00", "r0", "r9", "r10", "r31", "r32", "r99", "r1x", "r123", "ra", "rax", "rb", "pc", "pcx", "pd", "jp", "jq", "gp", "gx",
          "fp", "fq", "zz", "A1", "a09"):
    scan("reg_" + "".join("%02x" % ord(c) for c in t), t + " tail", note="register names, one by one, and the near misses that fall to the name lookup")
scan("reg_at_end", "ra")
for t in ("0", "42", "0x10", "10k", "10K", "3m", "3M", "2g", "2G", "5x", "7kk", "1k2", "0xffg", "99999999999", "12ab", "9_"):
    scan("num_" + "".join("%02x" % ord(c) for c in t), t + " tail", note="a number with an optional k, m or g scale, an error if anything else follows")
scan("num_end", "10")
scan("num_then_colon", "7:")
