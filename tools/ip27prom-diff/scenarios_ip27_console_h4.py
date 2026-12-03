"""Scripted scenarios for the console line reader 0x57558: one key script per group of branches.

Every callee is stubbed; the key source gives the script, then the last key repeats."""
from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw06 import scripted, seq

BUF = FZ + 0x400
STR = FZ + 0x800
EOT = -1 & M64


def line(name, keys, n=12, wait=0, dflt=STR, text=b"dflt\0", note=""):
    fuzz("ip27ch4.fn_57558.read_edited_line.%s" % name, 0x57558, 1, lambda r: (BUF, n, wait, dflt),
         {0x1349C: seq(1, keys), 0x32740: (1, "z"), 0x57844: "printf",
          0x4CF50: scripted(2, lambda r: (0, [(0, b"copied\0")]))},
         init=lambda r, a: [(STR, text), (STR + 0x40, b"\0"), (BUF, bytes(range(1, 49)))],
         ret_bits=64, out=((BUF, 48),), note=note)


S = [ord(c) for c in "abc"]
line("plain", S + [13], note="a typed line ends on return and echoes")
line("rubout", [8, 127, 97, 98, 8, 127, 127, 99, 10], note="backspace and delete: at the start they ring, later they erase one character")
line("kill_reprint", S + [21, 21, 100, 101, 18, 18, 13], note="^U on a line and on an empty one; ^R on a line and echoing it")
line("tabs", [9, 97, 9, 9, 98, 13], n=12, note="tabs pad to a multiple of 8 and ring when the line is full")
line("full_and_bell", [97] * 14 + [0, 11, 200, 126, 127, 13], n=6, note="a full line, controls, high keys and the highest printable one")
line("continue", [97, 92, 13, 98, 92, 10, 99, 13], note="a backslash before return becomes a newline and the line goes on")
line("default_taken", [13], dflt=STR + 1, text=b"xdflt\0", note="an empty line with an odd-aligned default of text copies it")
line("default_empty", [13], text=b"\0", note="an empty line with an empty default echoes a newline and gives the buffer")
line("default_null", [13], dflt=0, note="the null default is a text in the pool")
line("timeout", [EOT], wait=5_000_000, note="a timeout before the first key takes the default without reading the line")
line("interrupt", S + [3], note="^C empties the buffer and gives 0")
