"""gdb (gdb-multiarch) logging tracer for ARC firmware calls on a mips64el
guest. Source it after `target remote`; it runs until SIGINT, then detaches.

Env: ARCLOG output file (default /work/arc.log),
     ARM_ALL=1 arms every entry at once (default: arm on Execute/Load/Invoke),
     FWRANGE "lo-hi" caller range treated as firmware-internal (counted only,
     except Load/Execute/Invoke/Halt/...; default 0x80010000-0x80040000),
     EXTRA_BPS "addr:label,..." extra breakpoints that log registers; label
     'kernel' (the NT kernel entry) also dumps the loader block at $a0.
"""
import os
import struct

import gdb

LOG = open(os.environ.get("ARCLOG", "/work/arc.log"), "a", buffering=1)

FW = ["Load", "Invoke", "Execute", "Halt", "PowerDown", "Restart", "Reboot",
      "EnterInteractiveMode", "reserved8", "GetPeer", "GetChild", "GetParent",
      "GetConfigurationData", "AddChild", "DeleteComponent", "GetComponent",
      "SaveConfiguration", "GetSystemId", "GetMemoryDescriptor",
      "reserved19", "GetTime", "GetRelativeTime", "GetDirectoryEntry", "Open",
      "Close", "Read", "GetReadStatus", "Write", "Seek", "Mount",
      "GetEnvironmentVariable", "SetEnvironmentVariable",
      "GetFileInformation", "SetFileInformation", "FlushAllCaches",
      "TestUnicodeCharacter", "GetDisplayStatus"]
CLASS = ["System", "Processor", "Cache", "Adapter", "Controller",
         "Peripheral", "Memory"]
TYPE = ["ArcSystem", "CentralProcessor", "FloatingPointProcessor",
        "PrimaryICache", "PrimaryDCache", "SecondaryICache", "SecondaryDCache",
        "SecondaryCache", "EisaAdapter", "TcAdapter", "ScsiAdapter",
        "DtiAdapter", "MultiFunctionAdapter", "DiskController",
        "TapeController", "CdromController", "WormController",
        "SerialController", "NetworkController", "DisplayController",
        "ParallelController", "PointerController", "KeyboardController",
        "AudioController", "OtherController", "DiskPeripheral",
        "FloppyDiskPeripheral", "TapePeripheral", "ModemPeripheral",
        "MonitorPeripheral", "PrinterPeripheral", "PointerPeripheral",
        "KeyboardPeripheral", "TerminalPeripheral", "OtherPeripheral",
        "LinePeripheral", "NetworkPeripheral", "SystemMemory"]
MEMTYPE = ["ExceptionBlock", "SystemBlock", "FreeMemory", "BadMemory",
           "LoadedProgram", "FirmwareTemporary", "FirmwarePermanent",
           "FreeContiguous"]
LOADMEM = ["ExceptionBlock", "SystemBlock", "Free", "Bad", "LoadedProgram",
           "FirmwareTemporary", "FirmwarePermanent", "OsloaderHeap",
           "OsloaderStack", "SystemCode", "HalCode", "BootDriver",
           "ConsoleInDriver", "ConsoleOutDriver", "StartupDpcStack",
           "StartupKernelStack", "StartupPanicStack", "StartupPcrPage",
           "StartupPdrPage", "RegistryData", "MemoryData", "NlsData",
           "SpecialMemory", "BBTMemory"]
ERR = ["ESUCCESS", "E2BIG", "EACCES", "EAGAIN", "EBADF", "EBUSY", "EFAULT",
       "EINVAL", "EIO", "EISDIR", "EMFILE", "EMLINK", "ENAMETOOLONG",
       "ENODEV", "ENOENT", "ENOEXEC", "ENOMEM", "ENOSPC", "ENOTDIR", "ENOTTY",
       "ENXIO", "EROFS"]

FWLO, FWHI = [int(x, 0) for x in os.environ.get("FWRANGE", "0x80010000-0x80040000").split("-")]
KEEP_FW = ("Load", "Invoke", "Execute", "Halt", "PowerDown", "Restart", "Reboot",
           "EnterInteractiveMode")
fw_counts = {}
CORE = ("Execute", "Load", "Invoke", "Halt", "PowerDown", "Restart", "Reboot",
        "EnterInteractiveMode")   # always armed; the rest only while a program runs
EXIT = ("Halt", "PowerDown", "Restart", "Reboot", "EnterInteractiveMode")
gated = []
n_events = 0
fileid_path = {}
pending = []          # entry records awaiting their return
ret_bps = {}          # ra -> breakpoint
fw_bps = {}           # address -> breakpoint


def out(s):
    LOG.write(s + "\n")


def ext(v):
    v &= 0xffffffff
    return v | 0xffffffff00000000 if v & 0x80000000 else v


def rd(addr, n):
    try:
        return bytes(gdb.selected_inferior().read_memory(ext(addr), n))
    except gdb.MemoryError:
        return None


def u32(addr):
    b = rd(addr, 4)
    return struct.unpack("<I", b)[0] if b else None


def cstr(addr, limit=160):
    if not addr:
        return "NULL"
    b = rd(addr, limit)
    if b is None:
        for n in (64, 16, 4, 1):
            b = rd(addr, n)
            if b:
                break
    if not b:
        return "<unreadable %#x>" % addr
    b = b.split(b"\0")[0]
    return repr(b.decode("latin1"))


def reg(frame, name):
    # parse_and_eval avoids the frame unwinder, which warns on every stop
    return int(gdb.parse_and_eval("$" + name)) & 0xffffffffffffffff


def reg32(frame, name):
    return reg(frame, name) & 0xffffffff


def comp(addr):
    if not addr:
        return "NULL"
    b = rd(addr, 36)
    if not b:
        return "<unreadable %#x>" % addr
    cl, ty, fl, ver, rev, key, aff, cfg, idl, idp = struct.unpack("<IIIHHIIIII", b)
    return "%#x{%s/%s fl=%#x v=%d.%d key=%#x aff=%#x cfglen=%d id=%s}" % (
        addr, CLASS[cl] if cl < len(CLASS) else cl,
        TYPE[ty] if ty < len(TYPE) else ty, fl, ver, rev, key, aff, cfg,
        cstr(idp) if idl else "''")


def hexb(b, n=32):
    return "none" if b is None else b[:n].hex()


def argsdump(frame, name):
    a = [reg32(frame, r) for r in ("a0", "a1", "a2", "a3")]
    sp = reg(frame, "sp")
    if name == "Load":
        return "path=%s top=%#x entry*=%#x low*=%#x" % (cstr(a[0]), a[1], a[2], a[3])
    if name == "Invoke":
        s5 = u32(sp + 16)
        return "entry=%#x stack=%#x argc=%d argv=%#x envp=%#x" % (a[0], a[1], a[2], a[3], s5 or 0)
    if name == "Execute":
        argv = [cstr(u32(a[2] + 4 * i)) for i in range(min(a[1], 16))] if a[2] else []
        env = []
        p = a[3]
        while p and len(env) < 64:
            e = u32(p + 4 * len(env))
            if not e:
                break
            env.append(cstr(e))
        return "path=%s argc=%d argv=%s envp=%s" % (cstr(a[0]), a[1], argv, env)
    if name in ("GetPeer", "GetChild", "GetParent", "DeleteComponent"):
        return "comp=%s" % comp(a[0])
    if name == "GetConfigurationData":
        return "buf=%#x comp=%s" % (a[0], comp(a[1]))
    if name == "AddChild":
        return "parent=%s new=%s" % (comp(a[0]), comp(a[1]))
    if name == "GetComponent":
        return "path=%s" % cstr(a[0])
    if name == "GetMemoryDescriptor":
        return "current=%#x" % a[0]
    if name == "Open":
        return "path=%s mode=%d fileid*=%#x" % (cstr(a[0]), a[1], a[2])
    if name in ("Close", "GetReadStatus", "GetDisplayStatus"):
        return "fid=%d(%s)" % (a[0], fileid_path.get(a[0], "?"))
    if name == "Read":
        return "fid=%d(%s) buf=%#x n=%d count*=%#x" % (a[0], fileid_path.get(a[0], "?"), a[1], a[2], a[3])
    if name == "Write":
        txt = ""
        if a[0] == 1 or a[0] == 0:
            b = rd(a[1], min(a[2], 120))
            txt = " text=%r" % (b.decode("latin1") if b else None)
        return "fid=%d(%s) buf=%#x n=%d count*=%#x%s" % (a[0], fileid_path.get(a[0], "?"), a[1], a[2], a[3], txt)
    if name == "Seek":
        off = rd(a[1], 8)
        return "fid=%d(%s) off=%s mode=%d" % (a[0], fileid_path.get(a[0], "?"), struct.unpack("<q", off)[0] if off else "?", a[2])
    if name == "Mount":
        return "path=%s op=%d" % (cstr(a[0]), a[1])
    if name == "GetEnvironmentVariable":
        return "name=%s" % cstr(a[0])
    if name == "SetEnvironmentVariable":
        return "name=%s value=%s" % (cstr(a[0]), cstr(a[1]))
    if name == "GetFileInformation":
        return "fid=%d(%s) info*=%#x" % (a[0], fileid_path.get(a[0], "?"), a[1])
    if name == "SetFileInformation":
        return "fid=%d flags=%#x mask=%#x" % (a[0], a[1], a[2])
    if name == "GetDirectoryEntry":
        return "fid=%d(%s) buf=%#x len=%d count*=%#x" % (a[0], fileid_path.get(a[0], "?"), a[1], a[2], a[3])
    if name == "TestUnicodeCharacter":
        return "fid=%d ch=%#x" % (a[0], a[1])
    return "a0-a3=%s" % " ".join("%#x" % x for x in a)


def retdump(rec, frame):
    name = rec["name"]
    v0 = reg32(frame, "v0")
    s = "-> %#x" % v0
    sv = v0 if v0 < 0x80000000 else v0 - (1 << 32)
    if name in ("Open", "Close", "Read", "Write", "Seek", "Mount", "GetReadStatus",
                "GetDirectoryEntry", "Load", "Invoke", "Execute", "SetFileInformation",
                "GetFileInformation", "SetEnvironmentVariable", "SaveConfiguration",
                "GetConfigurationData", "TestUnicodeCharacter", "FlushAllCaches",
                "DeleteComponent"):
        s = "-> %s" % (ERR[v0] if v0 < len(ERR) else "%d" % sv)
    a = rec["a"]
    if name == "Open" and v0 == 0:
        fid = u32(a[2])
        fileid_path[fid] = rec["path"]
        s += " fid=%s" % fid
    elif name == "Read":
        c = u32(a[3])
        s += " count=%s" % c
        if a[0] == 0 and c:
            b = rd(a[1], min(c, 16))
            s += " data=%s" % hexb(b, 16)
        elif c:
            s += " head=%s" % hexb(rd(a[1], 16), 16)
    elif name == "Write":
        s += " count=%s" % u32(a[3])
    elif name == "GetConfigurationData":
        c = rec["comp_cfglen"]
        s += " data[%d]=%s" % (c, hexb(rd(a[0], min(c, 160)), 160))
    elif name in ("GetPeer", "GetChild", "GetParent", "GetComponent", "AddChild"):
        s += " " + comp(v0)
    elif name == "GetMemoryDescriptor":
        if v0:
            b = rd(v0, 12)
            if b:
                t, base, cnt = struct.unpack("<III", b)
                s += " {%s base=%#x(pa %#x) pages=%#x(%d KB)}" % (
                    MEMTYPE[t] if t < len(MEMTYPE) else t, base, base << 12, cnt, cnt * 4)
    elif name == "GetEnvironmentVariable":
        s += " " + cstr(v0)
    elif name == "GetFileInformation":
        s += " info=%s" % hexb(rd(a[1], 0x40), 0x40)
    elif name == "GetDisplayStatus":
        s += " status=%s" % hexb(rd(v0, 16), 16)
    elif name == "GetSystemId":
        s += " id=%s" % hexb(rd(v0, 48), 48)
    elif name == "GetTime":
        s += " time=%s" % hexb(rd(v0, 16), 16)
    elif name == "GetDirectoryEntry":
        s += " cnt=%s ent=%s" % (u32(a[3]), hexb(rd(a[1], 40), 40))
    return s


def set_gated(on):
    for b in gated:
        b.enabled = on


class RetBP(gdb.Breakpoint):
    def stop(self):
        try:
            f = None
            pc = reg32(f, "pc")
            sp = reg(f, "sp")
            for i in range(len(pending) - 1, -1, -1):
                r = pending[i]
                if r["ra"] == pc and r["sp"] == sp:
                    del pending[i]
                    out("%d   %s" % (r["n"], retdump(r, f)))
                    if r["name"] == "Execute":
                        set_gated(False)   # back in the firmware menu: stop tracing its polling
                    break
        except Exception as e:
            out("RETERR %r" % (e,))
        return False


def ensure_ret(ra):
    if ra not in ret_bps:
        ret_bps[ra] = RetBP("*%#x" % ext(ra), internal=True)


class FwBP(gdb.Breakpoint):
    def __init__(self, addr, names):
        super().__init__("*%#x" % ext(addr), internal=True)
        self.names = names

    def stop(self):
        global n_events
        try:
            f = None
            ra = reg32(f, "ra")
            sp = reg(f, "sp")
            n_events += 1
            name = self.names[0]
            if FWLO <= ra < FWHI and name not in KEEP_FW:
                fw_counts[name] = fw_counts.get(name, 0) + 1
                return False
            a = [reg32(f, r) for r in ("a0", "a1", "a2", "a3")]
            rec = {"n": n_events, "name": name, "ra": ra, "sp": sp, "a": a}
            if name == "Open":
                rec["path"] = eval(cstr(a[0])) if a[0] else ""
            if name == "GetConfigurationData":
                b = rd(a[1], 36)
                rec["comp_cfglen"] = struct.unpack("<I", b[24:28])[0] if b else 0
            out("%d %s%s ra=%#x sp=%#x %s" % (
                n_events, name, "" if len(self.names) == 1 else "|" + "|".join(self.names[1:]),
                ra, sp, argsdump(f, name)))
            pending.append(rec)
            ensure_ret(ra)
            if name == "FlushAllCaches" and "kernel" not in TABLE and not os.environ.get("EXTRA_BPS", "").count(":kernel"):
                k = find_kernel()
                if k:
                    TABLE["kernel"] = k
                    out("kernel image at %#x entry rva %#x size %#x -> entry %#x" % (k[0], k[1], k[2], k[0] + k[1]))
                    DumpBP(k[0] + k[1], "kernel")
            if name in EXIT:
                set_gated(False)   # firmware menu polling follows: stop tracing it
            elif name in CORE:
                arm_table(True)
                set_gated(True)
        except Exception as e:
            out("ENTRYERR %s %r" % (self.names, e))
        return False


class DumpBP(gdb.Breakpoint):
    def __init__(self, addr, label):
        super().__init__("*%#x" % ext(addr), internal=True)
        self.label = label

    def stop(self):
        a0 = reg32(None, "a0")
        out("== %s hit: pc=%#x a0=%#x a1=%#x a2=%#x a3=%#x ra=%#x sp=%#x" % (
            self.label, reg32(None, "pc"), a0, reg32(None, "a1"), reg32(None, "a2"),
            reg32(None, "a3"), reg32(None, "ra"), reg(None, "sp")))
        if self.label != "kernel":
            return False
        out("   block[0x00..0x80]=%s" % hexb(rd(a0, 0x80), 0x80))
        for off in (0x34, 0x38, 0x3c, 0x40, 0x44):
            p = u32(a0 + off)
            out("   str@+%#x -> %#x %s" % (off, p or 0, cstr(p) if p and p > 0x80000000 else ""))
        dump_tree(u32(a0 + 0x30))
        dump_memlist(a0 + 0x08)
        return False


def find_kernel():
    """Largest PE image with ImageBase 0x10000 in KSEG0 is the NT kernel; return its entry."""
    best = None
    for page in range(0x80010000, 0x82000000, 0x1000):
        b = rd(page, 4)
        if not b or b[:2] != b"MZ":
            continue
        h = rd(page, 0x100)
        e = struct.unpack_from("<I", h, 0x3c)[0]
        if e + 0x60 > len(h) or h[e:e + 4] != b"PE\0\0":
            continue
        entry, = struct.unpack_from("<I", h, e + 24 + 16)
        base, = struct.unpack_from("<I", h, e + 24 + 28)
        size, = struct.unpack_from("<I", h, e + 24 + 56)
        if base == 0x10000 and (best is None or size > best[2]):
            best = (page, entry, size)
    return best


def dump_tree(root, depth=0, seen=None):
    seen = seen if seen is not None else set()
    if not root or root in seen or depth > 12:
        return
    seen.add(root)
    # PCONFIGURATION_COMPONENT_DATA: Parent, Child, Sibling, Component(36), ConfigurationData, ConfigurationDataLength
    b = rd(root, 12 + 36 + 8)
    if not b:
        return
    parent, child, sib = struct.unpack("<III", b[:12])
    cdata, clen = struct.unpack("<II", b[48:56])
    out("   loadertree %s%s cfg=%#x len=%d" % ("  " * depth, comp(root + 12), cdata, clen))
    dump_tree(child, depth + 1, seen)
    dump_tree(sib, depth, seen)


def dump_memlist(head):
    h = head & 0xffffffff
    p, n = u32(head), 0
    while p and p != h and n < 300:
        b = rd(p, 8 + 12)
        if not b:
            break
        nxt, prv, t, base, cnt = struct.unpack("<IIIII", b)
        out("   loadermem %s base=%#x pages=%#x" % (
            LOADMEM[t] if t < len(LOADMEM) else "type%d" % t, base, cnt))
        p = nxt
        n += 1


def spb_dump():
    spb = 0x80001000
    b = rd(spb, 0x40)
    out("SPB@%#x raw=%s" % (spb, hexb(b, 0x40)))
    if not b:
        return None
    (sig, ln, ver, rev, rsb, dbg, ge, utlb, fvl, fv, pvl, pv, ac) = struct.unpack("<IIHHIIIIIIIII", b[:48])
    out("SPB sig=%#x(%s) len=%d ver=%d rev=%d restart=%#x debug=%#x ge=%#x utlb=%#x "
        "fwvec_len=%d fwvec=%#x privvec_len=%d privvec=%#x adapters=%d" % (
            sig, struct.pack("<I", sig), ln, ver, rev, rsb, dbg, ge, utlb, fvl, fv, pvl, pv, ac))
    rb = rd(rsb, 0x30) if rsb else None
    out("RestartBlock raw=%s" % hexb(rb, 0x30))
    return fv, fvl, pv, pvl, ac


TABLE = {}


def arm_table(enabled):
    """(Re)read the firmware and private vectors; break on any new non-null entry.
    GetMemoryDescriptor is filled in by the firmware only after a program is
    loaded, so the table has to be rescanned at each Load/Execute."""
    fv, fvl, pv, pvl = TABLE["fv"], TABLE["fvl"], TABLE["pv"], TABLE["pvl"]
    new = {}
    for i in range(min(fvl // 4, 64)):
        t = u32(fv + 4 * i)
        name = FW[i] if i < len(FW) else "fw%d" % i
        if t and TABLE["seen"].get(("fw", i)) != t:
            out("FWVEC[%d] %s = %#x" % (i, name, t))
            TABLE["seen"][("fw", i)] = t
        if t:
            new.setdefault(t, []).append(name)
    for i in range(min(pvl // 4, 64)):
        t = u32(pv + 4 * i)
        if t and TABLE["seen"].get(("priv", i)) != t:
            out("PRIVVEC[%d] = %#x" % (i, t))
            TABLE["seen"][("priv", i)] = t
        if t:
            new.setdefault(t, []).append("priv%d" % i)
    for addr, names in new.items():
        if addr in fw_bps:
            continue
        b = FwBP(addr, names)
        fw_bps[addr] = b
        if not set(names) & set(CORE) and not os.environ.get("ARM_ALL"):
            b.enabled = enabled
            gated.append(b)


def main():
    info = spb_dump()
    if not info:
        out("no SPB")
        return
    TABLE.update(fv=info[0], fvl=info[1], pv=info[2], pvl=info[3], seen={})
    arm_table(False)
    for item in filter(None, os.environ.get("EXTRA_BPS", "").split(",")):
        a, label = item.split(":")
        DumpBP(int(a, 0), label)
    out("armed %d breakpoints" % len(fw_bps))
    gdb.execute("continue")
    out("stopped after %d events; firmware-internal calls skipped: %s" % (n_events, fw_counts))


main()
