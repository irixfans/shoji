# IP27 CPU PROM 6.156, work package ak: small routines of slice 6 (flash 0x2a9a0, 0x2aa0c, 0x393cc, 0x3bb24, 0x3bb8c, 0x3d124, 0x3d138, 0x3d2a8)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses.
Offsets from the PROM's data are from the global pointer; `pool` is the text it names.

| Address | Behaviour | Grade |
|---|---|---|
| 0x2a9a0 | `(rec, name)`: when `name` starts with the seven characters of the PROM's text at gp-32544 plus 2088 (0x3726c) and the record's doubleword at +72 is below 2, prints a line (0x57844, text at +32288) and calls 0x2a544 on the local node (0x5ac1c). Gives 1 | inferred |
| 0x2aa0c | `(rec, key)`: the index of the first of the record's 128-byte entries (from +128, their number a doubleword at +120) for which 0x4791c answers 0, or -1 | inferred |
| 0x393cc | `(nasid, rec)`: reads the node's register at +24 of the PROM's base (gp-30808). When bits 33:32 are not both clear swaps the 3-bit fields at bits 8:6 and 11:9, 14:12 and 17:15, 20:18 and 23:21, writes the register back, then asks 0x474a8 for a record from `rec` (arguments 0 and 3) and swaps the halfwords at +60 and +62 of what it finds | inferred |
| 0x3bb24 | `(rec)`: stores at +14 the number that the variable named at gp-31216 plus 392 holds for the node `rec`'s address names (bits 39:32), or plus 376 when the machine word at `0x9000000010000090` is not zero (default "0", 0x58b60 then 0x55590). Gives that number | inferred |
| 0x3bb8c | `(rec, v)`: stores `v` at +24. For each of the `rec` byte +23 words from +36 forms the address 0x9600000000000000 plus the low 40 bits of the word and the node's bits (as 0x3bb24 takes them) and stores `v` at +16 of it when the byte there is 2 | inferred |
| 0x3d124 | `(rec, i)`: clears the word at +284 of the 64-byte slot `i & 7` | inferred |
| 0x3d138 | `(rec, addr, out, count)`: reads bytes from the device whose halfword is at the start of `rec`, one request (0x5435c) each under the lock 15 (0x546b0 with 5,000,000, 0x556d8 after), the request address `0x50 | ((addr >> 8) & 7)` and `addr` low byte as its data, 1,000,000 as its timeout, into `out`. `count` of them when not negative; when negative until the next byte of `out` is zero or `-count` are read. Gives the last request's answer, negative when it failed (the bytes before it are kept). When the byte at gp-31152 plus 28,824 is 55 and `addr` is 1792 to 1807, copies `count` bytes from the PROM's table at +27,032 plus `addr` and gives `count`. A count of 0 never ends (SGI's loop compares the count with a counter that starts at 1) | inferred |
| 0x3d2a8 | `(rec)`: reads one byte at 1792 (0x3d138): -124 unless it is 0x37, a negative answer as it is, 0 when it is | inferred |

The stock run executes all eight (executed.d/s6.txt), but its trace has no RAM stores, so which paths each takes is not recorded. The harness (`scenarios_ak.py`; 12, 30, 20, 8, 12, 4, 40 and 10 seeded scenarios, and the three stack arguments of 0x5435c compared as low words)
compares both builds. Frames are SGI's 16, 48, 16, 32, none, none, 128 and 16 bytes. 0x2a9a0, 0x2aa0c, 0x3bb24, 0x3bb8c and 0x3d138 come out a few bytes over their ranges and run as overflow functions.
