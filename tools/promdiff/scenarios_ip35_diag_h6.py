"""Package ip35-diag-h6 of the IP35 PROM rebuild: the hub send data error test (0x34b70) in ip35/prom/src/diag.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count (the test
runs before no timed wait). Callees are stubs; a stack address is never logged.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, M64, dword

CTRL = 0x9200000001680018
COUNTS = 0x9200000001680120

HUB = 0x3012 << 12
ROUTER = 0x3017 << 12
CTRL_VALUE = 0x0123_4567_89AB_CDE6


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def print_view(m, a):
    # The messages take no, one or two values after the format: log only those, not what the registers happen to hold.
    return a[:{0xC00000001FC7C9A0: 3, 0xC00000001FC7C9F8: 3, 0xC00000001FC7CA18: 2}.get(a[0], 1)]


def stubs(reads, writes, up=1):
    """`reads` is a list of (status, value) for 0x5875c in call order (the value goes to the out word), `writes` the
    statuses of 0x58714, which also log the value written."""
    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        status, value = reads[min(n, len(reads) - 1)]
        if value is not None:
            m.model.write(a[3], dword(value))
        return status & M64

    return {
        0x34B50: Stub(ret=up, args=0),
        0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]),
        0x58714: Stub(ret=[s & M64 for s in writes], args=4, view=lambda m, a: a[:4]),
        0x34ABC: Stub(ret=lambda m, a: 150 + (a[0] & 0xFF), args=1),
        0x69728: Stub(ret=lambda m, a: 0x7000 + (a[0] & 0xFF), args=1),
        0x6967C: Stub(ret=0, args=3),
        0x6280C: Stub(ret=lambda m, a: (a[0] << 16) | a[1], args=2),
        0x64258: Stub(ret=0x31, args=2),
        0x680CC: Stub(ret=0x55, args=3, view=print_view),
    }


def case(name, mode, reads, writes=(0, 0), up=1, note=""):
    add(Scenario(name="diag_h6.check_send_data_error_detection." + name, function=0x34B70, args=(mode,),
                 dev={CTRL: CTRL_VALUE, COUNTS: 0x5A5A}, stubs=stubs(reads, writes, up),
                 note=note or "the far chip's identity picks the hub or router test; each access's status ends it with that code"))


def router_reg0(ports):
    return (ports << 52) | 0x3017000 | 0x123


# mode 2 skips everything, a link that is down says so
case("skip", 2, [(0, 0)])
for mode in (0, 1, 3):
    case("link_down.m%d" % mode, mode, [(0, 0)], up=0)

# the hub: the control register's bit 0 flipped, all ones written, then the error counts read back
for mode in (0, 3):
    for counts in (0x0000, 0x0001, 0x0100, 0xFFFF, 0xABCD_0000_0000_0502):
        case("hub.m%d.c%x" % (mode, counts & 0xFFFF), mode, [(0, HUB | 0x777), (0, 0x99), (0, counts)],
             note="the hub test passes its three accesses; both error counts zero is code 152, else 0")
for k in range(3):
    for status in (-1, -4, -9):
        reads = [(0, HUB), (0, 0x99), (0, 0x0101)]
        writes = [0]
        if k == 0:
            reads[1] = (status, 0x99)
        elif k == 1:
            writes = [status]
        else:
            reads[2] = (status, 0x0101)
        case("hub_fail%d.s%d" % (k, -status), 1, reads, writes)

# a router: the register named by its port count plus one written, bit 0 flipped, register 0x30 written back as read
for ports in (0, 1, 6, 15):
    for mode in (1, 3):
        case("router.p%d.m%d" % (ports, mode), mode,
             [(0, ROUTER), (0, router_reg0(ports)), (0, 0x8000_0000_0000_0003), (0, 0x0200 if ports % 2 else 0x0003)])
case("router.noerrors", 1, [(0, ROUTER), (0, router_reg0(4)), (0, 5), (0, 0)])
case("router.noerrors.m3", 3, [(0, ROUTER), (0, router_reg0(9)), (0, 5), (0, 0xFF00)])
case("router.ignored_read", 1, [(0, ROUTER), (0, router_reg0(7)), (-3, None), (0, 0x0001)],
     note="the read of register 0x30 has its status ignored: its write sends back what the register 0 read left")
for k in range(5):
    for status in (-2, -7):
        reads = [(0, ROUTER), (0, router_reg0(3)), (0, 0x70), (0, 0x0101)]
        writes = [0, 0]
        if k == 0:
            reads[1] = (status, router_reg0(3))
        elif k == 1:
            writes = [status]
        elif k == 3:
            writes = [0, status]
        elif k == 4:
            reads[3] = (status, 0x0101)
        case("router_fail%d.s%d" % (k, -status), 3, reads, writes,
             note="a failed access gives the code for its status; the first two of the router's are not reported")

# neither: reported with the value read back and code 255
for ident in (0, 0x3011 << 12, 0x3013 << 12 | 0xFFF, 0xFFFF_FFFF_FFFF_FFFF, 0x1_3012_000, 0x7_0000_3017_000 | 5):
    case("unknown_chip.%x" % (ident & 0xFFFFF), 1, [(0, ident)],
         note="an identity that is neither a hub nor a router: printed with the word read back, then code 255")
