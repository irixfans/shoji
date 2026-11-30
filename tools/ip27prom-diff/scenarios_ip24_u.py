"""Seeded scenarios for package u: the 21 largest routines of the second slice (all SGI's instructions in assembly).

Every input comes from the seed, so a scenario reproduces from its name. The committed seeds are the ones that reached the most of each routine."""
import os

from harness import Stub  # noqa: E402
from scenarios_ip24 import A8, BUF, RAMJ, R0, R32, at, be, seeded, sx, word

RAMU = RAMJ + [(0xFFFFFFFFA87BF000, 0xFFFFFFFFA87C0000)]
ARENA = BUF + 0x2000
POOL = int(os.environ.get("IP24_U_POOL") or 0)


def arena(rng, n=0x300):
    """Words that are mostly 0, 1 and small, with a share of pointers into the arena and of random values."""
    out = []
    for i in range(0, n, 4):
        v = rng.choice((0, 0, 1, 2, 3, 7, 0xFF, 0x80, rng.randrange(64), ARENA + 4 * rng.randrange(0x100), BUF + 0x100 + 4 * rng.randrange(0x80), rng.getrandbits(32)))
        out.append(at(R0 + i, v))
    return out


def known(rng):
    """The pointer words the routines follow: the 336-byte host table, its count and the console record table."""
    return [word(0x5AF0, ARENA + 0x800), word(0x5AF4, rng.choice((1, 2, 3, 4))), word(0x6D20, rng.choice((0, 1))), word(0x74F0, 0)]


ONLY = os.environ.get("IP24_U_ONLY", "")


def u(name, off, args=None, init=None, **kw):
    if ONLY and name not in ONLY.split(","):
        return
    seeded("u." + name, off, tuple(range(POOL) if POOL else SEEDS.get(name, ())), args=args or (lambda r: (R0, R0 + 0x40, R0 + 0x80, R0 + 0xC0)),
           init=lambda r: arena(r) + known(r) + (init(r) if init else []), ram=RAMU, **kw)


def ptr_pair(m, a):
    """A callee that also hands back a record in v1, which 0x0b0f0 stores through."""
    m.w(3, ARENA + 0xA00)
    return ARENA + 0x400


SEEDS = {
    "poll_channel_status": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "draw_entries": (1, 2, 3, 5, 6, 7, 8, 9, 10, 13, 15, 16, 17, 19, 20, 21),
    "attach_slot": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "select_target": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16),
    "new_node": (2, 3, 4, 6, 9, 12, 13, 14, 15, 16, 17, 19, 20, 21, 22, 23),
    "start_command": (0, 1, 7, 8, 11, 14, 15, 16, 17, 19, 22, 25, 26, 27, 28, 29),
    "pool_alloc": (0, 1, 2, 3, 4, 6, 7, 10, 12, 13, 16, 17, 18, 19, 20, 21),
    "wait_ready": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "console_getc": (0, 2, 5, 6, 10, 11, 12, 14, 16, 19, 20, 25, 28, 29),
    "parse_path": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15, 17),
    "build_tree": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "service_stages": (0, 1, 2, 8, 10, 11, 13),
    "init_controllers": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "dispatch_command": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "host_table": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "host_event": (1, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 16, 17, 19, 20),
    "run_command": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "memory_tests": (0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16),
    "service_work": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "port_nodes": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
    "scan_targets": (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
}

CALLEES = {
    0x20024: (0x48B20, 0x10AB8, 0x1FFDC, 0x20440, 0x3CE24, 0x34CF0),
    0x421E0: (0x46B50, 0x46164, 0x3E6C4, 0x3E7CC, 0x46B68, 0x45898, 0x45A30, 0x45990, 0x45AB8, 0x479F0, 0x47A64, 0x46AF8, 0x3E6B0),
    0x1B204: (0x431F0, 0x2FE00, 0x38D50, 0x48B20, 0x3E400, 0x456A0),
    0x1D57C: (0x1F230, 0x1F320, 0x48B40, 0x1B784),
    0x2C284: (0x3CAC0, 0x42CE0, 0x3DD10, 0x44ACC, 0x441F8, 0x43038),
    0x1DA78: (0x1DDE4, 0x1CE00, 0x1C780, 0x1F4A0, 0x1DFE0, 0x2FEAC, 0x1CE84, 0x48B20, 0x1D9E4),
    0x42CE0: (0x42FC8, 0x4323C),
    0x1CF8C: (0x1F64C, 0x1F230, 0x10AB8, 0x1F320, 0x1D57C),
    0x3C2D0: (0x0BCF8, 0x1030C, 0x34D9C),
    0x346E4: (0x34420, 0x34244, 0x2C204, 0x344E4, 0x3436C, 0x44A50, 0x33A20, 0x441D0, 0x42CE0, 0x4419C, 0x43038),
    0x171C4: (0x15C40, 0x15C98, 0x16340, 0x4419C, 0x0B000, 0x44100, 0x441D0, 0x2C284, 0x0BEE8, 0x2C15C),
    0x07D9C: (0x063C0, 0x3E400, 0x42710, 0x1B784, 0x078EC, 0x1B204, 0x07B04, 0x07BE0, 0x07A78, 0x1B494, 0x3CAC0, 0x2FD34, 0x10AB8),
    0x22680: (0x48B20, 0x2254C, 0x31A08, 0x1B204, 0x23C48, 0x24444, 0x2486C, 0x43250, 0x23AF8, 0x48C78, 0x3DD10, 0x2485C, 0x246C0, 0x432BC, 0x223B8, 0x2478C, 0x225FC),
    0x06660: (0x0B028, 0x063C0, 0x2FD34, 0x3E240, 0x3E250, 0x06A50, 0x06ABC, 0x3E2B0, 0x3E27C, 0x3E268, 0x09A58, 0x09A98),
    0x0FC34: (0x0CDCC, 0x346E4, 0x33930, 0x0CE9C),
    0x0B0F0: (0x3E294, 0x2C284, 0x0BEE8, 0x0BCF8, 0x0B078, 0x0BD00),
    0x1B934: (0x1B784, 0x1C0A8, 0x44ACC, 0x441D0, 0x44100, 0x44B44, 0x2C284, 0x0BEE8, 0x3DF58, 0x1C164, 0x2C15C, 0x25180, 0x3CE24, 0x48B40, 0x38D70),
    0x1E134: (0x1DD48, 0x1F130, 0x1DFE0, 0x1DF08, 0x1D828, 0x1F078, 0x1D98C, 0x1EB50, 0x1D9E4, 0x2FEAC, 0x1F64C, 0x1E6FC),
    0x1C780: (0x1F24C, 0x1CF8C, 0x1F64C, 0x1F320, 0x1D290, 0x1F230, 0x1CD90, 0x2FD34, 0x1E6FC, 0x48B40),
    0x22BA0: (0x48B28, 0x43250, 0x3DF58, 0x3DD10, 0x23C48, 0x38C80, 0x38C60, 0x48C78, 0x2485C, 0x2486C, 0x247C4, 0x24A28, 0x432BC),
    0x06B4C: (0x063C0, 0x04798, 0x047D8, 0x0E278, 0x09A58, 0x09A98),
}

u("poll_channel_status", 0x20024, args=lambda r: (r.randrange(3),), callees=CALLEES[0x20024])
u("draw_entries", 0x421E0, callees=CALLEES[0x421E0])
u("attach_slot", 0x1B204, args=lambda r: (r.randrange(4), r.randrange(8), r.randrange(8)), callees=CALLEES[0x1B204])
u("select_target", 0x1D57C, callees=CALLEES[0x1D57C])
u("new_node", 0x2C284, args=lambda r: (R0, R0 + 0x40, R0 + 0x80), picks={0x42CE0: (ARENA + 0x500, ARENA + 0x540, ARENA + 0x580, 0), 0x441F8: (ARENA + 0x600, ARENA + 0x640, 0)}, callees=CALLEES[0x2C284])
u("start_command", 0x1DA78, callees=CALLEES[0x1DA78])
u("pool_alloc", 0x42CE0, args=lambda r: (r.choice((0, 1, 8, 24, 100)),), picks={0x42FC8: (sx(0xA8747AD0 + 0x100), ARENA + 0x1000, ARENA + 0x1800, 0xFFFFFFFF)}, callees=CALLEES[0x42CE0])
u("wait_ready", 0x1CF8C, callees=CALLEES[0x1CF8C])
u("console_getc", 0x3C2D0, callees=CALLEES[0x3C2D0])
u("parse_path", 0x346E4, callees=CALLEES[0x346E4])
u("build_tree", 0x171C4, picks={0x16340: tuple(range(12)), 0x2C284: (0, ARENA + 0x700), 0x15C40: (0, 1, ARENA + 0x700), 0x0BEE8: (0, 1)}, callees=CALLEES[0x171C4])
u("scan_targets", 0x07D9C, picks={0x1B204: (0, ARENA + 0x400), 0x078EC: (0, 0xFFFFFFFF, 0xFFFFFFFE, 3), 0x3E400: (0, ARENA + 0x200), 0x07B04: (0, 1, 5), 0x42710: (0, 1)}, callees=CALLEES[0x07D9C])
u("service_stages", 0x22680, args=lambda r: (r.randrange(2) << 9 | r.randrange(8) << 5, R0, R0 + 0x40), callees=CALLEES[0x22680])
u("init_controllers", 0x06660, callees=CALLEES[0x06660])
u("dispatch_command", 0x0FC34, picks={0x0CDCC: (ARENA + 0x400, ARENA + 0x440, 0), 0x346E4: (0, 1, 7), 0x33930: (0, 1)}, callees=CALLEES[0x0FC34])
u("port_nodes", 0x0B0F0, init=lambda r: [at(0xFFFFFFFFA87C7AD8 + 4 * k, ARENA + 0x900 + 0x10 * k) for k in range(8)], picks={0x3E294: (0x2000, 0x2100, 0x2020, 0x2120, 0x2121, 0x1F00, 0), 0x0BCF8: (ARENA + 0x400, ARENA + 0x440, 0), 0x2C284: (ARENA + 0xA00, ARENA + 0xA40, 0), 0x0BEE8: (0, 1)}, stubs=lambda r: {0x0BEE8: Stub(ptr_pair, 1), 0x0BCF8: Stub(ptr_pair, 1)}, callees=CALLEES[0x0B0F0])
u("host_table", 0x1B934, picks={0x2C284: (0, ARENA + 0x500), 0x1C0A8: (0, ARENA + 0x540), 0x44B44: (ARENA + 0x580, 0), 0x44ACC: (0, 1), 0x0BEE8: (0, 1), 0x2C15C: (0, 1), 0x25180: (0, 1)}, callees=CALLEES[0x1B934])
u("host_event", 0x1E134, callees=CALLEES[0x1E134])
u("run_command", 0x1C780, callees=CALLEES[0x1C780])
u("service_work", 0x22BA0, args=lambda r: (r.randrange(2) << 9 | r.randrange(8) << 5, 0x6407 + r.randrange(9), R0, R0 + 0x40), init=lambda r: [word(0x2F90 + 0x20 * h + 4 * t, ARENA + 0xC00 + 0x40 * t) for h in range(2) for t in range(8)], callees=CALLEES[0x22BA0])
u("memory_tests", 0x06B4C, callees=CALLEES[0x06B4C])
