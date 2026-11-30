"""Package diag-r5 of the IP35 PROM rebuild: more diagnostics routines in ip35/prom/src/diag.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def gp_table(slots):
    return [(GP + k, dword(v)) for k, v in slots.items()]


# ---- 0x45578: four records of seven words, the first word 0x201ff and the next four zero
for i, fill in enumerate((0, 0xFF, 0xA5)):
    rec = BUF + 0x100 * i
    add(Scenario(name="diag_r5.init_four_records.%d" % i, function=0x45578, args=(rec,), ram=RAM, ret_bits=0,
                 init=[(rec, bytes([fill]) * 1024)], out=[(rec + 768, 128)],
                 note="the words at +784 + 28k (k < 4) set to 0x201ff, and the four after each cleared; the others kept"))

# ---- 0x3a1ec: store a popped value at a popped address, report a value that does not read back
ADDR = BUF + 0x200
GP_STORE = gp_table({-31280: 0xC00000001FC3D28C, -31392: 0xC00000001FC680CC, -31400: POOL})


def text_view(m, a):
    return a[:4]


for i, (value, keep) in enumerate([(0x1234, False), (M64, False), (0, False), (1 << 63, False), (0x1234, True)]):
    add(Scenario(name="diag_r5.report_readback_mismatch.%d" % i, function=0x3A1EC, args=(BUF + 0x40 * i,), ram=RAM, ret_bits=0,
                 regs={"gp": GP}, init=[(ADDR, dword(0xDEAD))] + GP_STORE, out=[(ADDR, 8)],
                 stubs={0x3D28C: Stub(ret=[value, ADDR], args=1), 0x680CC: Stub(ret=0, args=4, view=text_view)},
                 note="the value stored at the address; the message only when the read back differs (this model reads back what was stored)"))
# a store that does not read back: the address is a device that always reads 5
for i, value in enumerate((5, 6, M64)):
    add(Scenario(name="diag_r5.report_readback_mismatch.dev%d" % i, function=0x3A1EC, args=(BUF,), ret_bits=0,
                 regs={"gp": GP}, ram=RAM, init=GP_STORE, dev={0x9200000001000000: 5},
                 stubs={0x3D28C: Stub(ret=[value, 0x9200000001000000], args=1), 0x680CC: Stub(ret=0, args=4, view=text_view)},
                 note="a store to a register that reads 5: the message names the value, the address and 5 unless the value is 5"))

# ---- 0x327c0: "Sanity test passed." or "failed."
for i, (addr, flag, res) in enumerate([(0x1000, 0, 0), (0x1000, 1, 5), (1 << 33, 1, M64), (127 << 33 | 0x44, 0, 1 << 63), (0x41 << 33, 3, 0),
                                       (M64, 1, M64 - 1), ((0x80 << 33) | 9, 0, 1), (0x3F << 33, 0xFFFE, 0x7FFFFFFFFFFFFFFF)]):
    node = (addr >> 33) & 0x7F
    add(Scenario(name="diag_r5.print_test_result.%d" % i, function=0x327C0, args=(0x4444 + i,), ret_bits=0,
                 dev={0x9200000001FC0000 + (node << 33): flag},
                 stubs={0x3D28C: Stub(ret=addr, args=1), 0x3A4C0: Stub(ret=0, args=2), 0x32264: Stub(ret=res, args=3),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: a[:2])},
                 note="0x32264 on bit 0 of the node register, the address and 1; its sign picks failed or passed"))

# ---- 0x343d8: the platform register's bits 15:12 pick the link diagnostic or the "Not implemented" message
REG = 0x9000000014000000
for i, vals in enumerate([[0x0000], [0x1000], [0x5000], [0xF000], [0x4000, 0x4000], [0x4000, 0x8000, 0x8000], [0x4000, 0x0000, 0x8000],
                          [0x4000, 0x8000, 0x4000], [0x4000, 0x8000, 0x0000], [0x4FFF, 0x4000], [0xFFFFFFFFFFFF4000, 0x8123, 0x8000],
                          [0x4000, 0xF000, 0xF000], [0x4000, 0x2000, 0x8000]]):
    add(Scenario(name="diag_r5.run_link_diag_unless_ip34.%d" % i, function=0x343D8, ret_bits=0, dev={REG: vals},
                 stubs={0x5F798: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=2, view=lambda m, a: a[:2])},
                 note="1 to 0x5f798 unless the nibble is 4; else a name chosen by the second and third reads: IP34, IP45 or IP35"))

# ---- 0x439b8: the count of error words with flags set, from a record or from the node registers
G1, G2, G3 = 0x9200000001FC0000, 0x9200000001FE0000, 0x9200000001F80000


def sparse(r, nibbles=16):
    x = 0
    for k in range(nibbles):
        if r.random() < 0.35:
            x |= r.getrandbits(4) << (4 * k)
    return x


def words(r):
    """Five words, each with flags in chosen places: the field tests are on bits 63:60, 61:60 / 57:56 / 53:52, 63, 63:48 and 63:48."""
    ws = [sparse(r), sparse(r), sparse(r), sparse(r), sparse(r)]
    ws[0] = ws[0] if r.random() < 0.5 else ws[0] & ((1 << 60) - 1)
    ws[1] = ws[1] if r.random() < 0.5 else ws[1] & ~(0x3 << 60 | 0x3 << 56 | 0x3 << 52)
    ws[2] = ws[2] if r.random() < 0.5 else ws[2] & ((1 << 63) - 1)
    ws[3] = ws[3] if r.random() < 0.5 else ws[3] & ((1 << 48) - 1)
    ws[4] = ws[4] if r.random() < 0.5 else ws[4] & ((1 << 48) - 1)
    return ws


GP_ERR = gp_table({-32272: G1, -32112: G2, -32104: G3})
REC = BUF + 0x1000
rng = random.Random(439)
for i in range(40):
    node = rng.choice([0, 1, 2, 5, 0x3F, 0x7F, 0x80, 0xFFFF])
    ws = words(rng)
    if i < 5:
        ws = [[0] * 5, [1 << 60, 0, 0, 0, 0], [0, 1 << 56, 0, 0, 0], [0, 0, 1 << 63, 0, 0], [0, 0, 0, 1 << 48, 1 << 48]][i]
    n = (node << 33) & M64
    offs = [(G1, 16), (G2, 16), (G1, 32), (G3, 64), (G3, 72)]
    dev = {(b + n + o) & M64: w for (b, o), w in zip(offs, ws)}
    add(Scenario(name="diag_r5.count_node_error_flags.reg%d" % i, function=0x439B8, args=(node, 0), ram=RAM, regs={"gp": GP}, init=GP_ERR, dev=dev,
                 note="five node registers (+16 and +32 of two blocks, +64 and +72 of a third) counted by their flag fields"))
    init = b"".join(dword(ws[k]) if k != 5 else b"" for k in range(5))
    recb = bytearray(80)
    for off, w in zip((8, 24, 40, 56, 64), ws):
        recb[off:off + 8] = dword(w)
    add(Scenario(name="diag_r5.count_node_error_flags.rec%d" % i, function=0x439B8, args=(node, REC), ram=RAM, regs={"gp": GP}, init=[(REC, bytes(recb))] + GP_ERR,
                 note="the same five words from a record at +8, +24, +40, +56 and +64"))

# ---- 0x25c90: the link CB error check
TBL = BUF + 0x4000
ERR_GP = gp_table({-31608: POOL, -32488: 0x9200000001608008, -32496: 0x9200000001680100})
ERR_COUNT_REG = 0x9200000001680100


def err_case(name, far0, near0, far1, near1, byte32=1, near=0x1111, mode=0, fail_at=None, port=3, rec_a=1, rec_b=2, junk=0):
    direct = byte32 == 1 and near == 0
    word = lambda c: (c << 8) | (junk & 0xFFFFFFFFFFFF00FF)
    seq = [word(far0)] + ([] if direct else [word(near0)]) + [word(0)] * 64 + [word(far1)] + ([] if direct else [word(near1)])

    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == fail_at:
            return (-1 - n % 9) & M64
        m.model.write(a[3], dword(seq[n]))
        return 0

    init = [(TBL + (rec_a << 10) + 32, bytes([byte32])), (TBL + (rec_a << 10) + 36, word32(0x1234)), (TBL + (rec_a << 10) + 192, b"\x81")]
    dev = {0x9200000001608008: 0xABCD << 43 | 5}
    if direct:
        dev[ERR_COUNT_REG] = [word(near0), word(near1)]

    def target_view(m, a):
        return a[:3]

    add(Scenario(name="diag_r5.link_cb_error_diag." + name, function=0x25C90, args=(mode, TBL, rec_a, port, rec_b, near, 0x2222), ram=RAM,
                 regs={"gp": GP}, init=init + ERR_GP, dev=dev, out=[(TBL, 4096)],
                 stubs={0x5875C: Stub(ret=read, args=4, view=target_view), 0x34ABC: Stub(ret=lambda m, a: 150 + (a[0] & 0xFF), args=1),
                        0x6280C: Stub(ret=lambda m, a: (a[0] << 16) | a[1], args=2), 0x6B530: Stub(ret=2, args=0),
                        0x62750: Stub(ret=0, args=3), 0x69728: Stub(ret=lambda m, a: 0x7000 + (a[0] & 0xFF), args=1),
                        0x6967C: Stub(ret=0, args=3), 0x64258: Stub(ret=0, args=2), 0x680CC: Stub(ret=0, args=2, view=lambda m, a: a[:2])},
                 note="counts read from the far then the near side around 64 reads; growth of 6 or more is reported, marks the records and returns a code"))


def word32(v):
    return v.to_bytes(4, "big")


err_case("mode2", 0, 0, 0, 0, mode=2)
for i, (f0, n0, f1, n1) in enumerate([(0, 0, 0, 0), (5, 9, 10, 14), (5, 9, 11, 14), (5, 9, 10, 15), (5, 9, 11, 15), (255, 0, 255, 0), (0, 200, 0, 206),
                                      (10, 10, 4, 4), (250, 3, 255, 3), (0, 0, 6, 0), (0, 0, 5, 6)]):
    for byte32 in (1, 0, 7):
        for near in (0, 0x1111):
            err_case("count%d.b%d.n%d" % (i, byte32, near != 0), f0, n0, f1, n1, byte32=byte32, near=near, port=i, junk=0xFF000000FFFF0000 if i % 2 else 0)
for k in list(range(0, 8)) + [30, 65, 66, 67]:
    for byte32, near in ((1, 0x1111), (0, 0x1111), (1, 0)):
        err_case("fail%d.b%d.n%d" % (k, byte32, near != 0), 3, 4, 3, 4, byte32=byte32, near=near, fail_at=k)
err_case("same_record", 1, 1, 9, 1, rec_a=2, rec_b=2)
err_case("same_record_near", 1, 1, 1, 9, rec_a=2, rec_b=2, byte32=0)
err_case("port31", 1, 1, 1, 9, byte32=0, port=31)
err_case("port35", 1, 1, 9, 1, byte32=0, port=35)
