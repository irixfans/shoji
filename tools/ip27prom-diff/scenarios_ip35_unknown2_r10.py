"""Package ip35-unknown2-r10 of the IP35 PROM rebuild: the link error detection test and its table entry (0x344b8, 0x349dc)
in ip35/prom/src/diag.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count (neither
runs before a timed wait). Callees are stubs; a stack address is never logged.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, M64, dword

IDENT = 0x9200000001680120
ERRORS = 0x9200000001680100
PLATFORM = 0x9000000014000000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def print_view(m, a):
    # The messages take no, one or two values after the format: log only those, not what the registers happen to hold.
    return a[:{0xC00000001FC7C9F8: 3, 0xC00000001FC7CA88: 2}.get(a[0], 1)]


def far_chip_stubs(reads, writes, up=1):
    """Stubs for the far chip's register accesses: `reads` is a list of (status, value) for 0x5875c in call order (the
    value goes to the out word), `writes` the statuses of 0x58714."""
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
        0x58714: Stub(ret=[s & M64 for s in writes], args=4),
        0x34ABC: Stub(ret=lambda m, a: 150 + (a[0] & 0xFF), args=1),
        0x69728: Stub(ret=lambda m, a: 0x7000 + (a[0] & 0xFF), args=1),
        0x6967C: Stub(ret=0, args=3),
        0x6280C: Stub(ret=lambda m, a: (a[0] << 16) | a[1], args=2),
        0x64258: Stub(ret=0x31, args=2),
        0x680CC: Stub(ret=0x55, args=3, view=print_view),
    }


def case(name, mode, reads, writes=(0, 0), errors=0x0505, up=1, note=""):
    add(Scenario(name="unknown2_r10.check_link_error_detection." + name, function=0x344B8, args=(mode,),
                 dev={IDENT: 0x1234_5678_9ABC_DEF0, ERRORS: errors}, stubs=far_chip_stubs(reads, writes, up),
                 note=note or "the far chip's identity picks the hub or router test; each access's status ends it with that code"))


HUB = 0x3012 << 12
ROUTER = 0x3017 << 12
HUB_VALUE = 0xFEDC_0000_0000_0A5A
RTR_REG0 = lambda ports: (ports << 52) | 0x3017000 | 0x123

# mode 2 skips everything, link down says so
for mode in (2,):
    case("skip%d" % mode, mode, [(0, 0)])
for mode in (0, 1, 3):
    case("link_down.m%d" % mode, mode, [(0, 0)], up=0)

# the hub: flip bit 0 of 0x680018 and read it back, then the error counts
for mode in (0, 3):
    for errors in (0x0000, 0x0001, 0x0100, 0x0505, 0xFFFF, 0xFF00_00FF_0000_0000):
        case("hub.m%d.e%x" % (mode, errors & 0xFFFF), mode, [(0, HUB | 0x1_0000_0000_0000_0), (0, HUB_VALUE), (0, HUB_VALUE ^ 1)], errors=errors,
             note="the hub test passes its three accesses; both error counts zero is code 152, else 0")
for k in range(3):
    for status in (-1, -4, -9, -12):
        reads = [(0, HUB), (0, HUB_VALUE), (0, HUB_VALUE)]
        writes = [0, 0]
        if k == 0:
            reads[1] = (status, HUB_VALUE)
        elif k == 1:
            writes[0] = status
        else:
            reads[2] = (status, HUB_VALUE)
        case("hub_fail%d.s%d" % (k, -status), 1, reads, writes)

# a router: bit (ports - 1) of register 0x30 flipped, whatever the port count
for ports in (1, 6, 15, 0):
    for mode in (1, 3):
        case("router.p%d.m%d" % (ports, mode), mode,
             [(0, ROUTER), (0, RTR_REG0(ports)), (0, 0x8000_0000_0000_0003), (0, 0x8000_0000_0000_0003)],
             errors=0x0200 if ports % 2 else 0x0003)
case("router.noerrors", 1, [(0, ROUTER), (0, RTR_REG0(4)), (0, 5), (0, 5)], errors=0)
for k in range(4):
    for status in (-2, -7):
        reads = [(0, ROUTER), (0, RTR_REG0(3)), (0, 0x70), (0, 0x70)]
        writes = [0]
        if k == 0:
            reads[1] = (status, RTR_REG0(3))
        elif k == 1:
            reads[2] = (status, 0x70)
        elif k == 2:
            writes = [status]
        else:
            reads[3] = (status, 0x70)
        case("router_fail%d.s%d" % (k, -status), 3, reads, writes)

# neither: reported with the value read back and code 255
for ident in (0, 0x3011 << 12, 0x3013 << 12 | 0xFFF, 0xFFFF_FFFF_FFFF_FFFF, 0x1_3012_000, 0x7_0000_3017_000 | 5):
    case("unknown_chip.%x" % (ident & 0xFFFFF), 1, [(0, ident)], errors=0x0101,
         note="an identity that is neither a hub nor a router: printed with the word read back, then code 255")


# ---- 0x349dc: the platform register's bits 15:12 pick the test or the "Not implemented" message
for i, vals in enumerate([[0x0000], [0x1000], [0x5000], [0xF000], [0x8000], [0x4000, 0x4000], [0x4000, 0x8000, 0x8000],
                          [0x4000, 0x0000, 0x8000], [0x4000, 0x8000, 0x4000], [0x4000, 0x8000, 0x0000], [0x4FFF, 0x4000],
                          [0xFFFFFFFFFFFF4000, 0x8123, 0x8000], [0x4000, 0xF000, 0xF000], [0x4000, 0x2000, 0x8000]]):
    add(Scenario(name="unknown2_r10.run_link_error_test_unless_ip34.%d" % i, function=0x349DC, dev={PLATFORM: vals},
                 stubs={0x344B8: Stub(ret=0x1234 + i, args=1), 0x680CC: Stub(ret=0x55 + i, args=2, view=lambda m, a: a[:2])},
                 note="the test with mode 1 unless the nibble is 4, giving its result; else a name chosen by the second and third reads, giving the print's result"))
