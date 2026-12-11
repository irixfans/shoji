"""Package ip35-monitor-h7 of the IP35 PROM rebuild: the CPU settings prompt (0x1f528) in ip35/prom/src/monitor.rs.

The prompt is interactive, so the rebuild does not retire SGI's instruction count. Callees are stubs, except the
string length; the number parsers read the typed text, so an answer drives the same path on both sides.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8
STRINGS = 0xC000_0000_1FC6_EFA8
RECORDS = 0xC000_0000_1FC8_A958
DATA = 0xC000_0000_1FD3_A958
PLAT = 0x9000_0000_1400_0000
REC = BUF + 0x300
NAMES = {7944: b"MAGIC", 7992: b"R10K", 584: b"R10K/R12K", 600: b"R14K", 608: b"R16K", 616: b"R18K"}
# The argument registers each format reads after the format itself.
USES = {7816: 1, 7848: 2, 7728: 2, 7952: 2, 8000: 0, 8120: 3, 8160: 0, 8200: 1, 8232: 1, 8424: 2, 8456: 2, 8544: 2, 8584: 0, 8616: 0,
        8632: 1, 8680: 2, 8720: 3, 8760: 2, 8832: 3, 8888: 2, 8920: 2, 8952: 0}


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def cstr(m, at):
    return bytes(m.model.read(at, 40)).split(b"\0")[0]


def say(m, a):
    k = (a[0] - POOL) & M64
    return (k,) + tuple(a[1:1 + USES.get(k, 0)])


def reads(answers):
    """A line read: the next answer at the buffer; None (and any answer past the list) is a failed read."""
    def f(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n >= len(answers) or answers[n] is None:
            return 0
        m.model.write(a[0], answers[n].encode() + b"\0")
        return 1
    return f


def same_name(m, a):
    return 0 if cstr(m, a[0]) == NAMES.get(a[1] - POOL) else 1


def number(base):
    def f(m, a):
        text = cstr(m, a[0]).decode()
        return int(text, base) & M64
    return f


def megahertz(m, a):
    return int(float(cstr(m, a[0]).decode()) * 1_000_000)


def case(name, answers, note, platform=0x8000, setting=0x1234_5678, cpu=300_000_000, hub=100_000_000, rtc=1_250_000, cache=None,
         config=0, count=1):
    """`cache` is what the cache-size prompt (0x1e3fc) returns; by default the word with a size code of 2."""
    rec = word(0) + word(setting) + b"\0" * 8 + dword(cpu) + dword(hub) + dword(rtc) + b"\0" * 24
    add(Scenario(
        name="monitor_h7.prompt_cpu_settings.%s" % name, function=0x1F528, args=(count, REC), ram=RAM, real=(0x675A0,),
        regs={"gp": GP}, dev={PLAT: platform}, out=[(REC, 80)], ret_bits=64,
        init=[(GP - 31608, dword(POOL)), (GP - 32632, dword(0x9000_0000_3800_0060)), (GP - 32624, dword(PLAT)), (GP - 31568, dword(DATA)),
              (GP - 31576, dword(RECORDS)), (GP - 31560, dword(STRINGS)), (GP - 32616, dword(0xFFFF_FFFF_E1BF_FFFF)),
              (GP - 32696, dword(0x9000_0000_1800_0060)), (GP - 31552, dword(0xC000_0000_1FC6_CA28)), (REC, rec)],
        stubs={0x680CC: Stub(ret=0, args=4, view=say), 0x64BE8: Stub(ret=0, args=3), 0x1F4DC: Stub(ret=config, args=2),
               0x1F3A0: Stub(ret=0, args=2), 0x1F32C: Stub(ret=0, args=2),
               0x1E3FC: Stub(ret=(lambda m, a: cache if cache is not None else (a[0] & ~0x70000 | 0x20000) & M64), args=1),
               0x43968: Stub(ret=reads(answers), args=2, view=lambda m, a: (a[1],)),
               0x667F0: Stub(ret=same_name, args=2, view=lambda m, a: (cstr(m, a[0]), a[1] - POOL)),
               0x1E58C: Stub(ret=megahertz, args=1, view=lambda m, a: (cstr(m, a[0]),)),
               0x67518: Stub(ret=number(10), args=1, view=lambda m, a: (cstr(m, a[0]),)),
               0x683B8: Stub(ret=number(0), args=3, view=lambda m, a: (cstr(m, a[0]), a[1], a[2]))},
        note=note))


E = ""
# frequencies, type, then the questions in order: DDR, tandem, two divisors, tap, requests, SysAD HSTL, L2 HSTL, RTC, proceed
case("defaults", [E, E, E, E, E, E, E, E, E, E, E, E, "y"], "every answer empty keeps the record; no type means the R14K questions; y proceeds")
case("unread", [None] * 3, "a failed read of any answer keeps the value; the proceed question's failed read gives -1", platform=0x4000)
case("r10k_lower", ["300", "100", "r10k", E, "1", "3", "2", "5", "2", "1", "1500", "Y"],
     "a typed name is folded to upper case; R10K takes the R10K questions (no DDR) and a cache size from the prompt", platform=0)
case("r12k_full", ["250.5", "83", "R10K/R12K", "0", "0", E, E, "3", E, E, E, "n"], "the combined name; n gives -1", setting=0x7FFF_FFFF, cache=0x7_0000)
case("r14k_ddr", ["1", "1", "R14K", "1", "0", "1", "2", "9", "0", "1", "1", "1", "y"], "R14K with DDR, tap 9; the clock shows as DDR",
     setting=0x0030_0000, cpu=400_000_000, hub=200_000_000)
case("r14k_clock6", [E, E, "R14K", E, E, E, E, E, E, E, E, E, "y"], "the clock code 6 prints as 11, DDR keeps a code of 1, 2 or 4 at 3",
     setting=0x0080_0000 | (6 << 19), cpu=500_000_000)
case("r14k_clock2", [E, E, "R14K", "1", E, E, E, E, E, E, E, E, "y"], "DDR and a clock code of 2 print as 3", setting=0x0080_0000 | (2 << 19))
case("r14k_sdr", [E, E, "R14K", "0", E, E, E, E, E, E, E, E, "y"], "no DDR: the clock code is printed as it is", setting=0x0010_0000 | (4 << 19))
case("r16k_taps", [E, E, "R16K", E, E, E, E, "40", "-1", "6", "7", "22", "23", "20", E, E, E, E, "y"],
     "R16K takes taps 0 to 31 except codes ending in 6 or 7: 40, -1, 6, 7, 22 and 23 ask again, 20 sets bit 22", setting=0)
case("r16k_tap_default", [E, E, "R16K", E, E, E, E, E, E, "1", "0", "0", "y"], "R16K with an empty tap keeps the record's, and its unc accl question", setting=0x1E00_0000)
case("r18k_then_r16k", [E, E, "R18K", "bogus", "r16k", E, E, E, E, E, E, E, E, E, "y"], "R18K says it is unsupported; an unknown name asks again")
case("tap_checks", [E, E, "R14K", E, E, E, E, "17", "16", "-3", "6", "7", "14", "15", "5", E, E, E, E, "y"],
     "R14K taps: 17 says invalid, 16 and -3 ask again, 6, 7, 14, 15 are undefined, 5 is taken")
case("tap_zero", [E, E, "R10K", E, E, E, "0", E, E, E, E, "y"], "tap 0 prints the same-phase text", setting=0)
case("tap_undefined", [E, E, "R14K", E, E, E, E, E, E, E, E, E, "y"], "an empty tap keeps a record's tap 6, which prints as undefined", setting=6 << 25)
case("raw_mode", ["300", "100", "magic", "0xdeadbeef", "y"], "MAGIC asks for the raw mode word and skips the other questions", setting=0x4000_4000)
case("raw_mode_empty", [E, E, "MAGIC", E, "no"], "MAGIC with an empty answer keeps the word; anything but y or Y gives -1")
case("raw_mode_unread", [E, E, "MAGIC", None, E], "MAGIC with a failed read keeps the word and the proceed read of an empty line gives -1")
case("config_found", [E, E, E, E, E, E, E, E, E, E, E, E, "Y"], "a configuration record read from the board skips the controller read", config=1, count=5)
case("all_numbers", ["600", "150", "R14K", "1", "0", "7", "3", "4", "2", "1", "1", "2000", "y"], "numeric answers for every question", setting=0)
case("clear_bits", [E, E, "R14K", "0", "0", E, E, E, "0", "0", "0", E, "y"], "answers of 0 clear the DDR, tandem and HSTL bits", setting=0x7FFF_FFFF)
case("r10k_taps", [E, E, "R10K", E, E, E, "17", "7", "9", E, E, E, E, "y"], "R10K taps: 17 says invalid and asks again, 7 is undefined, 9 is taken", setting=0)
