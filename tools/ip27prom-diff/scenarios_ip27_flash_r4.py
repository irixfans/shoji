"""Scenarios for package ip27-flash-r4: the flash command at 0x1d368.

Every callee is stubbed, and the Hub registers the row check reads are scripted devices, so each run shows the
order of those reads, the prompts, the node-window writes and the rows handed to the callees."""
from harness import M64, Scenario, Stub
from scenarios import GP, add, frame_printf, in_frame
from fuzz import FZ

ARGS = FZ + 0x100
KINDP = FZ + 0x200
RAM = [(FZ, FZ + 0x10000)]
HUB = 0x9000000010000000
# Hub register, byte width and offset in the row of the field it must equal.
FIELDS = ((0x60, 4, 0), (0x64, 4, 4), (0x68, 8, 8), (0x70, 8, 16), (0x78, 8, 24), (0x80, 8, 32),
          (0x88, 4, 40), (0x8C, 4, 44), (0x90, 4, 48), (0x9C, 4, 60), (0xA8, 4, 72))
DEV = {HUB + r: (0x01020304050607 * (i + 3) + i) & ((1 << (8 * w)) - 1) for i, (r, w, _) in enumerate(FIELDS)}
LOCAL = 0x77


def gp64(m, slot):
    return int.from_bytes(m.model.read(GP + slot, 8), "big")


def row_bytes(bad):
    """The 80 bytes of a row: the Hub's values, with field `bad` (an index into FIELDS) off by one bit."""
    out = bytearray([0xA5]) * 80
    for i, (r, w, off) in enumerate(FIELDS):
        v = DEV[HUB + r] ^ (1 if i == bad else 0)
        out[off:off + w] = v.to_bytes(w, "big")
    return bytes(out)


def pop_stub(nodes):
    def run(m, args):
        k = m.state["pop"] = m.state.get("pop", 0) + 1
        return nodes[k - 1] if k <= len(nodes) else gp64(m, -30744)
    return run


def fill_stub(bad, ret=0, at=0):
    """A callee that fills the row at argument `at` (+8): call k gets `bad[k]`."""
    def run(m, args):
        k = m.state["fill"] = m.state.get("fill", 0) + 1
        b = bad[min(k, len(bad)) - 1]
        m.model.write(args[at], row_bytes(b))
        r = ret[min(k, len(ret)) - 1] if isinstance(ret, list) else ret
        return r & M64
    return run


def answer_stub(ans):
    def run(m, args):
        if ans is None:
            return 0
        m.model.write(args[0], ans + b"\0")
        return 1
    return run


def rec_view(at, n):
    """The call's arguments with the record at argument `at` replaced by its `n` bytes and frame pointers marked."""
    def v(m, args):
        shown = list(in_frame(m, args))
        shown[at] = bytes(m.model.read(args[at], n))
        return tuple(shown)
    return v


def scenario(name, nodes, mode, kind=1, bad=(None,), d1d2ac=1, answer=b"y", local=LOCAL, sp=M64, patch=(), notes="", fill_ret=0,
             v459=0, noise=False):
    init = [(ARGS + 8, KINDP.to_bytes(8, "big")), (KINDP, (kind & 0xFFFFFFFF).to_bytes(4, "big"))]
    stubs = {
        0x32CBC: Stub(pop_stub(nodes), 1, "fn_32cbc"),
        0x1D2AC: Stub(d1d2ac, 1, "fn_1d2ac", in_frame),
        0x549DC: Stub(fill_stub(bad, 0, 0), 3, "fn_549dc", in_frame),
        0x459EC: Stub(v459, 3, "fn_459ec", in_frame),
        0x1C838: Stub(0, 2, "fn_1c838", rec_view(1, 80)),
        0x1C7C4: Stub(0, 2, "fn_1c7c4", rec_view(1, 80)),
        0x1C8D0: Stub(fill_stub(bad, fill_ret, 1), 3, "fn_1c8d0", in_frame),
        0x37F90: Stub(answer_stub(answer), 2, "fn_37f90", in_frame),
        0x5AC1C: Stub(local, 0, "fn_5ac1c"),
        0x04024: Stub(sp, 0, "fn_04024"),
        0x1C3F8: Stub(0, 1, "fn_1c3f8", in_frame),
        0x1C32C: Stub(0, 1, "fn_1c32c", in_frame),
        0x1C36C: Stub(0, 4, "fn_1c36c", rec_view(3, 88)),
        0x1C400: Stub(0, 2, "fn_1c400", rec_view(1, 88)),
        0x57844: Stub(0, 8, "fn_57844", frame_printf),
    }
    return add(Scenario("ip27flr4.fn_1d368." + name, 0x1D368, args=(ARGS, mode), ram=RAM, init=init, regs={"gp": GP}, dev=dict(DEV),
                        stubs=stubs, ret_bits=0, patch=list(patch), note=notes, budget=2000000))


def image(n):
    return [(0xDD090, (0xC00000001FC00000 + n).to_bytes(8, "big")), (0xDD098, (0xC00000001FC00000).to_bytes(8, "big"))]


scenario("image_too_big", [4], 3, patch=image(0xE0001), notes="an image one byte over 0xe0000: a message and nothing else")
scenario("image_at_limit", [4, 6], 3, patch=image(0xE0000), notes="an image of exactly 0xe0000 bytes is accepted")
scenario("low_stack", [4], 3, kind=0, sp=0, notes="no kind word and a stack below the limit: a message and return")
scenario("no_kind_no_nodes", [], 3, kind=0, notes="no kind word, a stack above the limit, no nodes: two messages, then the missing-kind message")
scenario("no_kind", [4, 6], 3, kind=0, notes="no kind word: the nodes are held, then the missing-kind message")
scenario("dead_node", [3, 0x8001, 5], 3, d1d2ac=[1, 0], notes="the second node (a negative halfword) does not answer: its number is printed")
scenario("read_settings", [4, 6], 1, kind=2, bad=(None,), notes="mode 1 reads each node's settings; matching rows, kind 2")
scenario("read_settings_fail", [4, 6], 1, kind=1, fill_ret=[0, -1], notes="mode 1: the second read fails and the command returns")
scenario("edit_settings", [9, 10], 2, notes="mode 2 edits the first node's settings once and returns")
scenario("copy_settings_all_fields", [20 + i for i in range(12)], 3, kind=1, bad=list(range(11)) + [None], v459=[-1, 0],
         notes="mode 3: twelve rows, each differing in a different Hub value (the last in none), the nibble read skipped for some")
for tag, ans in (("Y", b"Y"), ("n", b"n"), ("none", None)):
    scenario("answer_" + tag, [4, 6], 3, bad=(0, None), answer=ans, notes="rows differ: the answer " + tag)
scenario("local_node", [4, 5], 3, local=5, notes="the local node is in the list: the first is held, then the second stops the command")
scenario("one_node", [8], 3, kind=2, notes="one node is flashed with the update routine, not the address pair")
scenario("kind_zero_two_nodes", [4, 6], 3, kind=0, notes="kind word zero with a good stack and two nodes")
scenario("kind_other", [4, 6], 3, kind=3, notes="a kind of 3 uses two stack words nobody wrote")
scenario("kind_one_no_nodes", [], 3, kind=1, notes="no nodes: the address pair is made and released with no per-node calls")
scenario("many_nodes", [i + 1 for i in range(34)], 3, kind=2, notes="34 nodes: the 33rd and 34th are dropped")
