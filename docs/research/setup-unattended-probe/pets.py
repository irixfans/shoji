# usage: pets.py IN OUT TIMESTAMP   set a PE file's TimeDateStamp and recompute its CheckSum
import struct, sys
d = bytearray(open(sys.argv[1], 'rb').read())
pe = struct.unpack_from('<I', d, 0x3c)[0]
struct.pack_into('<I', d, pe + 8, int(sys.argv[3], 0))
off = pe + 4 + 20 + 64
struct.pack_into('<I', d, off, 0)
n = len(d)
x = bytearray(d) + (b'\0' if n % 2 else b'')
s = 0
for i in range(0, len(x), 2):
    s += x[i] | (x[i + 1] << 8); s = (s & 0xffff) + (s >> 16)
s = (s & 0xffff) + (s >> 16)
struct.pack_into('<I', d, off, (s + n) & 0xffffffff)
open(sys.argv[2], 'wb').write(d)
