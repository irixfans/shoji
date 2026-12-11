"""Seeded random scenarios for the KLCONFIG routines 0x3a1e8-0x3a9d8, 0x3bd20, 0x3c2c8, 0x3c740, 0x3d504, 0x3d628, 0x3d728 and 0x3da00."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import NODE_RAM, strlen_stub

REC = FZ + 0x1000
SRC = FZ + 0x2000
ENT = FZ + 0x3000
NREC = (NODE_RAM + 0x2000, NODE_RAM + 0x200002000)
N2 = NODE_RAM + 0x200000000
HUB = 0x9200000001C00000


def const(*choices):
    """A callee that gives one of `choices`, picked once per scenario."""
    return lambda rng: (lambda v: lambda m, a: v)(rng.choice(choices))


def cycle(*choices):
    """A callee whose k-th call gives the k-th of six picks, then the first again."""
    def factory(rng):
        seq = [rng.choice(choices) for _ in range(5)] + [choices[0]]
        seed = rng.getrandbits(32)

        def stub(m, a):
            k = m.state[seed] = m.state.get(seed, 0) + 1
            return seq[(k - 1) % 6]
        return stub
    return factory


# 0x3a1e8: a doubleword of the Hub window's table from the value shifted left by 8.
fuzz("klc1.fn_3a1e8.write_hub_table_word", 0x3A1E8, 8, lambda r: (r.choice((0, 1, 2, 0x80)), r.getrandbits(r.choice((8, 24, 32, 64))), r.randrange(0, 8)),
     {}, dev=lambda r, a: {}, ret_bits=0, noise=False, note="node, value and index of each size; the store goes to a Hub window address")

# 0x3a20c: a halfword of port n, 8 to 15.
fuzz("klc1.fn_3a20c.set_port_entry", 0x3A20C, 8, lambda r: (REC, r.randrange(8, 16), r.getrandbits(64)), {},
     init=lambda r, a: [(REC, rand_bytes(r, 192))], ret_bits=0, out=[(REC, 192)], noise=False, note="each port, a value wider than 16 bits")

# 0x3a21c: all eight entries.
fuzz("klc1.fn_3a21c.fill_port_entries", 0x3A21C, 6, lambda r: (REC, r.getrandbits(64)), {},
     init=lambda r, a: [(REC, rand_bytes(r, 192))], ret_bits=0, out=[(REC, 192)], noise=False, note="a value wider than 16 bits")


def nibble(rng):
    v = rng.randrange(0, 16)
    return lambda m, a: v


# 0x3a238: the port the node names gets the node, the rest are copied.
fuzz("klc1.fn_3a238.copy_port_entries", 0x3A238, 20, lambda r: (REC, r.getrandbits(64), SRC, r.getrandbits(64)), {0x44C94: ("callrng", 1, nibble)},
     init=lambda r, a: [(REC, rand_bytes(r, 192)), (SRC, rand_bytes(r, 192))], ret_bits=0, out=[(REC, 192)], noise=False,
     note="each port of the interface register, below 8 and above 15 included")


def hex_text(r, a):
    alphabet = b"0123456789abcdefABCDEF" * 3 + b"gGxXzZ/:@`{ \xb0\x7f"
    head = r.choice((b"", b"0x", b"0X", b"0", b"0x0", b"00x1", b"0g", b"x"))
    body = bytes(r.choice(alphabet) for _ in range(r.choice((0, 1, 3, 9, 17))))
    return [(REC, head + body + bytes([r.choice((0, 0x20, 0x67, 0x47, 0x2f, 0x3a, 0x40, 0x60, 0x7b))]) + b"\xff")]


# 0x3a9d8: the hex digits of a text.
fuzz("klc1.fn_3a9d8.parse_hex", 0x3A9D8, 60, lambda r: (REC,), {}, init=hex_text, ret_bits=64, noise=False, note="prefixes, digits of both cases and each byte next to a digit range")


def router_init(r, a):
    return [(a[0], rand_bytes(r, 128)), (a[1], rand_bytes(r, 64)), (a[1] + 32, struct.pack(">h", r.choice((0, 1, 5, 0x1ff, -2)))), (ENT, rand_bytes(r, 192))]


# 0x3bd20: a router component, no entry or no heap.
fuzz("klc1.fn_3bd20.build_router_component", 0x3BD20, 16, lambda r: (SRC, r.choice(NREC), r.getrandbits(64), r.getrandbits(64)),
     {0x41D20: ("callrng", 2, const(ENT, ENT, 0)), 0x41B8C: ("callrng", 3, const(M64, 0xFFFFFFFF, 0, 8, 0x100)), 0x57844: "printf"},
     init=router_init, ret_bits=0, out=[(ENT, 192), (NODE_RAM, 0x200), (N2, 0x200)], noise=False,
     note="the entry is made or not, the heap answers -1 (as 32 or 64 bits), or an offset on either node")


def meta_init(r, a):
    out = [(REC, rand_bytes(r, 0x1000)), (ENT, rand_bytes(r, 0x400))]
    for i in range(8):
        e = REC + 512 * i
        out += [(e + 34, struct.pack(">h", r.choice((0, 3, -4, 0x123)))), (e + 36, struct.pack(">I", r.choice((0, 1, 0x80000000, 0xFFFFFFFF, 0x7FFFFFFF)))),
                (e + 40, bytes([a[2] & 0xFF if r.random() < 0.7 else r.getrandbits(8)]))]
    for s in range(4):
        for k in range(6):
            out.append((REC + 512 * s + 64 + 16 * k, struct.pack(">h", r.choice((-1, -1, 0, 7)))))
    return out


def made(rng):
    outs = [rng.choice((0, ENT + 0x100 * rng.randrange(0, 3))) for _ in range(4)]
    seed = rng.getrandbits(32)

    def stub(m, a):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        return outs[(k - 1) % 4]
    return stub


# 0x3c2c8: the records found for each used link, made or not, the first kept.
fuzz("klc1.fn_3c2c8.add_meta_router_board", 0x3C2C8, 24, lambda r: (REC, r.randrange(0, 4), r.choice((1, 2, 7, 0xFF, 0x101))),
     {0x3C174: ("callrng", 4, cycle(M64, 0, 1, 2, 5, 7)), 0x3C074: ("callrng", 4, made), 0x569CC: "printf"},
     init=meta_init, ret_bits=64, out=[(REC, 0x1000), (ENT, 0x400)], noise=False, note="no, one and several records per link; a record that cannot be made prints a line")


def blk_init(r, a):
    out = [(REC, rand_bytes(r, 32)), (REC + 8, bytes([r.choice((0x41, 0x80, 0xFF))]))]
    for n in (0, 2):
        w = NODE_RAM + (n << 32)
        out += [(w + 0x2000 + 72, struct.pack(">Q", (0xAB << 40) | 0x10000)), (w + 0x10010, struct.pack(">I", r.choice((0x20000, 0x20100)))),
                (w + 0x30000, rand_bytes(r, 8)), (w + 0x30100, rand_bytes(r, 8))]
    return out


def tag_stub(rng):
    first, byte = rng.choice((90, 90, 90, 0x5B, 0)), rng.choice((0, 1, 1, 1, 0x100))
    seed = rng.getrandbits(32)

    def stub(m, a):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        rec8 = m.model.read(REC + 8, 1)[0]
        return first if k == 1 else (rec8 ^ byte) & 0xFF
    return stub


# 0x3c740: the node's block is tagged and holds the board's byte; the label is found or not.
fuzz("klc1.fn_3c740.node_block_names_board", 0x3C740, 24, lambda r: (REC,),
     {0x5AC1C: (0, "p", (0, 2)), 0x3C720: ("callrng", 2, tag_stub), 0x3C674: (4, "z"), 0x581B4: (3, "z"), 0x41E5C: (2, "s")}, init=blk_init,
     ret_bits=64, noise=False, note="the tag, the byte and the label each match or not")


def comp_args(r):
    return ((r.choice((0, 2, 5, 0x80, 0xFF)) << 32) | (r.getrandbits(8) << 24) | r.getrandbits(24) | (r.getrandbits(24) << 40),)


def comp_init(r, a):
    return [(REC, rand_bytes(r, 192)), (ENT, rand_bytes(r, 192))]


for off, fn in ((0x3D504, "build_graphics_component"), (0x3D628, "build_xthd_component")):
    # 0x3d504 and 0x3d628: a component entry in a new board record, no record or no entry printing a line.
    fuzz("klc1.fn_%05x.%s" % (off, fn), off, 16, comp_args,
         {0x4629C: ("callrng", 1, const(REC, REC, 0)), 0x41B68: (1, "s"), 0x419CC: (2, "s"), 0x41D20: ("callrng", 2, const(ENT, ENT, 0)), 0x458EC: (2, "a"), 0x57844: "printf"},
         init=comp_init, ret_bits=64, out=[(REC, 192), (ENT, 192)], noise=False, note="node and number bytes of each size; the record or the entry is missing")


def nic_stub(rng):
    status = rng.choice((1, 1, 1, 0, 2, M64))
    text = rng.choice((b"", b"MPLN:1f;Serial:abc", b"x" * 80))

    def stub(m, a):
        m.model.write(a[1], text + b"\0")
        return status
    return stub


def key_stub(m, a):
    m.model.write(a[2], b"%x\0" % mix(a[1], 5, 2))
    return 0


def gsn_init(r, a):
    return [(REC, rand_bytes(r, 256)), (ENT, rand_bytes(r, 192))]


# 0x3d728: the NIC text read, stored and copied to a heap block of the node.
fuzz("klc1.fn_3d728.read_gsn_nic", 0x3D728, 24, lambda r: (r.getrandbits(64), REC, r.getrandbits(64), r.getrandbits(64)),
     {0x41990: ("callrng", 2, nic_stub), 0x3DA74: ("call", 3, key_stub), 0x57AFC: (3, "a"), 0x3DA24: (3, "z"), 0x474A8: ("callrng", 3, const(ENT, ENT, 0)),
      0x54E20: ("call", 1, strlen_stub), 0x40510: (2, "a"), 0x57844: "printf"},
     init=gsn_init, ret_bits=0, out=[(REC, 256), (ENT, 192)], noise=False, note="a bad status, an empty text, and the text stored with the entry found or not")


def nib_ram(n):
    return (0xFFFFFFFF80000000 + (n << 24), 0xFFFFFFFF80000000 + (n << 24) + 0x2000)


# 0x3da00: the widget number of the address goes into the low nibble of the word at +36.
fuzz("klc1.fn_3da00.set_widget_nibble", 0x3DA00, 16, lambda r: (0xFFFFFFFF80000000 + (r.randrange(0, 32) << 24) + 0x1000,), {},
     ram=[nib_ram(n) for n in range(32)], init=lambda r, a: [(a[0] + 32, rand_bytes(r, 16))], ret_bits=0, out=[(0xFFFFFFFF80000000 + (n << 24) + 0x1000, 64) for n in range(32)], noise=False,
     note="each widget number, nibbles above 15 included")
