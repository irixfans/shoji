"""Package ip35-klconfig-h5 of the IP35 PROM rebuild: the expression token reader (0x3ded4) in ip35/prom/src/klconfig.rs.

It retires fewer instructions than SGI's and runs in the monitor, never before a timed wait, so the scenarios do not require the
same count. SGI's own string copy, bounded copy and integer parser run on both sides; only the symbol lookup is a stub.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, RAM, dword, word

TEXT = BUF + 0x400
STATE = BUF + 0x200
OUT = BUF + 0x300
FILL = b"\xEE"
GP = 0xC00000001FD6F740


def tok(name, text, held=0, sym=0, cursor=0):
    """One call: the text with the reader's place at `cursor` into it, the pushed-back character `held`."""
    if isinstance(text, str):
        text = text.encode("latin-1")
    state = dword(TEXT + cursor) + FILL * 8 + dword(0x1111111111111111) + word(held) + FILL * 4
    ALL.append(Scenario(name="klconfig.read_expression_token.%s" % name, function=0x3DED4, args=(OUT, STATE), ram=RAM, regs={"gp": GP},
                        init=[(OUT, FILL * 0x40), (STATE, state), (TEXT, text + b"\0" + b"\xAB" * 8)],
                        out=[(OUT, 0x40), (STATE, 0x20)], real=(0x675C8, 0x45208, 0x683B8),
                        stubs={0x3D814: Stub(ret=sym, args=1, view=lambda m, a: (m.model.read(a[0], 8).hex(),))},
                        note="the token kind, the value or text it leaves, and where the reader stands after it"))


# ---- the end of the text, the held character and blanks
tok("held_end", "abc", held=-1)
tok("empty", "")
tok("blanks_then_end", " \t\n  ")
tok("comment", "  # note")
tok("held_blank_then_name", "x  y", held=32)
tok("held_newline", "  z", held=10)
tok("held_char_operator", "=", held=61)
tok("held_name", "bc+", held=ord("a"))
tok("blank_first", " \t(")

# ---- single characters and the two-character operators
for i, t in enumerate(["(", ")", ",", "x", "<", ">", "=", "!", "+", "-", "&", "|", "$", "<<", "<=", ">>", ">=", "==", "!=", "++", "--", "&&",
                       "||", "$f", "<x", ">x", "=x", "!x", "+x", "-x", "&x", "|x", "$x", "<)", "*7", "/ ", "%"]):
    tok("punct_%d" % i, t)
tok("operator_after_blank", "  >= 5")
tok("operator_cursor_mid", "a<<b", cursor=1)

# ---- quoted text and its escapes
for i, t in enumerate(['"abc" rest', '"a\\n\\t\\b\\f\\r\\q\\\\"', '"\\101\\1x\\18\\7"', '"\\1"', '"\\12\\3a"', '"\\123\\1234"', '"abc', '"abc\\', '""',
                       '"' + "x" * 31 + '"', '"' + "x" * 32 + '"', '"' + "x" * 40, '"it\'s"']):
    tok("double_%d" % i, t)
for i, t in enumerate(["'abcd' z", "''", "'12345678'", "'123456789'", "'a", "'\\n\\101'", "'\\'", "'" + "y" * 32 + "'", "'\"'", "'ab"]):
    tok("single_%d" % i, t)

# ---- names, numbers, registers and the letter before a colon
for i, t in enumerate(["foo ", "_x9)", "Abc", "a", "foo", "f9+", "q1:", "name:x"]):
    tok("symbol_none_%d" % i, t)
for i, t in enumerate(["foo ", "x1+", "zzz"]):
    tok("symbol_found_%d" % i, t, sym=0x1234567890 + i)
tok("name_31", "n" * 31 + " ")
tok("name_32", "n" * 32 + " ")
tok("name_40", "m" * 40)
tok("name_32_end", "k" * 31)
tok("name_30_end", "k" * 30)
for i, t in enumerate(["0", "123", "0x1f", "0x10k", "16k", "2M", "1G", "3K", "4m", "5g", "7k+", "12z", "0x10kz", "09", "1_2", "8k)", "2g,"]):
    tok("number_%d" % i, t)
for ch in "EFHLPbchimnpsuwxz[]^_`ab1":
    tok("colon_%s" % {"[": "lb", "]": "rb", "^": "hat", "_": "us", "`": "tick", "1": "one"}.get(ch, ch + ("_u" if ch.isupper() else "")), ch + ":")
for i, t in enumerate(["pi:", "pa:", "xi:", "ab:", "pi", "p:i", "abc:", "pi :"]):
    tok("colon2_%d" % i, t)
REGS = ["AT", "at", "ATx", "AB", "a0", "a7", "a3,", "a8", "ak", "a01", "k0", "k1", "k2", "pc", "pd", "pcx", "fp", "gp", "jp", "ra", "rb", "r0", "r9",
        "r10", "r31", "r32", "r39", "r100", "r1a", "s0", "s7", "s8", "s9", "sp", "spx", "s1x", "t0", "t3", "t4", "t7", "t8", "t9", "ta0", "ta3", "ta4",
        "ta", "tb0", "v0", "v1", "v2", "va", "w0", "x", "r1", "r2x", "fpx", "gq"]
for i, t in enumerate(REGS):
    tok("register_%s" % t, t + " ")
tok("register_at_end", "a2")
tok("register_found_symbol", "ac", sym=0x77)
