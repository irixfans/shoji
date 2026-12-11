"""Seeded random scenarios for the I/O request buffer dump (0x2444c), the error state command (0x2594c) and the raw request words dump (0x25990).

The text copy and format routines run as SGI's code; the printer and the other callees are stubbed, and the printer's view reads
the strings the dump builds in its frame, so the comparison covers every name the fields select."""
import random

from fuzz import fuzz

PRINTF = 0xC0000000_1FC57844
WINDOW = 0x9200_0000_01C0_0000 + 0x400
STACK_ARGS = 6


def stack_word(m, k):
    return int.from_bytes(m.model.read(m.r(29) + 8 * k, 8), "big")


def text_at(m, a, limit=40):
    out = b""
    while len(out) < limit:
        c = m.model.read(a + len(out), 1)
        if c == b"\0":
            break
        out += c
    return out.decode("latin-1")


def print_view(m, args):
    """The printer's format text and the arguments it consumes (register and stack ones), a pointer into the frame as its string."""
    fmt = text_at(m, args[0], 200)
    n = fmt.replace("%%", "").count("%")
    vals = list(args[1:]) + [stack_word(m, k) for k in range(STACK_ARGS)]
    return (fmt,) + tuple(text_at(m, v) if isinstance(v, int) and 0xFFFFFFFF80EF0000 <= v < 0xFFFFFFFF80F00000 else v for v in vals[:n])


def copy_cstr(m, args):
    """0x4cf50 as its callers see it: the string at the second argument copied, with its end, to the first."""
    m.model.write(args[0], text_at(m, args[1], 64).encode("latin-1") + b"\0")
    return 0


def format_string(m, args):
    """0x581b4 with one number: the text with the value in its one conversion."""
    m.model.write(args[0], (text_at(m, args[1], 64) % (args[2] & 0xFFFFFFFF)).encode("latin-1") + b"\0")
    return 0


# Request buffer fields worth entering: every type 2 code (its names come in runs), the type 1 powers of two, the type 0 masked cases.
CODES = {
    0: (0, 1, 2, 3, 5, 6, 7, 8, 9, 0x10, 0x12, 0x20, 0x21, 0x22, 0x23, 0x80, 0x81, 0x82, 0x83, 0xA2, 0xA3, 0xFF),
    1: (0, 1, 2, 3, 4, 8, 16, 32, 64, 65, 0x7F, 0xFF),
    2: tuple(range(256)),
    3: (0, 1, 2, 3, 4, 5, 8, 9, 16, 0xFF),
}
COMMANDS = tuple(range(0, 20)) + (31,)
SLOTS = [(k, c) for k in (2, 0, 1, 3) for c in CODES[k]]


def sparse(r, p=0.5):
    return sum(1 << b for b in range(64) if r.random() < p)


def entries(r, part):
    """Fifteen entries: the part-th run of the combined (type, code) list, with the command, source and the other fields cycled."""
    out = []
    for j in range(15):
        kind, code = SLOTS[(15 * part + j) % len(SLOTS)]
        w1 = sparse(r, r.choice((0.2, 0.5, 0.8)))
        w1 &= ~((3 << 41) | (0xFF << 33) | (0x1F << 25) | (7 << 30))
        w1 |= (kind << 41) | (code << 33) | (COMMANDS[(j + part) % len(COMMANDS)] << 25) | (((j + 3 * part) % 8) << 30)
        out.append((sparse(r, r.choice((0.2, 0.5, 0.8))), w1, sparse(r, r.choice((0.2, 0.5, 0.8))), sparse(r, r.choice((0.2, 0.5, 0.8)))))
    return out


def window(base, rows):
    dev = {}
    for i, row in enumerate(rows):
        for k, v in enumerate(row):
            dev[base + 0x20 * i + 8 * k] = v
    return dev


NODES = (0, 1, 2, 5)


# 0x2444c: each type's names, their runs' edges, the commands and sources, and the default texts for every other value.
for part in range((len(SLOTS) + 14) // 15):
    rnd = random.Random("ip27er_h3.dump%d" % part)
    node = NODES[part % len(NODES)]
    rows = entries(rnd, part)
    fuzz("ip27er_h3.fn_2444c.dump_node_error_state%d" % part, 0x2444C, 1, lambda r, node=node: (node, PRINTF), {0x57844: ("view", 8, print_view), 0x4CF50: ("call", 2, copy_cstr), 0x581B4: ("call", 3, format_string)},
         dev=lambda r, a, rows=rows: window(WINDOW + (a[0] << 32), rows), ret_bits=0, noise=True, budget=600000,
         note="15 request entries of every type with the codes at each name run's edges, each command and source, and the unnamed values")

# 0x2594c: the node from the argument stack as a signed halfword, or the current node.
fuzz("ip27er_h3.fn_2594c.error_state_command", 0x2594C, 8, lambda r: (0x1000, r.choice((0, 1, 2))), {0x32CBC: (1, "a"), 0x5AC1C: (0, "s"), 0x2444C: (2, "z")}, ret_bits=0,
     note="the halfword node taken from the argument stack (with a sign), the current node with no argument; the printer is the console's")

# 0x25990: the heading and the 15 raw entries of a node's window, or of the local one.
fuzz("ip27er_h3.fn_25990.dump_io_request_words", 0x25990, 8, lambda r: (0x1000, r.choice((0, 1, 2))), {0x32CBC: (1, "a"), 0x57844: "printf"}, ret_bits=0,
     note="the raw words of a node's window named by a signed halfword, and of the local node's with no argument")
