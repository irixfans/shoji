#!/usr/bin/env python3
"""Where the O2 PROM waits: split a pc-trace capture (`scenario.py --tb`) into stretches and say, per stretch, how many
instructions it runs, how many of them are the CRIME-timer delay loop, how long that loop's waits last in timer time, how
long one pass of the input poll is, and which function the poll runs in. Reads `address-map.d` to name functions.

usage: waitsites.py TRACE ADDRESS_MAP_DIR [--poll PA]   (PA defaults to the MACE PS/2 status register)"""
import bisect, collections, glob, json, re, statistics, sys

DELAY = ((0x81006240, 0x81006280), (0x81006FD0, 0x81007010))  # hw_primitives::delay_us and its second copy
TICKS_PER_US = 66  # hw_primitives::delay_ticks
HZ = 195e6  # the design's rule: 195 MHz, one instruction per cycle
POLL_PA = "0x1f320018"
# Each stretch starts at the first run of the named item.
MARKS = [
    ("reset to display bring-up", None),
    ("GBE bring-up (EDID, panel, timing)", "gbe_display::target::display_init"),
    ("memory size, one-wire ID", "memory_sizing::memory_size_bytes"),
    ("devices: PCI and SCSI scan", "console_serial::serial_hw_init"),
    ("drivers start, console open", "memory_sizing::create_initial_free_memory"),
    ("memory clear", "mem_clear_mte::clear_memory_mte"),
    ("welcome screen, power-on dialog", "gui_toolkit::screen::gui_toolkit_fn_048a10"),
    ("chime", "audio_chime::av_volume_init"),
    ("autoboot check, then the menu", "autoboot_check::autoboot_check"),
    ("start-up dialog drawn", "boot_start_system::start_system"),
    ("Esc wait", "text_prompts_target::wait_for_key"),
    ("boot attempt", "boot_start_system::boot_start_system_fn_047570"),
]


def parse_map(lines):
    """Sorted (start, end, "a::b,~c::d"): one range can name several items, `~` marks a secondary one."""
    m = []
    for line in lines:
        r = re.match(r"(0x[0-9a-f]{8}) (0x[0-9a-f]{8}) (\S+)", line)
        if r:
            m.append((int(r[1], 16), int(r[2], 16), r[3]))
    return sorted(m)


def load_map(d):
    lines = []
    for f in sorted(glob.glob(d + "/*.txt")):
        lines += open(f).read().splitlines()
    return parse_map(lines)


class Namer:
    def __init__(self, amap):
        self.amap = amap
        self.starts = [s for s, _, _ in amap]

    def names(self, a):
        a &= 0xFFFFFFFF
        a = a - 0x20000000 if a >= 0xA1000000 else a  # the uncached alias of the segment
        i = bisect.bisect_right(self.starts, a) - 1
        for s, e, n in self.amap[max(0, i - 3):i + 1][::-1]:  # a few ranges overlap; the nearest start wins
            if s <= a < e:
                return [x.lstrip("~") for x in n.split(",")]
        return []

    def name(self, a):
        return (self.names(a) or ["?%08x" % (a & 0xFFFFFFFF)])[0]


def survey(lines, amap, poll_pa=POLL_PA):
    """(rows, last instruction count): one row per stretch the trace reaches."""
    nm = Namer(amap)
    pa_key = '"pa":"%s"' % poll_pa
    want = {n for _, n in MARKS if n}
    first, end = {}, 0
    delay = []  # [ic, instructions, timer ticks] per wait
    polls = []  # (ic, pass length of a folded run or None, pc)
    tbs = []  # (ic, va) of each block's first run, to name the code that starts a poll
    for line in lines:
        if '"k":"tb"' in line:
            r = json.loads(line)
            va = int(r["va"], 16)
            tbs.append((r["ic"], va))
            for n in nm.names(va):
                if n in want and n not in first:
                    first[n] = r["ic"]
        elif '"k":"io"' in line:
            if not (pa_key in line or '"pc":"0xffffffff81006' in line or '"pc":"0xffffffff81007' in line):
                continue  # most records are neither the delay loop nor the poll; skip their parse
            r = json.loads(line)
            pc = int(r["pc"], 16) & 0xFFFFFFFF
            if any(lo <= pc < hi for lo, hi in DELAY):
                if r["d"] == "w":  # the loop zeroes the timer: a new wait, the old one's last read was its length
                    delay.append([r["ic"], 0, 0])
                elif delay:
                    if "rep" in r:
                        delay[-1][1] += r["ic2"] - r["ic"]
                    delay[-1][2] = int(r.get("last", r["v"]), 16)  # a fold can split one wait in two, so keep the last
            elif r["pa"] == poll_pa and r["d"] == "r":
                n = r.get("rep", 1)
                polls.append((r["ic"], (r["ic2"] - r["ic"]) / (n - 1) if n > 1 else None, pc))
        elif '"k":"end"' in line:
            end = json.loads(line)["ic"]
    starts = [(t, 0 if n is None else first.get(n)) for t, n in MARKS]
    starts = [s for s in starts if s[1] is not None]
    rows = []
    for i, (t, a) in enumerate(starts):
        b = starts[i + 1][1] if i + 1 < len(starts) else end
        ds = [d for d in delay if a <= d[0] < b]
        ps = [p for p in polls if a <= p[0] < b]
        gaps = [y[0] - x[0] for x, y in zip(ps, ps[1:])] + [p[1] for p in ps if p[1]]
        row = dict(stretch=t, first=a, instr=b - a, delay_instr=sum(d[1] for d in ds),
                   timer_ms=sum(d[2] for d in ds) / TICKS_PER_US / 1000, waits=len(ds), polls=len(ps),
                   pass_len=statistics.median(gaps) if gaps else None, poll_pc=None, waiter=None)
        if ps:
            pc = collections.Counter(p[2] for p in ps).most_common(1)[0][0]
            row["poll_pc"] = (pc, nm.name(pc))
            # a loop's own code is new the first time it runs, so the last new block before its first read is it
            before = [v for ic, v in tbs if a <= ic <= ps[0][0]]
            if before:
                row["waiter"] = (before[-1] & 0xFFFFFFFF, nm.name(before[-1]))
        rows.append(row)
    return rows, end


def table(rows, end):
    out = ["%-36s %11s %11s %11s %6s %9s %6s %7s %5s" %
           ("stretch", "first ic", "instr", "delay instr", "share", "timer ms", "waits", "polls", "pass")]
    for r in rows:
        p = r["pass_len"]
        out.append("%-36s %11d %11d %11d %5.1f%% %9.1f %6d %7d %5s" %
                   (r["stretch"], r["first"], r["instr"], r["delay_instr"], 100 * r["delay_instr"] / max(1, r["instr"]),
                    r["timer_ms"], r["waits"], r["polls"], "-" if p is None else "%g" % p))
    out.append("end ic %d | %.3f s at 195 MHz" % (end, end / HZ))
    for r in rows:
        if r["poll_pc"]:
            s = "poll site, %s: read at 0x%08x in %s" % (r["stretch"], *r["poll_pc"])
            if r["waiter"]:
                s += "; last new block before it 0x%08x in %s" % r["waiter"]
            out.append(s)
    return "\n".join(out)


def main(argv):
    if len(argv) < 3:
        sys.exit(__doc__)
    poll = argv[argv.index("--poll") + 1] if "--poll" in argv else POLL_PA
    print(table(*survey(open(argv[1]), load_map(argv[2]), poll)))


if __name__ == "__main__":
    main(sys.argv)
