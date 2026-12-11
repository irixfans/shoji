"""Package monitor-1 of the IP35 PROM rebuild: the debug monitor routines in ip35/prom/src/monitor.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; the node registers are scripted devices.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, mix, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- the routines that return a constant
for off, name in ((0x1AF0C, "return_zero_a"), (0x1AF14, "return_zero_b"), (0x1B014, "return_zero_c"), (0x1B714, "return_minus_one")):
    add(Scenario(name="monitor.%s" % name, function=off, args=(0x55, 0x66), note="a constant, whatever the arguments"))

# ---- 0x3d648: the word at +8 of a 16-byte entry, plus an offset
TBL = BUF + 0x100
for i, (idx, off, w) in enumerate([(0, 0, 0x1234), (3, 8, 0xFFFFFFFF), (2, M64, 0x80000000), (1, 0x10000, 0), (5, 0x7FFFFFFF, 0xFFFF0001)]):
    add(Scenario(name="monitor.table_entry_address.%d" % i, function=0x3D648, args=(idx, off, TBL), ram=RAM,
                 init=[(TBL + 16 * idx + 8, word(w))], note="the entry's word is zero-extended, not sign-extended, before the offset is added"))

# ---- 0x14b84 and 0x14c8c: toggling symbol table lookup
RECP = BUF + 0x400
LOCAL = 0x9600000000002000


def toggle(i, f0, cpu, rec, ptr, wrap=False):
    node = LOCAL | (cpu << 33)
    return Scenario(name="monitor.toggle_symbol_lookup%s.%d" % ("_command" if wrap else "", i), function=0x14C8C if wrap else 0x14B84, ram=RAM,
                    init=[(RECP + 48, dword(ptr))], dev={node + 208: rec}, dev_default=lambda m, a, w: 0,
                    stubs={0x3A20: Stub(ret=f0, args=0), 0x3A14: Stub(ret=0, args=1), 0x6B5D0: Stub(ret=cpu, args=0), 0x680CC: Stub(ret=0, args=1)},
                    ret_bits=0, note="bit 13 set: off and cleared; else on when the record has a table pointer; else not available")


for i, (f0, cpu, rec, ptr) in enumerate([(0x2000, 0, 0, 0), (0x2FFF, 3, RECP, 5), (0, 0, 0, 0), (0, 2, RECP, 0), (0x10, 5, RECP, 0x9000), (0xFFFFFFFF, 1, RECP, 1)]):
    add(toggle(i, f0, cpu, rec, ptr))
    add(toggle(i, f0, cpu, rec, ptr, wrap=True))

# ---- 0x14ca8
ARGS = BUF + 0x800
BLOCK = BUF + 0xC00
for i, flag in enumerate((1, 0, 5, 0)):
    add(Scenario(name="monitor.status_bit_command.%d" % i, function=0x14CA8, args=(ARGS, flag), ram=RAM,
                 init=[(ARGS + 8, dword(BLOCK)), (BLOCK, bytes(range(1, 64)))], out=[(BLOCK, 64)], ret_bits=0,
                 stubs={0x3D28C: Stub(ret=0x1234 + i, args=1), 0x41D8C: Stub(ret=0, args=2), 0x3A20: Stub(ret=[0xFFFF, 0x4000][i % 2], args=0), 0x3A14: Stub(ret=0, args=1)},
                 note="with the flag the node popped from the arguments and the block word go to 0x41d8c; without it +32 is zeroed and bit 14 cleared"))

# ---- 0x14d00
for i, (flag, f0, val) in enumerate([(1, 0, 0x12345678), (1, 0, 0xFFFFFFFF80000000), (0, 0x10000, 0), (0, 0, 0), (0, 0xFFFEFFFF, 0), (0, M64, 0)]):
    add(Scenario(name="monitor.verbose_command.%d" % i, function=0x14D00, args=(BUF, flag), ret_bits=0,
                 stubs={0x3D28C: Stub(ret=val, args=1), 0x3A44: Stub(ret=0, args=1), 0x3A20: Stub(ret=f0, args=0), 0x680CC: Stub(ret=0, args=2)},
                 note="with the flag the popped word, as 32 bits, sets or clears bit 16; without it bit 16 is reported as on or off"))


# ---- 0x145bc: the value and name come from the command, or the value from a prompt
def fill(text):
    def f(m, a):
        m.model.write(a[1], text + b"\0")
        return 0
    return f


def text_view(m, a):
    return (a[0],) + tuple(bytes(m.model.read(p, 16)).hex() if p else 0 for p in a[1:3]) + a[3:]


for flags in range(8):
    for got in (0, 1):
        if flags & 1 and got:
            continue
        add(Scenario(name="monitor.set_named_value_command.f%d_%d" % (flags, got), function=0x145BC, args=(BUF + 0x40, flags), ram=RAM, ret_bits=0,
                     stubs={0x3C7A4: Stub(ret=fill(b"vaLue" if flags & 1 else b"nAme"), args=2, view=lambda m, a: (a[0],)),
                            0x3D28C: Stub(ret=0xFFFFFFFF00000005 + flags, args=1), 0x6B5D0: Stub(ret=9, args=0),
                            0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0], bytes(m.model.read(a[1], 8)).hex())),
                            0x43968: Stub(ret=got, args=2, view=lambda m, a: (a[1],)), 0x64F90: Stub(ret=0, args=4, view=lambda m, a: (a[0], a[3]))},
                     note="bit 0 value text, bit 1 name text, bit 2 node from the command; no value text means a prompt, and no answer ends it"))

# ---- 0x156ec
add(Scenario(name="monitor.print_directory_states", function=0x156EC, ret_bits=0, stubs={0x680CC: Stub(ret=0, args=1)}, note="ten texts through the formatter"))

# ---- 0x14f58 and 0x14d9c: the node word accessors
NB = 0x9200000001800000
PW = 0x96000000020DF200


def regs_dev(node, which, pend_bit, pending):
    n = node << 33
    alt = 0x200000 if which & 2 else 0
    return {NB + n + 0x98 + alt: (1 << pend_bit) if pending else (M64 ^ (1 << pend_bit))}


for i, (node, which, pending, word_value) in enumerate([(0, 0, 1, 0x12345678), (1, 1, 1, 0xFFFFFFFF), (2, 2, 1, 0x80000001), (3, 3, 1, 7), (5, 0, 0, 1), (4, 1, 0, 1), (7, 2, 0, 1), (6, 3, 0, 1)]):
    n = node << 33
    alt = 0x200000 if which & 2 else 0
    bit = 12 + (which & 1)
    dev = regs_dev(node, which, bit, pending)
    dev[(0x96000000020DF200 + (which << 2)) | n] = word_value
    add(Scenario(name="monitor.read_node_word_if_ready.%d" % i, function=0x14F58, args=(node, which), dev=dev, dev_default=lambda m, a, w: 0,
                 note="the pending bit set: its number is written and the word read back; clear: -1"))

for i, (node, which, busy, value) in enumerate([(0, 0, [0], 0x11), (1, 1, [1, 0], 0xFFFFFFFF), (2, 2, [1, 1, 1, 0], 7), (3, 3, [0], 0x80000000), (4, 0, [1], 5), (5, 3, [1, 1, 0], 0)]):
    n = node << 33
    alt = 0x200000 if which & 2 else 0
    bit = 14 + (which & 1)
    seq = [(1 << bit) if b else 0 for b in busy]
    dev = {NB + n + 0x98 + alt: seq}
    ticks = [0, 10, 20, 30] if i < 4 else [0, 50_000, 100_000, 100_001, 200_000, 300_000]
    add(Scenario(name="monitor.write_node_word_after_wait.%d" % i, function=0x14D9C, args=(node, which, value), dev=dev, dev_default=lambda m, a, w: 0,
                 stubs={0x6B73C: Stub(ret=ticks, args=0)}, on_dev_write=None,
                 note="polls the busy bit until it clears or 100 ms pass, then writes the bit number and the word"))
