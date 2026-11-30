"""Milestone 5 helpers for boot-check: Windows XP through the loader. The diff reuses milestone 4's (m4.py), with the rows that depend on
the kernel's release changed, and a boot ends at the kernel's first bug check, which `m5kdump.py` reads out of the guest."""
import os, re, subprocess, time

import hostpe, m4

HERE = os.path.dirname(os.path.abspath(__file__))
BUGCHECK_NAMES = {0x7b: "INACCESSIBLE_BOOT_DEVICE", 0x7f: "UNEXPECTED_KERNEL_MODE_TRAP", 0x21a: "STATUS_SYSTEM_PROCESS_TERMINATED"}


def bugcheck_rva(kernel_data):
    """The kernel's bug check routine as an RVA: the target of the first call in KeBugCheckEx, which pushes its arguments and calls it.
    A double fault calls that routine directly, so a breakpoint on KeBugCheckEx itself misses it."""
    pe = hostpe.Pe(kernel_data)
    _, names, funcs, _, _ = pe.exports()
    ex = funcs[names["KeBugCheckEx"]]
    body = kernel_data[pe.at(ex):pe.at(ex) + 48]
    at = body.index(b"\xe8")
    return (ex + at + 5 + hostpe.struct.unpack_from("<i", body, at + 1)[0]) & 0xffffffff


def kernel_base(com2, link_base):
    """Where the kernel really is: our loader prints it (`m4 image ntoskrnl.exe BASE ...` on COM2) and SGI's has no log, in which case the
    kernel is taken to be at its link base (the caller checks for the image there)."""
    m = re.search(rb"^m4 image \S+ ([0-9a-f]{8}) ", com2, re.M)
    return int(m[1], 16) if m else link_base


def has_image(qmp, base):
    """True if the page at `base` (KSEG0) starts with an MZ header: a physical read through the monitor."""
    r = qmp.cmd("human-monitor-command", **{"command-line": f"xp /2bx {base - 0x80000000:#x}"})["return"]
    return "0x4d" in r and "0x5a" in r


def capture_bugcheck(qmp, out, kernel_data, port, timeout, com2=None):
    """Boot the guest, stop it at its first bug check and return (code, parameters, kernel base) from the stack and the loader's
    log, then let it go on so the stop screen is drawn; None if there was no bug check in `timeout` seconds. The boot keys are pressed
    here. With `com2` (our loader's log) the guest is held at the jump while the breakpoint is set at the kernel's real base,
    which is not its link base when the loader had to relocate it."""
    link = 0x80000000 | hostpe.Pe(kernel_data).base
    rva = bugcheck_rva(kernel_data)
    for f in ("armed", "bugcheck.txt", "stopped.txt"):
        if os.path.exists(f"{out}/{f}"):
            os.unlink(f"{out}/{f}")
    def arm(base):
        env = dict(os.environ, OUT=out, PORT=str(port), BUGCHECK=hex(base + rva))
        g = subprocess.Popen(["gdb", "-nx", "-batch", "-x", f"{HERE}/m5kdump.py"], env=env, stdout=open(f"{out}/gdb.log", "w"), stderr=subprocess.STDOUT)
        end = time.time() + 60
        while time.time() < end and not os.path.exists(f"{out}/armed"):
            time.sleep(0.2)
        return g
    base, g = link, None
    if com2 is None:
        g = arm(link)
        m4.press_boot_keys(qmp, out)
    else:
        m4.press_boot_keys(qmp, out)
        end = time.time() + timeout
        while time.time() < end and b"m4 jumping" not in open(com2, "rb").read():
            time.sleep(0.5)
        qmp.cmd("stop")
        base = kernel_base(open(com2, "rb").read(), link)
        g = arm(base)
        qmp.cmd("cont")
    if not has_image(qmp, base):
        print("note", f"no kernel image at {base:#x}")
    end = time.time() + timeout
    while time.time() < end and not os.path.exists(f"{out}/bugcheck.txt") and not os.path.exists(f"{out}/stopped.txt") and g.poll() is None:
        time.sleep(0.5)
    got = None
    if os.path.exists(f"{out}/stopped.txt"):
        print("note", f"the guest stopped at {int(open(f'{out}/stopped.txt').read(), 16):#x}, which is not the bug check routine")
    elif os.path.exists(f"{out}/bugcheck.txt"):
        time.sleep(1)  # written whole before gdb detaches
        code, *params = (int(x, 16) for x in open(f"{out}/bugcheck.txt").read().split())
        got = (code, params, base)
    try:
        g.wait(15)
    except subprocess.TimeoutExpired:
        g.terminate()
    return got


def stop_screen(qmp, out, secs):
    """Screendump every 5 s until the screen is mostly stop-screen blue, or `secs` pass. Returns (path, blue share)."""
    end, blue, shot = time.time() + secs, 0.0, None
    while time.time() < end:
        time.sleep(5)
        shot = f"{out}/stop.ppm"
        qmp.cmd("screendump", filename=shot, format="ppm")
        time.sleep(1)
        if os.path.exists(shot):
            blue = m4.desktop_fraction(shot)[1]
            if blue > 0.3:
                break
    return shot, blue


def faulting_context(qmp, out, tss_va):
    """For a double fault (bug check 0x7F, parameter 1 = 8, parameter 2 = the task-state segment): the state the processor saved there,
    read from physical memory while the guest is paused. Returns {register: value}."""
    path = f"{out}/tss.bin"
    qmp.cmd("pmemsave", val=tss_va - 0x80000000, size=0x68, filename=path)
    time.sleep(1)
    t = open(path, "rb").read()
    names = {"cr3": 0x1c, "eip": 0x20, "eflags": 0x24, "eax": 0x28, "ecx": 0x2c, "edx": 0x30, "ebx": 0x34, "esp": 0x38, "ebp": 0x3c, "esi": 0x40, "edi": 0x44, "cs": 0x4c}
    return {k: hostpe.u32(t, o) for k, o in names.items()}


def same_stop(a, b):
    """Two bug checks (code, parameters) agree when the codes do and each parameter is equal or an address in both (an address is
    placement, not behaviour)."""
    addr = lambda p: 0x80000000 <= p < 0xc0000000 or p >= 0xe0000000
    return a[0] == b[0] and all(x == y or (addr(x) and addr(y)) for x, y in zip(a[1], b[1]))


def stop_text(code, params, base=None):
    return f"STOP: {code:#010x} ({', '.join(f'{p:#x}' for p in params)}) {BUGCHECK_NAMES.get(code, '')}".strip() + (f", kernel at {base:#x}" if base else "")


# what the loader places, by descriptor type: heap, stack, kernel, HAL and imports, drivers, PCR, registry, NLS (the PROM uses type 20 too)
LOADER_MADE = {7, 8, 9, 10, 11, 17, 19, 21}


def os_version(kernel_data):
    """(major, minor) operating-system version from the kernel image's optional header."""
    pe = hostpe.u32(kernel_data, 0x3c)
    return hostpe.u16(kernel_data, pe + 24 + 40), hostpe.u16(kernel_data, pe + 24 + 42)


def compare(ours, sgi, do, ds, files, hive_bytes, nls_files, font_file, win="\\WINNT"):
    """Milestone 4's diff with its extension row replaced. SGI's loader builds Windows 2000's 0x28-byte extension for any kernel; XP's is
    0x40, so each word is compared where SGI's block has it, and the XP-only words are checked against the kernel's expectations."""
    R = m4.compare(ours, sgi, do, ds, files, hive_bytes, nls_files, font_file, win)
    at = next(i for i, r in enumerate(R.rows) if r[0] == "ext")
    R.rows.pop(at)
    mine = m4.Rows()
    o, s = ours, sgi
    eo, es = o["lb"]["Extension"], s["lb"]["Extension"]
    wo = [do.u32(eo + 4 * i) for i in range(0x10)]
    ws = [ds.u32(es + 4 * i) for i in range(0x10)]
    minor = os_version(files["ours"][0])[1]
    mine.add("ext", "+0x00 Size", wo[0], ws[0], "equal" if wo[0] == ws[0] else "expected" if wo[0] == 0x40 else "DIFFERENT",
             "XP SP3's kernel compares the size with 0x40; SGI's loader builds Windows 2000's 0x28")
    for off, name in ((0x04, "Profile.Status, Capabilities"), (0x08, "Profile.DockingState"), (0x0c, "Profile.DockID"), (0x10, "Profile.SerialNumber"), (0x14, "MajorVersion")):
        mine.eq("ext", f"+{off:#04x} {name}", wo[off // 4], ws[off // 4])
    mine.add("ext", "+0x18 MinorVersion", wo[6], ws[6], "equal" if wo[6] == ws[6] else "expected" if wo[6] == minor else "DIFFERENT",
             "ours is the kernel image's own minor version; SGI's loader writes 0 for every kernel")
    inf = "SGI's loader passes the disk's biosinfo.inf (the size at +0x20 is the file's); this loader does not, and XP starts without it"
    for off, name in ((0x1c, "InfFileImage"), (0x20, "InfFileSize")):
        mine.exp("ext", f"+{off:#04x} {name}", wo[off // 4], ws[off // 4], inf)
    mine.eq("ext", "+0x24 TriageDumpBlock", wo[9], ws[9])
    loader_end = lambda x: max(b + n for t, b, n in x["mdl"] if t in LOADER_MADE)
    mine.add("ext", "+0x28 LoaderPagesSpanned", wo[10], ws[10], "equal" if wo[10] == ws[10] else "expected" if wo[10] == loader_end(o) else "DIFFERENT",
             "ours is the end page of the highest page the loader placed; SGI's extension ends before this word, which holds the next heap object's address")
    rest = [i for i in range(11, 16) if wo[i]]
    mine.add("ext", "+0x2c..+0x3c headless, SMBIOS, driver database, network", 0 if not rest else rest, 0, "equal" if not rest else "DIFFERENT",
             "ours are zero: nothing here has a headless port, SMBIOS table, driver database or network boot")
    R.rows[at:at] = mine.rows
    # the INF image sits in registry-data pages, so those pages differ by its size
    for i, r in enumerate(R.rows):
        if r[:2] == ("mdl", "type 19 pages") and r[4] == "DIFFERENT" and r[2] + (ws[8] + 0xfff) // 0x1000 == r[3]:
            R.rows[i] = r[:4] + ("expected", "the pages of SGI's biosinfo.inf image (above)")
    return R
