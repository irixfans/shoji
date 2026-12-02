"""Seeded random scenarios for the KLCONFIG routines 0x4211c, 0x425a0, 0x42758, 0x42810, 0x4291c, 0x42b64, 0x437f8 and 0x43e00. Every callee is a stub."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM, strlen_stub
from scenarios_ip27_klconfig_1 import ENT, REC, const, key_stub, nic_stub
from scenarios_nw06 import PF, pick

MACHINE = 0x9000000010000090
GSN = FZ + 0x5000      # a GSN widget window: the lock words sit at +2592, +2600 and +2608
XB = FZ + 0x4000       # a crossbow's eight 64-byte port blocks
GFX = FZ + 0x8000      # a graphics widget window
MASK40 = (1 << 40) - 1


def be32(v):
    return struct.pack(">I", v & 0xFFFFFFFF)


def releasing(rng):
    """A delay stand-in that clears both lock flags on its k-th call, so the waiter gets the lock after that many retries."""
    after, key = rng.choice((1, 2, 5, 99, 100, 101, 400)), object()

    def stub(m, a):
        k = m.state[key] = m.state.get(key, 0) + 1
        if k >= after:
            m.model.write(GSN + 2592, bytes(4))
            m.model.write(GSN + 2600, bytes(4))
        return 0
    return stub


def gsn_init(r, a):
    flag = lambda: be32(r.choice((0, 1, 1, 7)))
    return [(GSN + 2592, flag()), (GSN + 2600, flag()), (GSN + 2608, be32(r.choice((0, 1, 5))))]


# 0x4211c: the GSN board lock; each board's turn, the other board's flag set or clear, a lock got after a few retries or the hundredth, no record.
fuzz("klc_r4.fn_4211c.build_gsn_board_locked", 0x4211C, 24, lambda r: (GSN, r.choice((0xC104, 0xC104, 0xC105, 0, M64)), r.choice((0, 1, 3, 0xFFFFFFF1))),
     {0x3DA00: (1, "z"), 0x3D880: ("callrng", 2, const(REC, REC, REC, 0)), 0x45BC: ("callrng", 1, releasing), 0x3D728: (4, "a"), 0x57844: PF},
     init=gsn_init, ret_bits=64, out=[(GSN + 2592, 24)], noise=False,
     note="each board's side, a lock after one to a hundred delays, no lock after a hundred, the retry lines on and off, no component")


def xbow_init(r, a):
    out = []
    for k in range(8):
        out.append((XB + 64 * k + 276, be32(r.choice((0, 0x80000000, 0x7FFFFFFF, r.getrandbits(32))))))
        out.append((XB + 64 * k + 316, be32(r.choice((0x20, 0x20, 0, 0x1F, 0xFFFFFFFF)))))
    return out + [(REC, rand_bytes(r, 192))]


# 0x425a0: widgets with no link alive; the machine word picks the slot id or the crossbow table, and no record stops the scan.
fuzz("klc_r4.fn_425a0.record_dead_link_widgets", 0x425A0, 20, lambda r: (XB,),
     {0x4629C: ("callrng", 1, const(REC, REC, REC, 0)), 0x5485C: (1, "a"), 0x41B68: (1, "s"), 0x419CC: (2, "s"), 0x458EC: (2, "a"), 0x57844: PF},
     init=xbow_init, dev=lambda r, a: {MACHINE: r.choice((0, 0, 1, 0x80))}, ret_bits=0, out=[(REC, 192)], noise=False,
     note="ports with no widget or a live link are skipped; the machine word each way; a failed record allocation ends the scan")


def peer_dev(r, a):
    node = (a[0] >> 32) & 0xFF
    return {0x9200000021600000 + (node << 32): r.getrandbits(64) if r.random() < 0.5 else r.choice((0, 0x1FF00, 0xFFFFFFFFFFFFFFFF))}


def catcher_(rng):
    """The fault catcher 0x5aee4: stores the old catcher through its second argument and returns 0, or non-zero as the second return after a fault."""
    ret, saved = rng.choice((0, 0, 0, 1)), rng.getrandbits(64)

    def stub(m, args):
        m.model.write(args[1], saved.to_bytes(8, "big"))
        return ret
    return stub


# 0x42758: the peer's nasid register; bits 16:8 on a clean read, -1 after a fault.
fuzz("klc_r4.fn_42758.read_peer_hub_nasid", 0x42758, 12, lambda r: (r.getrandbits(64), r.getrandbits(64)),
     {0x3A1E8: (3, "a"), 0x569CC: PF, 0x5AEE4: ("callrng", 2, catcher_), 0x5AF4C: (1, "a")},
     dev=peer_dev, ret_bits=64, noise=False, note="a clean read of several values and a fault; the table store and the printed address follow the node byte")


def page_init(r, a):
    """The node's table pages: the root offset at +0x2048 of its page, and the word at +20 of the root."""
    out = []
    for nasid in (0, 2):
        page = NODE_RAM + (nasid << 32)
        out.append((page + 0x2048, struct.pack(">Q", 0x4000)))
        out.append((page + 0x4000 + 20, be32(r.choice((0, 0x100, 0x7FF00, 0xFFFFFF00)))))
    return out + [(ENT, rand_bytes(r, 192))]


# 0x42810: a port's slot in the crossbow entry; kind 0xc101 takes its word from the node's list, any other kind stores the word it was given.
fuzz("klc_r4.fn_42810.set_crossbow_port_peer", 0x42810, 24,
     lambda r: ((r.choice((0, 2)) << 32) | 0x1000, r.choice((1, 2, 8, 9, 15)), r.choice((0xC101, 0xC101, 0xC102, 0, M64)), r.getrandbits(64)),
     {0x45884: ("callrng", 2, const(0, REC, 0x9600000000001234)), 0x474A8: ("callrng", 3, const(ENT, ENT, ENT))},
     init=page_init, ret_bits=0, out=[(ENT, 192)], noise=False, note="each kind, a list with no head and with one, ports across the entry")


def gfx_init(r, a):
    word = r.choice((0, 0, 8, 1, 2, 7, 0xFFFFFFF8))
    return [(GFX, rand_bytes(r, 0x1200)), (GFX + 100, be32(word)), (REC, rand_bytes(r, 192)), (ENT, rand_bytes(r, 192))]


GFX_STUBS = {0x41990: ("callrng", 2, nic_stub), 0x54E20: ("call", 1, strlen_stub), 0x40510: (2, "a"), 0x4CF50: (2, "z"), 0x57844: PF}

# 0x4291c: each graphics subsystem id; kona needs bits 2:0 of its word at +100 clear, an unknown id warns, and a missing record or entry or heap block is skipped.
fuzz("klc_r4.fn_4291c.build_graphics_board", 0x4291C, 32, lambda r: (GFX, r.choice((0xC102, 0xC102, 0xC003, 0xC013, 0, 0xC101))),
     {**GFX_STUBS, 0x3D504: ("callrng", 1, const(REC, REC, REC, 0)), 0x474A8: ("callrng", 3, const(ENT, ENT, 0))},
     init=gfx_init, ret_bits=64, out=[(GFX, 64), (REC, 192), (ENT, 192)], noise=False, note="each id, the NIC text empty or not, no record, no entry, a heap block or none")

# 0x42b64: a graphics widget by the word at +100: 0 goes to 0x4291c, 1 is an XTHD component, the others warn.
fuzz("klc_r4.fn_42b64.build_gfx_widget", 0x42B64, 32, lambda r: (GFX, r.choice((0xC102, 0xC003, 0, r.getrandbits(64)))),
     {**GFX_STUBS, 0x4291C: ("callrng", 2, const(REC, 0, 5)), 0x3D628: ("callrng", 1, const(REC, REC, REC, 0)), 0x3DA74: ("call", 3, key_stub), 0x57AFC: (3, "a"),
      0x3DA24: (3, "z"), 0x474A8: ("callrng", 3, const(ENT, ENT, 0))},
     init=lambda r, a: [(GFX, rand_bytes(r, 0x1200)), (GFX + 100, be32(r.choice((0, 1, 1, 1, 1, 2, 7, 0xFFFFFFF9)))), (REC, rand_bytes(r, 192)), (ENT, rand_bytes(r, 192))],
     ret_bits=64, out=[(GFX, 64), (REC, 192), (ENT, 192)], noise=False, note="each subsystem word, the NIC text empty or not, no record, no entry, a heap block or none")

# 0x437f8: the first port from a start that 0x44bbc accepts.
for desc, answers in (("none accepted", (0,)), ("some accepted", (0, 0, 1, 5))):
    fuzz("klc_r4.fn_437f8.find_port_from.%s" % desc.split()[0], 0x437F8, 8, lambda r: (REC, r.choice((M64, 0, 7, 8, 11, 15, 16, 20, 1 << 33))),
         {0x44BBC: pick(2, answers)}, ret_bits=64, noise=False, note="a start below 8, in range, past 15 and negative; " + desc)


def master_init(r, a):
    return [(REC + 64 * k + 284, be32(r.choice((0, 0, 4, 5, 0xFFFFFFFB)))) for k in range(8)]


# 0x43e00: the first port whose word has bit 2 set is printed and returned; none gives 0.
fuzz("klc_r4.fn_43e00.find_master_link", 0x43E00, 8, lambda r: (REC,), {0x569CC: PF}, init=master_init, ret_bits=64, noise=False,
     note="a master on each port or none")
