"""Scenarios for the diag routines 0x2d51c, 0x2dae8, 0x2de80, 0x2de9c, 0x2df2c, 0x2e350 and 0x443d0: the Hub logic self test check,
the router and Hub send-data error tests with their quiet entries, the access error to diagnostic code map and the widget's module
and slot. Callees are stubs, so each scenario runs one routine on SGI's bytes and on the rebuild."""
import random

from fuzz import FZ, rand_bytes
from harness import M64, Scenario, Stub
from scenarios import GP, add, frame_printf, in_frame

NI_REV = 0x9200000001600000
NI_ERR_COUNTS = 0x9200000001608088
NI_PORT_STATUS = 0x9200000001608008
NI_ERR_INJECT = 0x9200000001600110
ENTRY_SP = 0xFFFFFFFF80F00000 - 0x1000


def stub(off, ret=0, n=4):
    return off, Stub(ret, n, "fn_%05x" % off, in_frame)


def printf():
    return 0x57844, Stub(0, 8, "fn_57844", frame_printf)


def code_maker(m, a):
    """0x537d8: the class in bits 31:16 and the code."""
    return ((a[0] << 16) | a[1]) & M64


def common_stubs():
    return dict([stub(0x569A8, [0x77], 0), stub(0x5AA80, [3], 0), stub(0x53744, 0, 3), stub(0x58A40, 0, 3), stub(0x537D8, code_maker, 2),
                 stub(0x548B0, 0, 2), stub(0x2DE9C, lambda m, a: (a[0] * 3 + 0x40) & M64, 1), stub(0x58AC4, lambda m, a: 0x9000 + (a[0] & 0xfff), 1),
                 printf()])


def noise(seed):
    r = random.Random(seed)
    return [(ENTRY_SP - 0x400 + 8 * k, r.getrandbits(64).to_bytes(8, "big")) for k in range(128)]


# 0x2d51c: the scan read (a failure, a signature and a status), the revision and the signature compared with the revision's.
SIG_OLD, SIG_NEW, SIG_REV3 = 0x62D3FE5C, 0x0CA50FB762D3FE5C, 0xFFFFFFFF943762FF


def scan_fields(sig, status):
    """0x2cc84: the 62-bit signature at bit 192 and the 2-bit status at bit 254."""
    return lambda m, a: sig if a[1] == 192 else status


def lbist(label, mode, rev, sig, status, scan=0):
    st = common_stubs()
    st.update([stub(0x2CCE0, scan, 5), stub(0x2CC84, scan_fields(sig, status), 3)])
    add(Scenario("ip27_diag_r4.fn_2d51c.run_hub_lbist_" + label, 0x2D51C, args=(2, mode), regs={"gp": GP}, stubs=st, ret_bits=64,
                 dev={NI_REV: rev << 4 | 0xA00}, note="the scan read, status and signature checks for each hub revision"))


lbist("scan_failed", 3, 2, 0, 2, scan=M64 - 4)
lbist("bad_status", 3, 2, SIG_OLD, 1)
lbist("bad_status_quiet", 0, 3, SIG_OLD, 0)
lbist("rev2_old_signature", 3, 2, SIG_OLD, 2)
lbist("rev2_new_signature", 1, 2, SIG_NEW, 2)
lbist("rev2_bad_signature", 3, 2, SIG_OLD + 1, 2)
lbist("rev3_signature", 3, 3, SIG_REV3, 2)
lbist("rev3_bad_signature", 0, 3, SIG_OLD, 2)
lbist("unknown_rev_print", 3, 5, SIG_OLD, 2)
lbist("unknown_rev_quiet", 2, 0, SIG_OLD, 2)


# 0x2dae8 and 0x2df2c: the Hub's registers are read through 0x53954 and written through 0x5390c, each answering from a list per register:
# (error, value). A read with no value leaves the buffer as it was.
def reg_script(table):
    tag = object()

    def f(m, a):
        seq = table.get(a[2])
        if not seq:
            return 0
        n = m.state[(tag, a[2])] = m.state.get((tag, a[2]), -1) + 1
        err, val = seq[min(n, len(seq) - 1)]
        if val is not None:
            m.model.write(a[3], val.to_bytes(8, "big"))
        return err & M64
    return f


def writes(table):
    tag = object()

    def f(m, a):
        seq = table.get(a[2], [0])
        n = m.state[(tag, a[2])] = m.state.get((tag, a[2]), -1) + 1
        return seq[min(n, len(seq) - 1)] & M64
    return f


STALE = "a chip type other than 0 and 1 returns a stack word nobody wrote: SGI's at its sp+8, the rebuild's own frame's"
E = M64 - 3
HUB, RTR, OTHER = 0, 1, 2


def data_test(fn, name, label, mode, kind, link=1, reads=None, wr=None, counts=0x0302, port=3, junk=None, stale=False, preload=None):
    """`kind` is the low nibble the network status read answers; `counts` the word at 0x608008; `reads`/`wr` give the error of
    named registers' accesses."""
    reads = dict(reads or {})
    reads.setdefault(0x600000, [(0, None if kind is None else kind)])
    reads.setdefault(0x608088, [(0, 0x10), (0, counts)])
    reads.setdefault(0x600110, [(0, 0x55)])
    reads.setdefault(0, [(0, port << 46 | 0x77)])
    reads.setdefault(0x30, [(0, 0xF0)])
    reads.setdefault(port << 16 | 8, [(0, counts)])
    st = common_stubs()
    st.update([stub(0x2DF18, link, 0), (0x53954, Stub(reg_script(reads), 4, "fn_53954", in_frame)),
               (0x5390C, Stub(writes(dict(wr or {})), 4, "fn_5390c", in_frame))])
    dev = {NI_PORT_STATUS: counts, NI_ERR_COUNTS: preload if preload is not None else 0x0001, NI_ERR_INJECT: 0x10}
    add(Scenario("ip27_diag_r4.fn_%05x.%s_%s" % (fn, name, label), fn, args=(mode,), regs={"gp": GP}, stubs=st, ret_bits=64, dev=dev,
                 init=noise(fn + len(label)) if stale else [], expect_divergence=STALE if stale and fn == 0x2DF2C else "", note="the local link's chip type, each register access failing, the counters zero or not"))


for fn, name, hub_reg in ((0x2DAE8, "router_send_data_error_test", 0x600110), (0x2DF2C, "hub_send_data_error_test", 0x608088)):
    data_test(fn, name, "mode_skip", 2, HUB)
    data_test(fn, name, "link_down", 3, HUB, link=0)
    data_test(fn, name, "link_down_quiet", 1, HUB, link=0)
    data_test(fn, name, "hub_counts", 3, HUB, counts=0x0300)
    data_test(fn, name, "hub_counts_quiet", 1, HUB, counts=0x0004)
    data_test(fn, name, "hub_no_counts", 3, HUB, counts=0)
    data_test(fn, name, "hub_read_fails", 1, HUB, reads={hub_reg: [(E, None)]})
    data_test(fn, name, "hub_write_fails", 3, HUB, wr={0x600110: [E], 0x600400: [E - 1]})
    data_test(fn, name, "hub_reread_fails", 3, HUB, reads={hub_reg: [(0, 0x10), (M64 - 7, None)]})
    data_test(fn, name, "router_counts", 3, RTR, counts=0x0105)
    data_test(fn, name, "router_no_counts", 1, RTR, counts=0)
    data_test(fn, name, "router_port_zero", 3, RTR, port=0, counts=0x0001)
    data_test(fn, name, "router_first_read_fails", 3, RTR, reads={0: [(E, None)]})
    data_test(fn, name, "router_second_read_fails", 3, RTR, reads={0x30: [(E, None)]})
    data_test(fn, name, "router_write_fails", 3, RTR, wr={0x30: [E], (3 << 16) | 0x88: [E]})
    data_test(fn, name, "router_last_read_fails", 3, RTR, reads={3 << 16 | 8: [(M64 - 8, None)]})
    data_test(fn, name, "router_data_write_fails", 3, RTR, wr={0x30: [E]})
    data_test(fn, name, "router_reread_fails", 3, RTR, reads={0x30: [(0, 0xF0), (E - 5, None)]})
    data_test(fn, name, "router_port_write_fails", 1, RTR, wr={3 << 16 | 0x88: [E - 2]})
    data_test(fn, name, "status_read_fails_hub", 3, None, preload=0x20 | 0)
    data_test(fn, name, "status_read_fails_router", 3, None, preload=1)
    data_test(fn, name, "other_chip", 3, OTHER, counts=0x0200, stale=True)
    data_test(fn, name, "other_chip_quiet", 1, 7, counts=0x0001, stale=True)

# the quiet entries: the test with mode 1
for off, target, nm in ((0x2DE80, 0x2DAE8, "router_send_data_error_test_quiet"), (0x2E350, 0x2DF2C, "hub_send_data_error_test_quiet")):
    for ret in (0, 5, M64 - 9):
        add(Scenario("ip27_diag_r4.fn_%05x.%s_%x" % (off, nm, ret & 0xffff), off, regs={"gp": GP}, stubs=dict([stub(target, ret, 1)]), ret_bits=64,
                     note="the mode handed on and the result returned"))

# 0x2de9c: every error of the table, and numbers outside it, with the 32-bit sum the code takes
for err in (0, -1, -2, -3, -4, -5, -6, -7, -8, -9, -10, 1, 100, -0x7FFFFFFF, 0x7FFFFFFF, -0x80000000, 0x100000000 - 3, 0xFFFFFFFF, 0x100000000):
    add(Scenario("ip27_diag_r4.fn_2de9c.diag_code_for_access_error_%d" % err, 0x2DE9C, args=(err & M64,), regs={"gp": GP},
                 stubs=dict([stub(0x537D8, code_maker, 2)]), real=(0x2DEE0,), ret_bits=64, note="each case of the table, the first and last out of range, and a number whose 32-bit sum wraps"))


# 0x443d0: the module variable chosen by the flag word, its number stored as 16 bits, the slot's low nibble stored as 32.
def widget(label, win, flag, module, slot_ret, crossbow=1):
    st = dict([stub(0x58B60, 0, 5), stub(0x55590, module, 1), stub(0x41B68, crossbow, 1), stub(0x419CC, slot_ret, 2)])
    add(Scenario("ip27_diag_r4.fn_443d0.widget_module_and_slot_" + label, 0x443D0, args=(win, FZ, FZ + 8), regs={"gp": GP}, stubs=st, ret_bits=64,
                 ram=[(FZ, FZ + 0x1000)], init=[(FZ, bytes(range(1, 17)))], out=[(FZ, 16)], dev={0x9000000010000090: flag},
                 note="either module variable, a module number wider than 16 bits, a slot with high bits"))


widget("flag_set", 0x0000_0A0F_0000_0000 | 0x0C00_0000, 1, 7, 0x2B)
widget("flag_clear", 0x0000_0012_0000_0000 | 0x0900_0000, 0, 0x12345, 0xF7)
widget("flag_high", 0xFFFF_FF55_FFFF_FFFF, 0x80000000, M64 - 2, 0x0F)
widget("wide_slot", 0x0000_0001_0F00_0000, 0, 3, 0x123456789)
