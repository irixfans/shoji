#!/usr/bin/env python3
"""Read an IA-64 guest through QEMU's gdb stub with the raw remote protocol (no gdb build speaks IA-64 here).
usage: rsp.py SOCKET regs | mem ADDR LEN | stop | go | step [N] | break ADDR... | trace ADDR STOP [N] | calls ADDR[=NAME]...   (python3 -I)
`regs` prints ip, psr, cfm, pr, the branch registers and r1 to r127 as QEMU's stub lays them out;
`mem` reads guest memory at a physical (or, with translation on, virtual) address; `break` sets
software breakpoints, resumes and prints the registers at the stop; `trace` runs to ADDR, then single-steps (at most N
times) until the ip reaches STOP and prints the last 40 ips. `calls` breaks at each entry to the procedures at the code
addresses given (not descriptors), and prints one line per call when it returns (calls nested inside another traced call are skipped): in0 to in4, the 16 bytes in1 points at (a GUID
for the EFI protocol calls) and r8, the EFI status."""
import socket, struct, sys

NAMES = {331: "ip", 332: "psr", 333: "cfm", 330: "pr"}


class Rsp:
    def __init__(self, path):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.connect(path)
        self.s.settimeout(30)
        self.buf = b""

    def _byte(self):
        if not self.buf:
            self.buf = self.s.recv(65536)
            if not self.buf:
                raise EOFError("stub closed")
        c, self.buf = self.buf[:1], self.buf[1:]
        return c

    def pkt(self):
        while self._byte() != b"$":
            pass
        data = b""
        while (c := self._byte()) != b"#":
            data += c
        self._byte(); self._byte()
        self.s.sendall(b"+")
        return data.decode()

    def cmd(self, c):
        self.s.sendall(b"$" + c.encode() + b"#%02x" % (sum(c.encode()) & 255))
        while self._byte() != b"+":
            pass
        return self.pkt()


def regs(r):
    raw = bytes.fromhex(r.cmd("g"))
    gr = struct.unpack_from("<128Q", raw, 0)
    # 128 general, 128 floating (16 bytes each), 64 predicate, 8 branch, then the named ones
    off = 128 * 8 + 128 * 16 + 64 * 8
    br = struct.unpack_from("<8Q", raw, off)
    named = struct.unpack_from("<6Q", raw, off + 64 + 16)
    print(f"ip {named[1]:#x} psr {named[2]:#x} cfm {named[3]:#x} pr {named[0]:#x}")
    print("br " + " ".join(f"b{i}={v:#x}" for i, v in enumerate(br)))
    for i in range(0, 128, 4):
        print(" ".join(f"r{j:<3}={gr[j]:#018x}" for j in range(i, i + 4)))
    return gr, br, named


def mem(r, a, n):
    out = b""
    while n > 0:
        k = min(n, 1024)
        out += bytes.fromhex(r.cmd(f"m{a:x},{k:x}"))
        a, n = a + k, n - k
    return out


if __name__ == "__main__":
    r = Rsp(sys.argv[1])
    what = sys.argv[2]
    if what == "regs":
        regs(r)
    elif what == "mem":
        a, n = int(sys.argv[3], 0), int(sys.argv[4], 0)
        d = mem(r, a, n)
        for i in range(0, len(d), 16):
            print(f"{a + i:#018x}: " + d[i:i + 16].hex(" "))
    elif what == "stop":
        r.s.sendall(b"\x03")
        print(r.pkt())
        regs(r)
    elif what == "go":
        r.s.sendall(b"$c#63")
    elif what == "step":
        for _ in range(int(sys.argv[3]) if len(sys.argv) > 3 else 1):
            r.cmd("s")
        regs(r)
    elif what == "break":
        for a in sys.argv[3:]:
            print(a, r.cmd(f"Z0,{int(a, 0):x},1"))
        r.s.settimeout(None)
        r.s.sendall(b"$c#63")
        print("stopped:", r.pkt())
        regs(r)
    elif what == "trace":
        a, stop, n = int(sys.argv[3], 0), int(sys.argv[4], 0), int(sys.argv[5]) if len(sys.argv) > 5 else 200000
        r.cmd(f"Z0,{a:x},1")
        r.s.settimeout(None)
        r.s.sendall(b"$c#63")
        r.pkt()
        r.cmd(f"z0,{a:x},1")
        last = []
        for i in range(n):
            r.cmd("s")
            ip = struct.unpack_from("<Q", bytes.fromhex(r.cmd("p14b")))[0]
            last = (last + [ip])[-40:]
            if ip == stop:
                break
        print(f"after {i + 1} steps:", " ".join(f"{x:#x}" for x in last))
        regs(r)
    elif what == "calls":
        entries = {}
        for spec in sys.argv[3:]:
            a, _, name = spec.partition("=")
            entries[int(a, 0)] = name or a
        r.s.settimeout(None)

        def stopped():
            raw = bytes.fromhex(r.cmd("g"))
            ip = struct.unpack_from("<Q", bytes.fromhex(r.cmd("p14b")))[0] & ~0xf
            return struct.unpack_from("<128Q", raw, 0), struct.unpack_from("<Q", raw, 128 * 8 + 128 * 16 + 64 * 8)[0], ip

        while True:
            for a in entries:
                r.cmd(f"Z0,{a:x},1")
            r.s.sendall(b"$c#63")
            r.pkt()
            gr, br0, ip = stopped()
            for a in entries:
                r.cmd(f"z0,{a:x},1")
            if ip not in entries:
                continue
            args = gr[32:37]
            guid = mem(r, args[1], 16).hex() if 0x1000 < args[1] < 1 << 40 else "-"
            ret = br0 & ~0xf
            r.cmd(f"Z0,{ret:x},1")
            r.s.sendall(b"$c#63")
            r.pkt()
            gr, _, _ = stopped()
            r.cmd(f"z0,{ret:x},1")
            print(entries[ip], " ".join(f"{x:#x}" for x in args), "guid", guid, "->", f"{gr[8]:#x}", flush=True)
    else:
        sys.exit(__doc__)
