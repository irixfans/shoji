"""usage: gdbtrace.py NAME.gdb COUNT RVA[,RVA...]   Breaks in setupdd.sys at image RVAs and prints each hit.

Finds the image by its PE time stamp in 6 to 10 MiB of KSEG0 (it is not there until setupldr has loaded it, so start this
right after setupldr, and keep the time between attempts long enough for the guest to run: each attempt stops it), then
prints a0..a2 and a0 as a wide string at every hit. RVA 26c14 is SpLoadSetupTextFile: its a0 is the path it opens.
"""
import os, socket, struct, sys, time

STAMP = 0x325ed08f  # setupdd.sys of NTWKS40A's MIPS directory


class G:
    def __init__(s, path):
        s.s = socket.socket(socket.AF_UNIX)
        s.s.connect(path)
        s.buf = b''

    def cmd(s, p):
        s.s.sendall(b'$' + p.encode() + b'#%02x' % (sum(p.encode()) & 255))
        while s.s.recv(1) != b'+':
            pass
        while b'#' not in s.buf[s.buf.find(b'$'):] or len(s.buf) < s.buf.find(b'#') + 3:
            s.buf += s.s.recv(65536)
        i = s.buf.find(b'$')
        j = s.buf.find(b'#', i)
        pkt = s.buf[i + 1:j].decode()
        s.buf = s.buf[j + 3:]
        s.s.sendall(b'+')
        return pkt

    def mem(s, a, n):
        r = s.cmd('m%x,%x' % (a, n))
        if r.startswith('E'):
            raise IOError(r)
        return bytes.fromhex(r)

    def reg(s, i):
        return int.from_bytes(bytes.fromhex(s.cmd('p%x' % i)), 'little')

    def wstr(s, a, n=100):
        d = b''
        while len(d) < 2 * n and d[-2:] != b'\0\0':
            try:
                d += s.mem(a + len(d), 2)
            except IOError:
                break
        return d[:len(d) & ~1].decode('utf-16le', 'replace').rstrip('\0')


def find(g):
    for a in range(0xffffffff80600000, 0xffffffff80a00000, 0x1000):
        try:
            d = g.mem(a, 0x200)
        except IOError:
            continue
        e = struct.unpack_from('<I', d, 0x3c)[0] if d[:2] == b'MZ' else 0
        if 0 < e < 0x1f0 and d[e:e + 4] == b'PE\0\0' and struct.unpack_from('<I', d, e + 8)[0] == STAMP:
            return a


path, count, rvas = sys.argv[1], int(sys.argv[2]), [int(x, 16) for x in sys.argv[3].split(',')]
base = None
while not base:
    if os.path.exists(path):
        g = G(path)
        base = find(g)
        if not base:
            g.s.sendall(b'$D#44')
            g.s.close()
    time.sleep(5)
print('setupdd at', hex(base), flush=True)
bps = [base + r for r in rvas]
for b in bps:
    g.cmd('Z0,%x,4' % b)
for _ in range(count):
    g.cmd('c')
    a0, a1, a2, ra = (g.reg(i) for i in (4, 5, 6, 31))
    print('rva %#x from %#x a0=%#x a1=%#x a2=%#x %r' % (g.reg(37) - base, (ra - base) & 0xffffffff, a0 & 0xffffffff, a1 & 0xffffffff, a2 & 0xffffffff, g.wstr(a0) if a0 else ''), flush=True)
    for b in bps:  # step off the breakpoint before continuing
        g.cmd('z0,%x,4' % b)
    g.cmd('s')
    for b in bps:
        g.cmd('Z0,%x,4' % b)
for b in bps:
    g.cmd('z0,%x,4' % b)
g.s.sendall(b'$D#44')
