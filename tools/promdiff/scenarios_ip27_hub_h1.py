"""Seeded random scenarios for the remaining hard routines of package ip27-hub-h1: the board identity reader (0x3a980),
the node flag clearer (0x2c8d8), the base I/O widget finder (0x27ddc), the IOC3 console switch (0x27f88), the local node field
decoder (0x280d0) and the error text cases (0x3ab78, run through the dispatcher at 0x3ab30 that jumps into them).

Every callee is stubbed at its real argument count; the text cases run as they are."""
from fuzz import FZ, fuzz
from harness import M64, SENTINEL, Scenario
from scenarios import GP, NODE_RAM, add
from scenarios_nw06 import scripted

BUF = FZ + 0x200


# 0x3a980: the reader start fails (negative), or the describe step answers after some zero answers.
fuzz("ip27h1.fn_3a980.read_board_identity", 0x3A980, 6, lambda r: (FZ + 0x100, r.getrandbits(64), BUF), {0x3E054: (3, "g"), 0x1B180: (2, "b")},
     out=[(BUF, 8)], noise=True, note="a start answer of -1, 0, 1 or 2; the describe step answering at once or after zeros; the output byte cleared")


# 0x2c8d8: both flag doublewords set and clear, on the local node or not, with the running CPU's index 0 or 1.
def flags_init(r, a):
    w = [(NODE_RAM + 0x50, r.choice((0, 1, M64)).to_bytes(8, "big")), (NODE_RAM + 0x58, r.choice((0, 2, M64)).to_bytes(8, "big")),
         (GP - 30856, NODE_RAM.to_bytes(8, "big")), (GP - 30912, (NODE_RAM + 0x300).to_bytes(8, "big")),
         (NODE_RAM + 0x300, r.choice((0, 1)).to_bytes(8, "big")), (BUF, b"\xff" * 8)]
    return w


fuzz("ip27h1.fn_2c8d8.clear_node_flags", 0x2C8D8, 8, lambda r: (0, BUF), {0x5AC1C: (0, "p", (0, 2))}, init=flags_init, ret_bits=0,
     out=[(BUF, 4), (NODE_RAM + 0x50, 16)], noise=True, note="each flag doubleword set and clear; the running CPU's own word skipped on the local node")


# 0x27ddc: the board walk, with the hub's widget words and the board records seeded.
def widget_init(r, a):
    w = [(NODE_RAM + 0x2048, r.choice((0x1000, 0x2000)).to_bytes(8, "big"))]
    for off in (0x1000, 0x2000):
        w.append((NODE_RAM + off + 0x14, r.choice((0, 0x100, 0x180)).to_bytes(4, "big")))
    for rec in (0x100, 0x180):
        w.append((NODE_RAM + rec, r.choice((0, 0, 0x180, 0x100)).to_bytes(4, "big")))
        w.append((NODE_RAM + rec + 9, bytes([r.choice((0, 0x10, 0x10, 0xff))])))
    for comp in (0x300, 0x340):
        w += [(NODE_RAM + comp + 2, bytes([r.choice((0, 0x20, 0x20, 0xdf))])), (NODE_RAM + comp + 0x18, bytes([r.choice((0, 1, 2, 5, 0x83))])),
              (NODE_RAM + comp + 0x20, bytes([r.getrandbits(8)]))]
    return w


fuzz("ip27h1.fn_27ddc.find_baseio_widget", 0x27DDC, 12, lambda r: (r.choice((0, M64)),),
     {0x5AC1C: (0, "p", (0,)), 0x45884: (2, "q", (NODE_RAM + 0x100, NODE_RAM + 0x180)), 0x474A8: (3, "q", (NODE_RAM + 0x300, NODE_RAM + 0x340))},
     init=widget_init, noise=False, note="the node given and the running node; no list; boards flagged and not; components with the bit and without; slots below and above 2")


# 0x27f88: the console switch; the widget finder answers 0 or a widget, the probe record is empty or filled.
def console_init(r, a):
    return [(NODE_RAM + 0x2048, (0x1000).to_bytes(8, "big")), (NODE_RAM + 0x1010, r.choice((0, 0x100)).to_bytes(4, "big")),
            (NODE_RAM + 0x2000 + 0x48, (0x1000).to_bytes(8, "big"))]


PROBE = scripted(6, lambda r: (0, [(2, r.choice((b"\0" * 8, bytes([1]) + b"\0" * 7)))]))
fuzz("ip27h1.fn_27f88.switch_console_to_ioc3", 0x27F88, 8, lambda r: (),
     {0x5AC1C: (0, "p", (0,)), 0x27DDC: (1, "q", (0x9200000000123000,)), 0x4667C: (2, "z"), 0x373CC: PROBE, 0x549DC: (3, "z"), 0x57844: "printf",
      0x56A24: (1, "z"), 0x58B30: (1, "z"), 0x32740: (1, "z")}, init=console_init, ret_bits=0, noise=False,
     note="no widget; no IOC3 behind it; an IOC3 found, the record copied and the UART set up")


# 0x280d0: the local node's fields.
fuzz("ip27h1.fn_280d0.decode_local_node_fields", 0x280D0, 2, lambda r: (), {0x5AC1C: (0, "s"), 0x2B3E0: (2, "a")}, ret_bits=64,
     note="the node number passed with no field selection and the answer returned")


# 0x3ab78: each of the fourteen cases entered where the dispatcher at 0x3ab30 jumps to it, with the dispatcher's saved return address on the
# stack; the epilogue it leaves for gives the text address back.
for k in range(14):
    add(Scenario("ip27h1.fn_3ab78.error_text_case%d" % k, 0x3AB78, args=(0,), regs={"gp": GP}, sp_args=(SENTINEL,), entry=0x3AB78 + 12 * k, ret_bits=64,
                 note="the case adds its text offset to the text table's base and leaves for the epilogue"))
