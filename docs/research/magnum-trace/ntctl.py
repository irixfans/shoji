#!/usr/bin/env python3
"""Drive a magnum guest through QEMU's QMP socket: keys, text, screenshots.

usage: ntctl.py SOCK key K [K...] | type TEXT | shot FILE.png | hmp CMD...
Keys are QEMU sendkey names (ret, tab, f10, ctrl-alt-delete, ...).
"""
import json
import os
import socket
import struct
import sys
import time
import zlib

SHIFTED = {c: k for c, k in zip('~!@#$%^&*()_+{}|:"<>?',
                                r"`1234567890-=[]\;',./")}
NAMED = {' ': 'spc', '\n': 'ret', '\\': 'backslash', '/': 'slash',
         '.': 'dot', ',': 'comma', ';': 'semicolon', "'": 'apostrophe',
         '-': 'minus', '=': 'equal', '[': 'bracket_left',
         ']': 'bracket_right', '`': 'grave_accent'}


def qmp(path):
    s = socket.socket(socket.AF_UNIX)
    s.connect(path)
    f = s.makefile('rw')
    f.readline()
    f.write(json.dumps({"execute": "qmp_capabilities"}) + "\n")
    f.flush()
    f.readline()
    return f


def hmp(f, cmd):
    f.write(json.dumps({"execute": "human-monitor-command",
                        "arguments": {"command-line": cmd}}) + "\n")
    f.flush()
    while True:
        r = json.loads(f.readline())
        if 'return' in r or 'error' in r:
            return r.get('return', r.get('error'))


def keyname(c):
    if c in NAMED:
        return NAMED[c]
    if c.isupper():
        return 'shift-' + c.lower()
    if c in SHIFTED:
        return 'shift-' + keyname(SHIFTED[c])
    return c


def ppm_to_png(src, dst):
    b = open(src, 'rb').read()
    parts, i = [], 0
    while len(parts) < 4:
        while b[i:i + 1].isspace():
            i += 1
        j = i
        while not b[j:j + 1].isspace():
            j += 1
        parts.append(b[i:j])
        i = j
    i += 1
    w, h = int(parts[1]), int(parts[2])
    raw = b''.join(b'\0' + b[i + y * w * 3:i + (y + 1) * w * 3]
                   for y in range(h))

    def chunk(t, d):
        c = struct.pack('>I', len(d)) + t + d
        return c + struct.pack('>I', zlib.crc32(t + d))
    png = (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
           + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))
    open(dst, 'wb').write(png)


def main():
    sock, cmd, args = sys.argv[1], sys.argv[2], sys.argv[3:]
    f = qmp(sock)
    if cmd == 'key':
        for k in args:
            hmp(f, 'sendkey ' + k)
            time.sleep(0.25)
    elif cmd == 'type':
        for c in ' '.join(args):
            hmp(f, 'sendkey ' + keyname(c))
            time.sleep(0.15)
    elif cmd == 'shot':
        # args: PNG path as seen by QEMU (/work/..) and host dir mapping
        pre = os.environ.get('QPREFIX', '/work')
        host = os.environ.get('WORK', '/work') + args[0][len(pre):]
        for _ in range(20):   # a gdb stop can make the dump miss; retry
            hmp(f, 'screendump ' + args[0] + '.ppm -f ppm')
            if os.path.exists(host + '.ppm'):
                break
            time.sleep(0.5)
        print('ok')
        ppm_to_png(host + '.ppm', host)
        os.unlink(host + '.ppm')
    elif cmd == 'hmp':
        print(hmp(f, ' '.join(args)))


main()
