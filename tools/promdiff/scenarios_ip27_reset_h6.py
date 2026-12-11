"""Package ip27-reset-h6: the eight pieces of the old 0x23f0 function, now one function each: the POD takeover report (0x23f0), the two NMI entries (0x2420, 0x2510) and the
four NMI error reports (0x2680 to 0x2740).

SGI's instructions in assembly (they run with no stack and park registers in the FP file), so the scenarios show what the bytes reach: the indicator store for each machine type and
processor, the record check of 0x2510 down each of its exits, and the report each error code sends."""
import itertools

from fuzz import FZ, fuzz
from harness import KSEG1, Stub
from scenarios import ALL, LOCAL, NI, NODE_RAM

MACHINE_TYPE = 0x9000000010000090              # flash word: 0 is an Origin 2000, non-zero an Origin 200
PI_CPU_NUM = LOCAL + 0x20
HOOK = KSEG1 + 0x3470                          # a function start the scenarios stub: the record's jump target lands there
RECORD_TAG = 0x0048414D4D455201
CALLEES = {0x50C8: (0, "z"), 0x513C: (0, "z"), 0x54D8: (1, "s"), 0x5914: (0, "z"), 0x1A58: (0, "z"), 0x3AAC: (0, "z"), 0x5340: (3, "s"), 0x3470: (2, "s")}


def be64(v):
    return (v & 0xFFFFFFFFFFFFFFFF).to_bytes(8, "big")


# 0x23f0: reports kind 2, error 0 with the PROM's text.
fuzz("ip27_reset_h6.fn_023f0.pod_takeover", 0x23F0, 2, lambda r: (), CALLEES, noise=False, ret_bits=0,
     note="the report goes through fatal_reset_entry with kind 2, code 0 and the text pointer, then the CPU is disabled")

# 0x2420: Status saved in the indicator word, which differs by machine type and processor; the secondary cache is invalidated unless $f0 bit 1 is set.
for n, (mtype, cpu, skip) in enumerate(itertools.product((0, 1), (0, 1), (0, 1))):
    fuzz("ip27_reset_h6.fn_02420.nmi_in_prom_%d" % n, 0x2420, 1, lambda r: (), CALLEES, noise=False, ret_bits=0, fout=(0, 31),
         dev=lambda r, a, mtype=mtype, cpu=cpu: {MACHINE_TYPE: mtype, PI_CPU_NUM: cpu},
         regs=lambda r, a, skip=skip: {"f0": skip << 1 | r.randrange(2) << 2, "ra": 0x1000 + r.randrange(16) * 4},
         cp0=lambda r, a: {(12, 0): [r.getrandbits(32)]},
         note="Status goes to MD_LED0 or the Origin 200 pair, selected by machine type and processor; $f0 bit 1 skips the cache invalidate")

# 0x2510: the node's scratch record at 0x9600_<nasid>_0000_3000, 64 bytes per processor: tag, pointer at +16 and its complement at +24.
for n, (cpu, nasid, tag_ok, comp_ok, ptr) in enumerate((
        (0, 0, True, True, HOOK), (1, 2, True, True, HOOK), (0, 2, True, True, 0), (1, 0, True, True, 0),
        (0, 0, True, False, HOOK), (1, 2, True, False, 0), (0, 2, False, True, HOOK), (1, 0, False, False, 0))):
    rec = NODE_RAM + (nasid << 32) + 0x3000 + 64 * cpu
    words = [RECORD_TAG if tag_ok else RECORD_TAG ^ 4, 0x1111, ptr, ~ptr if comp_ok else ptr ^ 0x55]
    fuzz("ip27_reset_h6.fn_02510.nmi_in_kernel_%d" % n, 0x2510, 1, lambda r: (), CALLEES, noise=False, ret_bits=0, fout=(1, 2, 31), real=(0x26C0, 0x2700, 0x2740),
         dev=lambda r, a, cpu=cpu, nasid=nasid: {MACHINE_TYPE: r.randrange(2), PI_CPU_NUM: cpu, NI: nasid << 8 | r.getrandbits(8) | r.getrandbits(40) << 17},
         init=lambda r, a, rec=rec, words=words: [(rec + 8 * k, be64(w)) for k, w in enumerate(words)], out=[(rec, 32)],
         note="processor %d, node %d, tag %s, complement %s, pointer %#x: %s" % (
             cpu, nasid, "good" if tag_ok else "bad", "good" if comp_ok else "bad", ptr,
             "the record is dumped and the pointer called" if tag_ok and comp_ok and ptr else
             "the 'no vector' report" if tag_ok and comp_ok else "the 'corrupt vectors' report" if not tag_ok else "the 'second NMI' report"))

# 0x2680 to 0x2740: map, clear, report with the error's code and text.
for off, name, count in ((0x2680, "memory_inaccessible", 2), (0x26C0, "vectors_corrupt", 2), (0x2700, "no_vector", 2), (0x2740, "second_nmi", 2)):
    fuzz("ip27_reset_h6.fn_%05x.report_nmi_%s" % (off, name), off, count, lambda r: (), CALLEES, noise=False, ret_bits=0, fout=(0, 1, 2, 31),
         regs=lambda r, a: {"f%d" % k: r.getrandbits(40) for k in (0, 1, 2)},
         note="the boot flash is mapped, the FP scratch registers cleared and the error reported through fatal_reset_entry")

for s in ALL:       # the CPU disable never returns: the fall-through into the next report would end the run in code the scenario does not name
    if s.name.startswith("ip27_reset_h6."):
        s.stubs[0x38FE0] = Stub(0, 0, "fn_38fe0", stop=True)
