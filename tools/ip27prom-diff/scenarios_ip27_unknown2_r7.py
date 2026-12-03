"""Scenarios for 0x3db94, 0x3ecfc and 0x43878: the TPU board record, the exception register print and the crossbow
register diagnostic. Callees are stubbed, so each scenario runs one routine on SGI's bytes and on the rebuild."""
from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_ip27_klconfig_1 import ENT, REC, const

MACHINE = 0x9000000010000090
OPTION = 0x90000000100000A8
HUB = 0x9200000000000000

# ---- 0x3ecfc: three registers, one line each ----
for tag, vals in (("zero", (0, 0, 0)), ("small", (0x1234, 0x5678, 0x20)), ("wide", (M64, 0xFFFFFFFF80001234, 0x8000_0000_0000_00FF))):
    fuzz("ip27unk2r7.fn_3ecfc.print_exception_registers." + tag, 0x3ECFC, 1, lambda r: (),
         {0x5AE10: ("call", 0, lambda m, a, v=vals[0]: v), 0x5AE1C: ("call", 0, lambda m, a, v=vals[1]: v),
          0x5AE28: ("call", 0, lambda m, a, v=vals[2]: v), 0x57844: "printf"},
         ret_bits=0, note="each register's value reaches its own line, in order")


# ---- 0x3db94: a TPU component in a new board record ----
def widget(r):
    return HUB | (r.choice((0, 1, 2, 5, 0x80, 0xFF)) << 32) | (r.getrandbits(8) << 24) | (r.getrandbits(24) & ~7)


def flags(r, a):
    return {MACHINE: r.choice((0, 0, 1, 0x80)), OPTION: r.choice((0, 1, 2, 3))}


TPU_STUBS = {0x4629C: ("callrng", 1, const(REC, REC, 0)), 0x50FC0: (1, "b"), 0x5485C: (1, "s"), 0x41B68: (1, "s"), 0x419CC: (2, "s"),
             0x458EC: (2, "a"), 0x57844: "printf"}
fuzz("ip27unk2r7.fn_3db94.build_tpu_record", 0x3DB94, 24, lambda r: (widget(r),),
     {**TPU_STUBS, 0x41D20: ("callrng", 2, const(ENT, ENT, 0, ENT))},
     init=lambda r, a: [(REC, rand_bytes(r, 192)), (ENT, rand_bytes(r, 192))], dev=flags, ret_bits=64, out=[(REC, 192), (ENT, 192)],
     noise=False, note="the machine and option words each way, so each source of the board number; a missing record or entry")

# ---- 0x43878: the crossbow register diagnostic ----
XB = HUB | (3 << 32)
IFACE = HUB | (3 << 32) | 0x1C00020
PEND = HUB | (3 << 32) | 0x1800098



def id_word(part, rev=0, low=1):
    return (rev << 28) | (part << 12) | low


def stub_catcher(ret):
    def factory(rng):
        def stub(m, args):
            m.model.write(args[1], (0x1122334455667788).to_bytes(8, "big"))
            return ret
        return stub
    return factory


def xbow(tag, flags_=1, catch=0, lock=1, ids=(id_word(0xD000),) * 2, r3c=0x5A5A5A5A, r34=0xA50DA5A5, r54=(0x20, 0x20),
         r0c=(0, 0, 0x20), iface=0, pend=0x10000, nibble=0, note=""):
    dev = {XB + 4: list(ids), XB + 0x3C: r3c, XB + 0x34: r34, XB + 0x54: list(r54), XB + 0xC: list(r0c), IFACE: iface, PEND: pend}
    fuzz("ip27unk2r7.fn_43878.xbow_register_diag." + tag, 0x43878, 1, lambda r: (flags_, XB),
         {0x5AEE4: ("callrng", 2, stub_catcher(catch)), 0x5AF4C: (1, "z"), 0x9824: ("call", 3, lambda m, a: lock), 0x9800: (0, "z"),
          0x97EC: (2, "z"), 0x44C94: ("call", 1, lambda m, a: nibble), 0x58A40: (3, "z"), 0x548B0: (2, "z"), 0x3EC74: (2, "z"),
          0x3ECB8: (0, "z"), 0x3ECFC: (0, "z"), 0x57844: "printf"},
         dev=lambda r, a: dev, ret_bits=64, note=note)


xbow("fault", catch=1, note="the fault catcher returns again: the dumps and result 80")
xbow("skip", flags_=2, note="mode 2 returns 0 at once")
xbow("lock_fails", flags_=0x11, lock=0, note="the register lock is refused: result 50")
xbow("clean", flags_=1, note="a good ID, patterns and interrupt: prints the address line and gives 0")
xbow("clean_mode3", flags_=3, ids=(id_word(0xD100), id_word(0xD100, 6)), nibble=0, r0c=(0, 0, 0x20),
     note="mode 3 and part 0xd100: the interface check, which finds the status (0) equal to the nibble (0)")
xbow("verbose_part0", flags_=0x10, ids=(id_word(0), id_word(0, 2)), r0c=(0x40, 0, 0x20),
     note="part 0 on a revision below 5: a nonzero status is an error")
xbow("bad_id_bit", ids=(0xD000_0000, 0xD000_0000), note="the ID's low bit clear is an error")
xbow("bad_part", ids=(id_word(0x1234), id_word(0x1234, 1)), note="a part number that is none of the known ones")
xbow("bad_part_hi_rev", ids=(id_word(0xD100, 7), id_word(0xD100, 7)), r0c=(0x80, 0, 0x20), nibble=2,
     note="revision 7: the status is compared with the interface nibble, here equal (2)")
xbow("iface_mismatch", ids=(id_word(0xD000, 5), id_word(0xD000, 5)), r0c=(0xC0, 0, 0x20), nibble=1,
     note="revision 5: the status shifted by six is 3, the nibble 1")
xbow("pattern_misses", r3c=0x1234, r34=0xFFFF_FFFF, note="both scratch words read back wrong")
xbow("no_violation", r54=(0, 0), r0c=(0, 0, 0), note="neither access-violation check sees bit 5")
xbow("no_interrupt", pend=0, note="the forced interrupt never reaches the pending word")
xbow("high_bit_words", ids=(0xFFFF_F001, 0xFFFF_F001), r3c=0x8000_0000, r34=0xA5F5_A5A5, r0c=(0xFFFF_FFC0, 0, 0xFFFF_FFFF), iface=0xFFF,
     nibble=0, pend=0xFFFF_FFFF_FFFF_FFFF, note="words with bit 31 set and an interface register with bits above the nibble")
