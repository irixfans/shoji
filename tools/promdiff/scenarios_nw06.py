"""Seeded scenarios for package nw06: 30 routines of the CPU PROM's monitor commands in 0x18cec-0x1c09c (module number and NIC, ELSC switches,
password and console, NVRAM dump and edit, Hub error spool, config print, flash erase). Every callee is a stub; the strings come from SGI's data
through the gp slots, so no set-up is needed for them."""
import random

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import GP, NODE_RAM, PUTC, add, in_frame

BUF = FZ + 0x400
STR = FZ + 0x2000
OUT = FZ + 0x3000
SLOTS = FZ + 0x4000
MAPPED = 0xC00000001FC00000
FLAG = 0x9000000010000090       # the word gp-30880 points at (a device register)
KB = 0x9200000001000020         # the doubleword gp-30912 points at
IRQ = 0x9200000001000098        # gp-30872


def run_index(m, st):
    """The number of this call within the current run: a stub's state is reset when a run starts (each run has its own model)."""
    if st[0] is not m.model:
        st[0], st[1] = m.model, 0
    st[1] += 1
    return st[1] - 1


def scripted(n, draw, view=None):
    """A callee with `n` arguments. `draw(r)` gives (result, [(argument index, bytes)]) for one call, twelve of them drawn when the scenario is made and
    replayed in order in each run, so the stock and rebuilt runs see the same answers."""
    def fac(r):
        script, st = [draw(r) for _ in range(12)], [None, 0]

        def f(m, a):
            res, writes = script[run_index(m, st) % 12]
            for idx, data in writes:
                m.model.write(a[idx], data)
            return res & M64
        return f
    return ("callrng", n, fac) if view is None else ("callrngview", n, fac, view)


def ordered(n, options):
    """A callee whose k-th call answers one of `options[k]` (and the last list's for later calls)."""
    def fac(r):
        script, st = [r.choice(o) for o in options], [None, 0]
        return lambda m, a: script[min(run_index(m, st), len(script) - 1)] & M64
    return ("callrng", n, fac)


def pick(n, vals):
    return scripted(n, lambda r: (r.choice(vals), []))


def seq(n, vals):
    """A callee that answers `vals` in order, then the last one for every later call."""
    def fac(r):
        st = [None, 0]
        return lambda m, a: vals[min(run_index(m, st), len(vals) - 1)] & M64
    return ("callrng", n, fac)


def writer(n, idx, size, vals, text=None, view=None):
    """A callee that writes `size` random bytes (or a string from `text`) at its argument `idx` and answers one of `vals`."""
    return scripted(n, lambda r: (r.choice(vals), [(idx, r.choice(text) + b"\0" if text is not None else rand_bytes(r, size))]), view)


def ptr_writer(n, idx, ptrs, vals, count=4):
    """A callee that writes `count` doublewords drawn from `ptrs` at its argument `idx` and answers one of `vals`."""
    return scripted(n, lambda r: (r.choice(vals), [(idx, b"".join(r.choice(ptrs).to_bytes(8, "big") for _ in range(count)))]))


def bytes_view(idx, size):
    """The call's arguments with the `size` bytes at argument `idx` appended: the bytes a stub was asked to write."""
    return lambda m, a: in_frame(m, a) + (bytes(m.model.read(a[idx], size)),)


def wview(n, idx, size, vals):
    return scripted(n, lambda r: (r.choice(vals), []), bytes_view(idx, size))


def cview(n, idx, vals):
    def view(m, a):
        s = b""
        while len(s) < 40:
            c = bytes(m.model.read(a[idx] + len(s), 1))
            if c == b"\0":
                break
            s += c
        return in_frame(m, a) + (s,)
    return scripted(n, lambda r: (r.choice(vals), []), view)


def skip_ptr(m, a):
    """The arguments without the one pointing at the byte the stub wrote (index 2)."""
    return in_frame(m, a)[:2] + in_frame(m, a)[3:]


ERR = (-1, -2, 0, 1)
PF = "printf"
BUFS = [bytes(r) for r in (b"", b"a", b"A", b"b", b"B", b"ab", b"AB", b"x", b"1234", b"12345678")]
BYTE_W = lambda vals: scripted(4, lambda r: (r.choice(vals), [(2, rand_bytes(r, 1))]), skip_ptr)    # 0x3d138: a byte read into the buffer


def cstr_(m, p):
    s = b""
    while len(s) < 40:
        c = bytes(m.model.read(p + len(s), 1))
        if c == b"\0":
            break
        s += c
    return s


# 0x18cec: the two callees answer 0, a negative number or a positive one.
fuzz("nw06.fn_18cec.read_id_block", 0x18CEC, 10, lambda r: (r.getrandbits(64), BUF), {0x3E054: pick(3, (0, 0, 1, -5, 7)), 0x3DED8: pick(4, (0, 0, -1, 3))},
     noise=False, ret_bits=64, out=[(BUF, 16)], init=lambda r, a: [(BUF, rand_bytes(r, 16))], note="each callee answering zero, negative and positive")
fuzz("nw06.fn_18d6c.show_module_nic", 0x18D6C, 8, lambda r: (), {0x4010: (0, "a"), 0x18CEC: writer(2, 1, 8, (0, 0, -1, -5)), 0x3AB30: (1, "s"), 0x57844: PF},
     noise=False, ret_bits=64, note="the NIC read and printed, and the error text")
fuzz("nw06.fn_18dcc.write_byte_1802", 0x18DCC, 10, lambda r: (r.getrandbits(32), r.getrandbits(64)), {0x3D2A8: pick(1, (0, 0, -1)), 0x3A64C: wview(4, 2, 1, (0, 0, -3))},
     noise=False, ret_bits=64, note="a failure at each call and none; the byte written")
fuzz("nw06.fn_18e18.partition_command", 0x18E18, 10, lambda r: (BUF, r.choice((0, 1, 2))), {0x32CBC: (1, "a"), 0x4010: (0, "a"), 0x18DCC: pick(2, (0, -1)), 0x4F0D0: (1, "s"), 0x57844: PF},
     noise=False, ret_bits=64, note="set and read, the parsed value narrowed to 32 bits")

# 0x190b8: records in node RAM. `nasid` 0 or 2 puts the hub record, the board record and the chain entries in the node's window.
def boards(nasid):
    nb = NODE_RAM + (nasid << 32)
    hub, t, q, r17, roth, s2a, s2b = nb + 0x1000, nb + 0x1400, nb + 0x1800, nb + 0x2000, nb + 0x2100, nb + 0x3000, nb + 0x3400

    def init(r, a):
        w = [(nb + 0x2048, (0x300).to_bytes(8, "big")), (nb + 0x300 + 20, (r.choice((0, 0x40, 0x40, 0x40))).to_bytes(4, "big")),
             (hub + 10, bytes([r.getrandbits(8)])), (hub + 32, r.choice((0x0001, 0x0005)).to_bytes(2, "big")),
             (t + 60, r.choice((0xFFFF, nasid, nasid)).to_bytes(2, "big")), (t + 64, (s2a - nb).to_bytes(4, "big")),
             (s2a + 5, bytes([r.choice((49, 49, 17, 3))])), (s2a + 10, bytes([r.getrandbits(8)])), (s2a + 32, r.choice((1, 7)).to_bytes(2, "big")),
             (q + 120, r.choice((0xFFFF, nasid)).to_bytes(2, "big")), (q + 124, (s2b - nb).to_bytes(4, "big")),
             (s2b + 5, bytes([r.choice((49, 49, 3))])), (r17 + 5, b"\x11"), (roth + 5, b"\x03"), (a[1], bytes(64))]
        return w
    return nb, (hub, t, q, r17, roth), init


for nasid in (0, 2):
    nb, (hub, t, q, r17, roth), init = boards(nasid)
    fuzz("nw06.fn_190b8.find_boards.n%d" % nasid, 0x190B8, 80, lambda r, nasid=nasid: (nasid, OUT, 6),
         {0x4667C: (2, "z"), 0x45884: ordered(2, [(hub, hub, hub, hub, 0)]), 0x50320: ordered(2, [(t, t, t, 0), (q, q, 0)]), 0x46F64: (1, "b"), 0x18FF4: ptr_writer(3, 1, [r17, roth], (-1, 0, 1, 2, 3)), 0x18F44: (1, "b"), 0x57844: PF},
         noise=False, ret_bits=64, ram=[(FZ, FZ + 0x10000), (nb, nb + 0x40000)], init=init, out=[(OUT, 64)], dev=lambda r, a: {FLAG: r.choice((0, 0, 0, 1))},
         note="the hub, board and chain records of a node: the flag set, kinds 17 and 49, the router lookup, the loop over the entries")


# 0x193a8: the flag word, the mode and the six records the 0x190b8 callee names.
RECS = [FZ + 0x5000 + 0x100 * k for k in range(4)]
fuzz("nw06.fn_193a8.module_command", 0x193A8, 40, lambda r: (BUF, r.choice((0, 1, 1, 1, 2))),
     {0x4010: (0, "s"), 0x46DC0: (1, "s"), 0x5AC1C: (0, "s"), 0x58B60: (5, "s"), 0x55590: (1, "s"), 0x32CBC: (1, "a"), 0x4EC64: pick(2, (-1, 0, 1)), 0x57844: PF,
      0x190B8: ptr_writer(3, 1, [0] + RECS, (-1, 0, 0, 0), 6),
      0x581B4: (3, "z"), 0x2C8D8: writer(2, 1, 4, (0,)), 0x55104: (4, "z"), 0x2C2D4: (2, "s")}, noise=False, ret_bits=64,
     init=lambda r, a: [(BUF + 8, (BUF + 0x100).to_bytes(8, "big")), (BUF + 0x100, r.choice((0, 1, 1)).to_bytes(4, "big"))] + [(x + 32, rand_bytes(r, 2)) for x in RECS],
     dev=lambda r, a: {FLAG: r.choice((0, 1, [1, 0, 1, 0, 1, 0], [1, 0, 0, 0, 0, 0], [0, 1, 0, 1, 0, 1]))}, note="mode 1 and the others, the flag word both ways and changing under the call, the six-record loop")

# 0x195c8, 0x19668, 0x19724, 0x1979c: the password and debug switch commands.
fuzz("nw06.fn_195c8.write_name", 0x195C8, 12, lambda r: (r.getrandbits(32), STR), {0x3D2A8: pick(1, (0, 0, -1)), 0x3A64C: wview(4, 2, 4, (0, 0, -2))}, noise=False, ret_bits=64,
     init=lambda r, a: [(STR, r.choice(BUFS) + b"\0" + rand_bytes(r, 8))], note="strings shorter and longer than four bytes, padded with spaces")
fuzz("nw06.fn_19668.password_command", 0x19668, 12, lambda r: (STR, r.choice((0, 1))),
     {0x4010: (0, "s"), 0x32560: writer(2, 1, 0, (0,), BUFS), 0x195C8: cview(2, 1, (0, 0, -1)), 0x1957C: writer(2, 1, 0, (0, 0, -1), BUFS), 0x3AB30: (1, "s"), 0x57844: PF},
     noise=False, ret_bits=64, note="set and read, failures from each callee")
fuzz("nw06.fn_19724.write_two_bytes", 0x19724, 12, lambda r: (r.getrandbits(32), r.getrandbits(64), r.getrandbits(64)),
     {0x3D2A8: pick(1, (0, 0, -1)), 0x3A64C: wview(4, 2, 1, (0, 0, -1))}, noise=False, ret_bits=64, note="a failure at each of the three calls and none")
fuzz("nw06.fn_1979c.debug_switches_command", 0x1979C, 24, lambda r: (STR, r.choice((0, 1))),
     {0x4010: (0, "s"), 0x32CBC: (1, "a"), 0x19724: pick(3, (0, -1)), 0x25D0C: writer(3, 1, 0, (0, -1)), 0x3AB30: (1, "s"), 0x57844: PF}, noise=False, ret_bits=64,
     note="set and read, narrowing to bytes, failures")
fuzz("nw06.fn_19878.print_bits", 0x19878, 6, lambda r: (r.getrandbits(64) if r.random() < 0.5 else r.choice((0, 0xFF, 0x80, 1)),), {0x32D00: (1, "z"), 0x57844: PF},
     noise=False, ret_bits=64, note="each bit of the low byte")
fuzz("nw06.fn_19920.show_switches", 0x19920, 10, lambda r: (), {0x4010: (0, "s"), 0x25D0C: scripted(3, lambda r: (r.choice((0, 0, -1)), [(1, rand_bytes(r, 1)), (2, rand_bytes(r, 1))])),
     0x25C88: pick(1, (-1, 0, 5, 0xAA)), 0x3AB30: (1, "s"), 0x19878: (1, "z"), 0x32D00: (1, "z"), 0x57844: PF}, noise=False, ret_bits=64, note="each failure and the full table")

# 0x19a0c and 0x19bc4: the NVRAM dump and edit. The parse results are a count then an address; the bytes come back from 0x3d138.
ADDRS = (0, 0x10, 0x3F8, 0x7F0, 0x7FF, 0x800, 0x1000, 0xFFFFFFFF)
fuzz("nw06.fn_19a0c.nvram_dump", 0x19A0C, 24, lambda r: (BUF, r.choice((0, 1, 2, 3))),
     {0x32CBC: seq(1, (1, 3, 5, 17, 33)), 0x4010: (0, "s"), 0x4D61C: pick(1, (0, 0, 0, 0, 1)), 0x3D138: BYTE_W((0, 0, 0, 0, -1)),
      0x3AB30: (1, "s"), 0x57844: PF}, noise=False, ret_bits=0, note="a count of one to 33 from an address, past a full line, past 0x7ff, aborted and failed")
fuzz("nw06.fn_19a0c.nvram_dump_long", 0x19A0C, 6, lambda r: (BUF, r.choice((2, 3))),
     {0x32CBC: seq(1, (40, 0x10)), 0x4010: (0, "s"), 0x4D61C: (1, "z"), 0x3D138: BYTE_W((0,)), 0x3AB30: (1, "s"), 0x57844: PF}, noise=False, ret_bits=0, note="more than two lines of 16 bytes")
fuzz("nw06.fn_19a0c.nvram_dump_fail", 0x19A0C, 6, lambda r: (BUF, r.choice((2, 3))),
     {0x32CBC: seq(1, (40, 0x10)), 0x4010: (0, "s"), 0x4D61C: (1, "z"), 0x3D138: BYTE_W((0, 0, 0, -1)), 0x3AB30: (1, "s"), 0x57844: PF}, noise=False, ret_bits=0, note="a read failing in the middle of a line")
for i in range(6):
    fuzz("nw06.fn_19a0c.nvram_dump_addr%d" % i, 0x19A0C, 4, lambda r, i=i: (BUF, r.choice((0, 1, 2, 3))),
         {0x32CBC: seq(1, (3, ADDRS[i + 2], ADDRS[i], ADDRS[i])), 0x4010: (0, "s"), 0x4D61C: (1, "z"), 0x3D138: (4, "z"), 0x3AB30: (1, "s"), 0x57844: PF},
         noise=False, ret_bits=0, note="the address at each edge of the NVRAM")
fuzz("nw06.fn_19bc4.nvram_edit", 0x19BC4, 40, lambda r: (BUF, r.choice((0, 1, 2, 3, 4))),
     {0x32CBC: seq(1, (2, 0x20, 0x7FE, 0x41, 3)), 0x4010: (0, "s"), 0x3D138: BYTE_W((0, 0, 0, -1)),
      0x37F90: writer(2, 0, 0, (0, 1, 1, 1, 1), (b"", b"1f", b"A", b"g", b"7", b"zz", b"fF", b"8Z", b"/", b"@", b"G")), 0x57AFC: (3, "a"), 0x3A64C: wview(4, 2, 1, (0, 0, 0, -1)), 0x3AB30: (1, "s"), 0x57844: PF},
     noise=False, ret_bits=0, note="the read-and-write mode over each first byte, the fill mode with a count, the range edge and failures")
for i in range(6):
    fuzz("nw06.fn_19bc4.nvram_edit_addr%d" % i, 0x19BC4, 6, lambda r, i=i: (BUF, r.choice((0, 1, 2, 3, 4))),
         {0x32CBC: seq(1, (3, 0x55, ADDRS[i], ADDRS[i])), 0x4010: (0, "s"), 0x3D138: (4, "z"), 0x37F90: writer(2, 0, 0, (1,), (b"1f",)), 0x57AFC: (3, "a"),
          0x3A64C: wview(4, 2, 1, (0,)), 0x3AB30: (1, "s"), 0x57844: PF}, noise=False, ret_bits=0, note="the address at each edge of the NVRAM")

# 0x1a2d0 to 0x1a614: the ELSC input ring and its console loop.
def ring(r, a):
    head = r.choice((0, 5, 127, 0xFFFFFFFF, 0xFFFFFF80))
    idx = head if r.random() < 0.4 else r.choice((0, 5, 6, 127, 0xFFFFFFFF, 0xFFFFFF80, 0xFFFFFFFA))
    return [(BUF - 130, rand_bytes(r, 300)), (BUF + 132, head.to_bytes(4, "big")), (BUF + 136, idx.to_bytes(4, "big"))]


def fill_ring(n, vals):
    """The first two calls leave the write index somewhere new; later ones fail, so the wait ends."""
    def fac(r):
        script, st = [(r.choice(vals), r.choice((0, 5, 6, 127, 0xFFFFFFFF))) for _ in range(2)], [None, 0]

        def f(m, a):
            i = run_index(m, st)
            if i >= 2:
                return (-1) & M64
            m.model.write(BUF + 132, script[i][1].to_bytes(4, "big"))
            return script[i][0] & M64
        return f
    return ("callrng", n, fac)


fuzz("nw06.fn_1a2d0.ring_get", 0x1A2D0, 24, lambda r: (BUF,), {0x1A35C: fill_ring(1, (0, 1, -10, -10, -1))}, noise=False, ret_bits=64, init=ring, out=[(BUF + 128, 12)],
     note="data waiting, empty then filled, waits failing and retried, the index wrap")
fuzz("nw06.fn_1a4fc.ring_ready", 0x1A4FC, 12, lambda r: (BUF,), {0x1A35C: fill_ring(1, (0, 1, -1))}, noise=False, ret_bits=64, init=ring, note="data waiting, empty, empty then filled")
fuzz("nw06.fn_1a578.console_ready", 0x1A578, 3, lambda r: (), {0x4010: (0, "a"), 0x1A4FC: (1, "b")}, noise=False, ret_bits=64, note="the current node's ring")
fuzz("nw06.fn_1a5f0.console_get", 0x1A5F0, 3, lambda r: (), {0x4010: (0, "a"), 0x1A2D0: (1, "a")}, noise=False, ret_bits=64, note="the current node's ring")
fuzz("nw06.fn_1a614.elsc_console", 0x1A614, 12, lambda r: (),
     {0x1A578: pick(0, (0, 1)), 0x1A5F0: seq(0, (1, 2, 4, 3)), 0x4010: (0, "a"), 0x1A554: (3, "b"), 0x5AD88: (1, "z"), 0x57844: PF}, noise=False, ret_bits=64,
     dev=lambda r, a: {IRQ: r.choice((0, 0x10, 0x10, 0x1F))}, note="the interrupt bit set and clear, a message waiting or not, bytes then a 3")
fuzz("nw06.fn_1a6f8.elsc_command", 0x1A6F8, 14, lambda r: (STR, r.choice((0, 1))),
     {0x4010: (0, "z"), 0x32560: (2, "z"), 0x4791C: (2, "b"), 0x541C0: pick(2, (-1, 0)), 0x1A614: (0, "s"), 0x1A5F0: seq(0, (1, 2, 3)), 0x4D61C: pick(1, (0, 0, 7)),
      0x1A5C0: (1, "z"), 0x1A59C: (0, "z"), 0x3AB30: (1, "s"), 0x57844: PF}, noise=False, ret_bits=64, note="a command with and without the prefix, a failure, the echo loop and its two exits")

# 0x1a890 to 0x1ac18: the Hub error spool and the CPU requests.
fuzz("nw06.fn_1a890.spool_entry", 0x1A890, 10, lambda r: (r.getrandbits(64), 0, MAPPED + PUTC), {PUTC: PF, 0x1A828: (2, "z"), 0x1A7F4: (1, "s")}, noise=False, ret_bits=64,
     note="read and write entries, the printed fields")
ROFF = 0x1000


def spool_dev(r, a):
    nb = 0x9200000001800000 + (a[0] << 32)
    return {nb + 1064: r.choice((0, 1, 2, 3)), nb + 1048 + 8 * a[1]: r.choice((0, 0x1000 + 8, 0x2000 + 24, 0x2000 + 32))}


fuzz("nw06.fn_1a948.spool_dump", 0x1A948, 16, lambda r: (r.choice((0, 1, 2)), r.choice((0, 1)), MAPPED + PUTC), {PUTC: PF, 0x1A890: (3, "z")}, noise=False, ret_bits=64, dev=spool_dev,
     note="no size, each size, an empty and a short spool")
SELS = lambda: (b"a", b"A", b"b", b"B", b"ab", b"AB", b"x", b"")
for name, off in (("spool_command", 0x1AA54), ("nmi_command", 0x1AB30)):
    stubs = {0x32560: writer(2, 1, 0, (0,), BUFS), 0x32CBC: (1, "s"), 0x5AC1C: (0, "s"), 0x4CF50: writer(2, 0, 0, (0,), BUFS), 0x57844: PF, 0x1A948: (3, "a")}
    stubs[0x5566C] = ("call", 2, lambda m, a: int(bytes(m.model.read(a[0], 1)) != b"\0" and chr(a[1]).encode() in cstr_(m, a[0])))
    fuzz("nw06.fn_%05x.%s" % (off, name), off, 16, lambda r: (STR, r.choice((0, 1, 2, 3))), stubs, noise=False, ret_bits=64,
         dev=lambda r, a: {KB: r.choice((0, 1))}, note="the selection text a, A, b, B, both and none; the default by the word at gp-30912")
fuzz("nw06.fn_1ac18.reset_command", 0x1AC18, 4, lambda r: (STR,), {0x32CBC: (1, "s"), 0x57844: PF}, noise=False, ret_bits=64, note="the node's two request words")

# 0x1b600 to 0x1badc: the config print, NIC prints.
fuzz("nw06.fn_1b600.print_config", 0x1B600, 6, lambda r: (BUF,), {0x57844: PF, 0x1B444: (2, "a")}, noise=False, ret_bits=64,
     init=lambda r, a: [(BUF, rand_bytes(r, 40))], note="the two speeds divided by a million, the config word")
fuzz("nw06.fn_1b680.config_command", 0x1B680, 20, lambda r: (STR, r.choice((0, 1, 2, 3))),
     {0x32CBC: pick(1, (0, 1, 2)), 0x5AC1C: pick(0, (0, 1, 2)), 0x549DC: (3, "z"), 0x1B600: (1, "a"), 0x57844: PF, 0x0411C: (1, "a"), 0x1B444: (2, "a"), 0x459EC: pick(3, (-1, 0, 0)),
      0x1C838: pick(2, (-1, 0, 0))}, noise=False, ret_bits=64, dev=lambda r, a: {KB: r.choice((0, 1))}, note="this node and another, the two failures")
fuzz("nw06.fn_1b7a4.router_nic_command", 0x1B7A4, 10, lambda r: (STR, r.choice((0, 1))),
     {0x32CBC: (1, "s"), 0x216F8: writer(2, 1, 8, (0, 0, -1)), 0x24008: (1, "s"), 0x57844: PF}, noise=False, ret_bits=64, note="a node named and the default, a failure")
fuzz("nw06.fn_1badc.nic_command", 0x1BADC, 10, lambda r: (STR, r.choice((0, 1))),
     {0x32CBC: (1, "s"), 0x5AC1C: (0, "s"), 0x562CC: writer(3, 2, 8, (0, 0, -1)), 0x57844: PF}, noise=False, ret_bits=64, note="a node named and the local one, a failure")

# 0x1be78: the flash sector erase and check, in each mode.
fuzz("nw06.fn_1be78.flash_erase_sectors", 0x1BE78, 36, lambda r: (BUF, r.choice((0, 1, 0x8000, 0x4000, 0xC000, 0xFFFF, 0x1_0003, r.getrandbits(16)))),
     {0x0ADAC: (1, "z"), 0x0A4EC: (3, "z"), 0x0A394: pick(2, (0, 0, 0, 0, 0, 0, 0, 0, -1))}, noise=False, ret_bits=64,
     init=lambda r, a: [(BUF + 8, r.choice((0, 1, 2, 2, 3, 0xFFFFFFFF)).to_bytes(4, "big"))], note="each mode, the last two sectors, a failed check")
