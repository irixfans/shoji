"""Scenarios for the O2 PROM rebuild (`run.py --machine ip32`): the first-stage loader, then post1.

Inputs are synthetic, from the specs and the rebuild's source; nothing of SGI's is stored here. The PROM's code is 32-bit:
addresses are the sign-extended forms the R4000 family's 64-bit registers hold. The rebuild is not laid out function for
function, so a scenario runs SGI's routine at its offset and the rebuild's item the address map names for it (o2image.py).
"""
import struct

from harness import Scenario, Stub

ALL = []

R32 = 32
K0 = 0xFFFFFFFF80000000


def add(scn):
    ALL.append(scn)
    return scn


# ---- the five ARCS routines the firmware patches in: each calls the re-entry with its reason

for n, off in enumerate((0x15F0, 0x161C, 0x1648, 0x1674, 0x16A0), 2):
    add(Scenario(name="slot.%d" % n, function=off, ret_bits=R32, stubs={0x100: Stub(ret=0x1234)},
                 reach=(("CALL", "reenter", n, 0),), note="calls the re-entry at 0xbfc00100 with reason %d and 0" % n))


# ---- the segment finder over generated images in RAM

IMG = K0 + 0x10000            # where the image sits, as the window's base address
IMG_SIZE = 0x2000
DESC = K0 + 0x3000            # the window record: base, end, alignment, flash size (the rebuild reads the first three)
NAME_AT = K0 + 0x3100         # a NUL-terminated name, 0x20 apart
NAMES = (b"post1", b"firmware", b"post")
RAM = [(K0, K0 + 0x40000)]

# (name, [(segment name, offset, body words, damage)]); damage: "", "header", "body", "magic", "odd-length", "empty-name"
CASES = {
    "good": [(b"post1", 0x200, 0x40, ""), (b"firmware", 0x400, 0x80, "")],
    "damaged-body-then-good-copy": [(b"post1", 0x200, 0x40, "body"), (b"post1", 0x800, 0x20, ""), (b"firmware", 0x400, 0x80, "")],
    "damaged-header": [(b"post1", 0x200, 0x40, "header"), (b"firmware", 0x400, 0x80, "")],
    "no-magic": [(b"post1", 0x200, 0x40, "magic"), (b"firmware", 0x400, 0x80, "")],
    "length-not-a-word-multiple": [(b"post1", 0x200, 0x40, "odd-length"), (b"firmware", 0x400, 0x80, "")],
    "empty-name-ends-the-list": [(b"post1", 0x200, 0x10, "empty-name"), (b"firmware", 0x400, 0x80, "")],
    "misaligned-segment": [(b"post1", 0x280, 0x40, ""), (b"firmware", 0x400, 0x80, "")],
    "name-prefixes": [(b"post", 0x200, 0x10, ""), (b"post11", 0x300, 0x10, ""), (b"post1", 0x400, 0x10, ""), (b"firmware", 0x600, 0x10, "")],
    "firmware-body-damaged": [(b"post1", 0x200, 0x40, ""), (b"firmware", 0x400, 0x80, "body")],
    "overlapping": [(b"post1", 0x200, 0x3f, ""), (b"firmware", 0x300, 0x3f, "")],
    "minimal-body": [(b"post1", 0x200, 1, ""), (b"firmware", 0x300, 1, "")],
    "runs-past-the-window": [(b"post1", 0x200, 0x40, ""), (b"firmware", 0x1f00, 0x100, "")],
    "empty-window": [],
}


def segment_image(spec):
    """The window's bytes: each segment with a header (SHDR at +8, length at +0xc, name length at +0x10, name at +0x14) whose sixteen
    words sum to zero and a body that does, damaged as the spec says."""
    img = bytearray(IMG_SIZE)
    for name, off, nwords, damage in spec:
        length = 0x40 + 4 * nwords + (1 if damage == "odd-length" else 0)
        seg = bytearray(0x40 + 4 * nwords)
        seg[8:12] = b"BAD!" if damage == "magic" else b"SHDR"
        seg[12:16] = struct.pack(">I", length)
        seg[16] = 0 if damage == "empty-name" else len(name)
        seg[20:20 + len(name)] = name
        for i in range(nwords - 1):
            seg[0x40 + 4 * i:0x44 + 4 * i] = struct.pack(">I", (0x1000193 * (i + 1) + off) & 0xFFFFFFFF)
        total = sum(struct.unpack(">%dI" % (nwords - 1), seg[0x40:0x40 + 4 * (nwords - 1)])) & 0xFFFFFFFF if nwords > 1 else 0
        seg[0x40 + 4 * (nwords - 1):0x44 + 4 * (nwords - 1)] = struct.pack(">I", -total & 0xFFFFFFFF)
        seg[0x3C:0x40] = struct.pack(">I", -sum(struct.unpack(">15I", seg[:0x3C])) & 0xFFFFFFFF)
        if damage == "header":
            seg[0x20] ^= 1
        if damage == "body":
            seg[0x44] ^= 1
        n = min(len(seg), IMG_SIZE - off)
        img[off:off + n] = seg[:n]
    return bytes(img)


def window_init(spec):
    names = [(NAME_AT + 0x20 * i, n + b"\0") for i, n in enumerate(NAMES)]
    return [(IMG, segment_image(spec)), (DESC, struct.pack(">IIII", IMG & 0xFFFFFFFF, (IMG + IMG_SIZE) & 0xFFFFFFFF, 0x100, 0x80000))] + names


for case, spec in CASES.items():
    init = window_init(spec)
    starts = [IMG + off for _, off, _, _ in spec]
    for cur in [0] + starts + [IMG + 0x80]:
        add(Scenario(name="finder.next.%s.%x" % (case, cur & 0xFFFF if cur else 0), function=0x17B8, args=(DESC, cur), ret_bits=R32, ram=RAM,
                     init=init, real=(0x18F4,), note="the segment after %s, or the first for 0" % hex(cur)))
    for p in [IMG + off for off in range(0, 0x1000, 0x80)]:
        if p == IMG or any(p - IMG <= off < p - IMG + 0x80 for _, off, _, _ in spec):
            # the rebuild takes the window's alignment where SGI's takes the window
            add(Scenario(name="finder.header.%s.%x" % (case, p & 0xFFFF), function=0x18F4, args=(DESC, p), ours_args=(0x100, p), ret_bits=R32,
                         ram=RAM, init=init, note="whether a header sits at the address"))
    for i, name in enumerate(NAMES):
        for after in [0] + starts[:2]:
            add(Scenario(name="finder.find.%s.%s.%x" % (case, name.decode(), after & 0xFFFF if after else 0), function=0x16D0,
                         args=(DESC, NAME_AT + 0x20 * i, after), ours_args=(DESC, NAME_AT + 0x20 * i, len(name), after),
                         ret_bits=R32, ram=RAM, init=init, real=(0x17B8, 0x18F4), note="the first segment after `after` with the name"))


# ---- reset: the vector, the warm start, the re-entry the firmware calls and the exception vectors
# Each run ends where the stock reset hands over (the loader's main, or the warm start's target), as a stub that stops.

PRID, STATUS, CONFIG, LLADDR, ERROREPC = (15, 0), (12, 0), (16, 0), (17, 0), (30, 0)
CRIME_CONTROL = 0xFFFFFFFFB4000008
CRIME_TIMER = 0xFFFFFFFFB4000038
LAMPS = 0xFFFFFFFFBF310008
BEV, SR_NMI = 0x400000, 0x180000
XFER = 0x58464552
R10K, R5K, RM52, RM7K = 0x0900, 0x2300, 0x2800, 0x2700
HAND_OVER = 0x3F00                # the address the warm start jumps to in the tests, and the vectors' handler
LOADER_MAIN = 0xA80
RESET_REAL = (0x8F0, 0x19B0)      # the stack builder and the cache initialisation run as code on both sides
WAIT = (0, 0x4000, 0x0006303C, 0x24060003)    # `dsll32 a2,a2,0` (a wait of 2^32 spins) becomes three spins, in both images: waits are not compared
RESET_RAM = [(K0, K0 + 0x100000)]
WARM_WAIT = 0x07F28008


def lamp_stop(count):
    """A blink loop never ends: stop at its `count`th write of the lamp register."""
    def on_write(m, ea, width, v):
        if ea == LAMPS:
            m.state["lamps"] = m.state.get("lamps", 0) + 1
            if m.state["lamps"] >= count:
                m.stopped = m.done = True
                m.mu.emu_stop()
    return on_write


def reset(name, cp0, note, **kw):
    kw.setdefault("stubs", {LOADER_MAIN: Stub(stop=True, args=2, view=lambda m, a: a + (m.r(25) & 0xFFFFFFFF,))})
    kw.setdefault("reach", (("CALL", "loader_main"),))
    kw.setdefault("budget", 1500000)
    return add(Scenario(name="reset." + name, function=kw.pop("function", 0), ret_bits=0, ram=RESET_RAM, real=RESET_REAL,
                        cp0={PRID: cp0[0], STATUS: cp0[1], CONFIG: cp0[2], LLADDR: cp0[3], ERROREPC: cp0[4]}, note=note, **kw))


for nm, prid, cfg in (("cold-r10000", R10K, 0x00010000), ("cold-r5000", R5K, 0x240), ("cold-rm52xx", RM52, 0x240),
                      ("cold-rm7000", RM7K, 0x240), ("cold-prid-other", 0x0B00, 0x240)):
    reset(nm, (prid, BEV, cfg, 0, 0), "a power-on start on this CPU: its set-up, cache and stack, then the loader's main", dev={CRIME_CONTROL: [0x100]})

reset("soft-reset", (R10K, BEV | 0x100000, 0x00010000, 0, 0), "Status bit 20 set: a soft reset", dev={CRIME_CONTROL: [0x100]})

HAND = {HAND_OVER: Stub(stop=True, args=2)}
XFER_RAM = [(K0 + 0x400, struct.pack(">I", XFER)), (K0 + 0x408, struct.pack(">I", 0xBFC03F00))]
for nm, rest in (("warm-xfer", dict(init=XFER_RAM)), ("warm-no-xfer", dict(on_dev_write=lamp_stop(4), reach=()))):
    reset(nm, (R10K, SR_NMI, 0, 0, 0x9FC00000), "an NMI start: the hand-off block's tag decides between its target and the blink", function=0,
          dev={CRIME_TIMER: [0, WARM_WAIT + 1, WARM_WAIT + 6]}, stubs=HAND, wordpatch=(WAIT,), budget=20000,
          **({"reach": ()} | rest if "reach" in rest else {"reach": (("CALL", "fn_03f00"),)} | rest))
# the wait ends when the timer reaches the constant: one tick short, then on it
reset("warm-delay-edge", (R10K, SR_NMI, 0, 0, 0x9FC00000), "the warm start's wait ends when the timer reaches its constant", init=XFER_RAM,
      dev={CRIME_TIMER: [0, WARM_WAIT - 1, WARM_WAIT]}, stubs=HAND, reach=(("CALL", "fn_03f00"),), budget=20000)
reset("warm-second-time", (R10K, SR_NMI, 0, 0x7D83, 0), "LLAddr holds the mark of an earlier warm start", init=XFER_RAM,
      dev={CRIME_TIMER: [0, WARM_WAIT + 1]}, stubs=HAND, reach=(("CALL", "fn_03f00"),), budget=20000)

for reason in (2, 3, 4, 5, 6, 7, 1, 0, 9):
    go = reason in (2, 3, 4, 5, 6, 7)
    reset("reenter.%d" % reason, (R10K, 0, 0x00010000, 0, 0), "the firmware's re-entry with start reason %d" % reason, function=0x100, args=(reason, 0),
          regs={25: 0xFFFFFFFFBFC00100}, dev={CRIME_CONTROL: [0x100]}, budget=1500000 if go else 20000,
          **({} if go else dict(wordpatch=(WAIT,), on_dev_write=lamp_stop(4), reach=())))

for n, vec in enumerate((0x200, 0x280, 0x300, 0x380)):
    add(Scenario(name="reset.vector.%d" % n, function=vec, ret_bits=0, regs={30: 0xFFFFFFFFBFC00000 | HAND_OVER}, stubs=HAND,
                 reach=(("CALL", "fn_03f00"),), note="the exception vector jumps to the handler in s8 with its number"))


# ---- the loader's main: find post1 and the firmware in the real flash, clear the lamps, enter post1; the serial recovery loader
# takes over when that fails. The run ends at the recovery loader's first access to a UART.

UART = 0xFFFFFFFFBF390000
POST1_AT = 0x4400
FINDER = (0x16D0, 0x1750, 0x17B8, 0x1874, 0x18F4)      # run as code on both sides: the rebuild inlines half of it


def stop_at_uart(m, ea, width):
    if UART <= ea < UART + 0x10000:
        m.stopped = m.done = True
        m.mu.emu_stop()
    return 0


def synthetic_post1(damage=""):
    """A `post1` segment of 0x20 body words with good sums, laid in the free flash at 0x70000."""
    seg = bytearray(segment_image([(b"post1", 0, 0x20, damage)])[:0x40 + 0x80])
    return bytes(seg)


def main_case(name, note, patch=(), ret=0, reason=3, battery=-1, copy_at=None, **kw):
    stubs = {POST1_AT: Stub(ret=ret, args=3)}
    if copy_at:
        stubs[copy_at] = Stub(ret=ret, args=3)
    add(Scenario(name="main." + name, function=LOADER_MAIN, args=(reason, battery & 0xFFFFFFFF), ret_bits=0, ram=RESET_RAM, real=FINDER,
                 dev_default=stop_at_uart, patch=list(patch), stubs=stubs, note=note, **kw))


BAD_WORD = struct.pack(">I", 0x12345678)
main_case("both-found", "post1 and the firmware are found: the lamps clear and post1 is entered with the reason, firmware and counter",
          reach=(("CALL", "fn_04400"),))
main_case("post1-returns-zero", "post1 returns 0: the loader goes on to the recovery loader without clearing the lamps again", ret=0,
          reach=(("DR",),))
main_case("post1-returns-one", "post1 returns nonzero: the lamps clear again, then the recovery loader", ret=1)
for r, b in ((2, 0), (0xFFFFFFFF, 5), (9, 0x7FFFFFFF)):
    main_case("arguments.%x.%x" % (r, b), "the reason and the counter reach post1 unchanged", reason=r, battery=b)
main_case("post1-body-bad", "post1's body sum fails: no copy is found, so the lamps clear and the recovery loader runs",
          patch=[(POST1_AT + 0x40, BAD_WORD)])
main_case("post1-header-bad", "post1's magic is wrong: it is not a segment", patch=[(POST1_AT + 8, b"BAD!")])
main_case("post1-body-bad-copy", "post1's body sum fails and a good copy follows later in the flash: the copy is entered",
          patch=[(POST1_AT + 0x40, BAD_WORD), (0x70000, synthetic_post1())], copy_at=0x70000, reach=(("CALL", "fn_70000"),))
main_case("post1-copy-only-after-good", "a good post1 first: a later copy is not looked at",
          patch=[(0x70000, synthetic_post1())], copy_at=0x70000, reach=(("CALL", "fn_04400"),))
main_case("firmware-header-bad", "the firmware segment's magic is wrong: it is not found", patch=[(0x9200 + 8, b"BAD!")])
main_case("firmware-body-bad", "the firmware's body sum is not looked at by the loader: it is still entered with it",
          patch=[(0x9200 + 0x40, BAD_WORD)], reach=(("CALL", "fn_04400"),))

# the finder's cases again through the loader's main, which reads the real flash: the real post1 and firmware are hidden (their magic
# changed) and a generated window of segments sits in the free flash at 0x70000
GEN_AT = 0x70000
for case, spec in CASES.items():
    hide = [(POST1_AT + 8, b"NONE"), (0x9200 + 8, b"NONE"), (GEN_AT, segment_image(spec))]
    ends = [GEN_AT + off for _, off, _, _ in spec]
    add(Scenario(name="main.window.%s" % case, function=LOADER_MAIN, args=(3, 7), ret_bits=0, ram=RESET_RAM, real=FINDER, dev_default=stop_at_uart,
                 patch=hide, stubs={at: Stub(ret=0, args=3) for at in ends}, note="post1 found by body-checked search and the firmware by name, in a generated window"))


# ---- post1's leaf routines: its TLB entries, the engine's queue wait and the cache set-up

ACCESSORS = (0x4FE0, 0x4FF0, 0x5000, 0x5010, 0x5028, 0x5038, 0x5054)    # SGI's one-instruction CP0 and TLB helpers, which ours inlines
LO0, LO1, HI = (2, 0), (3, 0), (10, 0)

for nm, lo0, lo1, hi in (
        ("valid", [0x1017, 0x2057, 0x3097, 0x40D7], [0x1057, 0x2097, 0x30D7, 0x4117], [0x8000A000 + 0x4000 * i for i in range(4)]),
        ("mixed", [0x1017, 0x2055, 0x3097, 0x40D5], [0x1055, 0x2097, 0x30D7, 0x4115], [0x8000A0FF, 0x80006001, 0x8000C0A5, 0x1FFF]),
        ("already-invalid", [0x1015] * 4, [0x1055] * 4, [0x8000A000] * 4)):
    add(Scenario(name="unmap_bank." + nm, function=0x5998, ret_bits=0, real=ACCESSORS, cp0={LO0: lo0, LO1: lo1, HI: hi},
                 reach=(("TLBWI",),), note="the four mapped pages of the memory sizing are marked invalid again, their other fields kept"))

MTE_STATUS = 0xFFFFFFFFB5004000
TIMER = 0xFFFFFFFFB4000038


def fifo(busy):
    """The engine's status word with `busy` queued commands (bits 24:18); the queue holds 64."""
    return busy << 18


def timer_ticks(m, ea, width):
    m.state["t"] = m.state.get("t", 0) + 20
    return m.state["t"]


for nm, slots, seq, wait in (("free", 4, [fifo(10)], False), ("exact", 8, [fifo(56)], False), ("zero-slots", 0, [fifo(64)], False),
                             ("full-queue", 64, [fifo(0)], False), ("waits-once", 8, [fifo(60), fifo(0)], True),
                             ("waits-until-exact", 30, [fifo(63), fifo(50), fifo(40), fifo(34)], True),
                             ("high-bits-of-status-ignored", 4, [0xFFFFFFFF & ~(0x7F << 18) | fifo(0)], False)):
    add(Scenario(name="wait_fifo." + nm, function=0x65F8, args=(slots,), ret_bits=0, real=(0x66B0,), dev={MTE_STATUS: seq, TIMER: timer_ticks},
                 reach=(("DR",),), note="spins on the engine's status until the queue has room for the commands" if wait else "the queue has room at once"))


def cfg(ic, dc, sc=0, extra=0):
    """Config with the primary caches' size fields (4 KiB << field) and the secondary cache's (512 KiB << field)."""
    return extra | sc << 16 | ic << 9 | dc << 6


# the cache and TLB set-up: the CPU implementation number picks the path (0x23 and 0x28 share one, 0x27 has its own, the rest take the default)
for nm, prid in (("r5000", R5K), ("rm52xx", RM52), ("rm52xx-b", RM52 + 0x100), ("rm7000", RM7K), ("r10000-takes-the-default", R10K), ("unknown", 0x0B00)):
    for cn, cf in (("small", cfg(0, 0)), ("32k", cfg(3, 3)), ("secondary-1m", cfg(3, 3, 1)), ("secondary-2m-with-bits-3-and-12-set", cfg(3, 3, 2, 0x1008))):
        add(Scenario(name="cache_init.%s.%s" % (nm, cn), function=0x6740, ret_bits=0, cp0={PRID: prid, CONFIG: cf}, ram=RESET_RAM, budget=1500000,
                     note="the caches' invalidation loops run over this CPU's sizes"))
