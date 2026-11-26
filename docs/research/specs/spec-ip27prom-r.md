# IP27 CPU PROM 6.156, work package r: cache clear, alias jumps, program entry, the node's heaps and board lists

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200` with one
processor, from reset to the DONE after `Discovering local IO` (9,500,473 records). Grades: **established** = read in the instructions and seen
in the trace; **observed** = the function ran in the trace and its effect is in the requests, but not every input was seen; **inferred** = read
in the instructions only; **unknown**. Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs through the
mapped window. All twenty-seven routines run in the stock capture after the PROM has copied itself to RAM (slice 3).

## Cache and alias routines (hand assembly, no stack)

| Address | Behaviour | Grade |
|---|---|---|
| 0x03aac | Reads the secondary cache size (0x03070), zeroes TagLo, TagHi and the error-control register, then does an index invalidate (`cache 0x3`) of way 0 and way 1 of every 128-byte line from the start of cached XKPHYS, `size >> 8` plus one times. | observed |
| 0x059a0, 0x05a1c | Jump to their own body through the uncached alias of flash (`0xffffffffbfc00000 + offset`), call 0x057f0 with (61, 2, flash base, 0x68016, 0x6c016) (0x059a0) or (60, 3, flash base, 0x6802e, 0x6c02e) (0x05a1c), then return to the saved return address with its top bits set to the mapped window (`0xc000...`). The body is in the same function entry, after the `jr`. | observed |
| 0x045f8 | `(entry, a, b, flags, stack)`: runs the cache clean-ups the low three bits of `flags` select (0x3470, 0x34ec, 0x356c), loads a0 and a1 with `a` and `b`, takes the return address back, replaces the stack pointer when `stack` is non-zero and jumps to `entry`. The same entry holds a second routine, which no stock run calls: it saves s0-s8 and the return address in the block at a0, calls a1 with a2, restores them and returns. | observed (the jump); the second routine inferred |

## Small helpers

| Address | Behaviour | Grade |
|---|---|---|
| 0x3e4c0 | `(addr)`: the low 20 bits of `addr` OR `0x1a00000`. | established |
| 0x3e758 | `(base)`: stores 0 to the words at +188, +200, +196, +192, +216, +220, +224, +228, then `0x1201ff` to +184 and +212. | established |
| 0x3e78c | `(base)`: stores `0x80000000` to +184 and +212, waits 2 microseconds (0x5ad88), stores 1 to both. | established |
| 0x3e87c | `(base, index)`: fills 126 doublewords from `base + (index << 11)`: `0x40404040` in the low half and, from bit 32, the four consecutive bytes `b + 65 .. b + 68`, with `b` stepping 0, 4, 8, 0, 4, 8, ... | established |
| 0x3e8f4 | `(base, count)`: zeroes `count * 1024` bytes at `base`; nothing when the doubleword count `(count << 7)` as a 32-bit value is not positive. | established |
| 0x3e34c | `(serial, out)`: the big-endian bytes of `serial + 0x003b1af409d513c2` are written to `out` in the order 4, 3, 5, 2, 6, 1, 7, 0. | established |
| 0x50fc0 | `(widget)`: when the boot flash word at 0x90 is non-zero, 0x3722c's answer for `widget`; else 0. | established |
| 0x511d4 | `(nasid, index)`: in the node's cached RAM window, reads the doublewords at `+0x20a8` (stride) and `+0x2088` (table start) and writes the entry at `start + index * stride`: the tag from the gp table (`HAMMER\1`) at +0, 0 at +16, all ones at +24, 0 at +32. | established |
| 0x51228 | Calls 0x46494 with the caller's arguments and returns its result. | established |

## The node's heap and board entries

The node's RAM window is `0x9600000000000000` plus the node in bits 39:32. The doubleword at `window + 0x2048` is the offset of a root record
(masked to 40 bits) that starts with the magic `0xbeedbabe` and holds at +12 the offset of a table of 12-byte heap descriptors: the limit at +4
and the next free offset at +8.

| Address | Behaviour | Grade |
|---|---|---|
| 0x41b8c | `(nasid, kind, size)`: `nasid` -1 means the node the code runs on (0x5ac1c). With the wrong magic, prints the value read and the node and returns -1. Kinds 0, 1 and 2 use the descriptor at `table + 12 * kind`; kind 3 uses the one at `(word 16 of the table + 7 & ~7) + 16` in the window; any other kind returns -1. The size is rounded up to 8; the block takes it plus 16. Returns -1 when the next free offset plus that is not below the limit, else stores the new next-free offset and returns the old one. | established for kinds 1 and 2; the failure paths inferred |
| 0x41d20 | `(nasid, rec)`: takes 192 bytes from heap 1; -1 returns 0. Stores the offset in the record's table at `rec + 36 + 4 * count` (count is the byte at +23), raises the count, and fills the entry: all ones at +28 and +16, 255 at +24, 0 at +8, +6, +4, 255 at +3, 1 at +2 and +1, 255 at +0, and bits 13:12 of the halfword at +36 from bits 7:6 of the halfword at `rec + 10`. Returns the entry's address. | established |
| 0x41efc | `(base, rec, slot, kind, probe)`: the node is the signed halfword at `rec + 32`. Makes an entry through 0x41d20 (0 prints the node and returns 0), sets the halfword at +34 to the node, +32 to `base >> 24`, the word at +28 to `node << 4`, +24 to `slot`, all ones at +16, 0x31 at +2 and `kind` at +0; with `probe` set, the low byte of the word at `base + (slot << 12) + 0x20008` goes in +3. Then a 32-byte block from heap 2 goes in the word at +48 (failure prints the node). Returns the entry. | established; the `probe` register read inferred |

## The node's heap tables, board lists and Hub register reads

| Address | Behaviour | Grade |
|---|---|---|
| 0x127dc | `(rec)`: 0x12b14's error when it is negative; else the word at +136: -6 when its top bit is clear, otherwise bits 30:29. | established |
| 0x46360 | `(kind)`: the size of heap `kind`: 2112 (0), 25344 (1), 17160 (2); another kind prints it and gives -1. | established for 0 to 2 |
| 0x4629c | `(nasid)`: 192 bytes from heap 0 (0x41b8c); -1 returns 0. Fills the record: all ones at +144 (word), +24 (doubleword), 0 at +136 (doubleword), +22, +20, +18, 1 at +16, `0xfffe` at +14, 255 at +5, 0 at +0 (word), +23, 1 at +9 and +8, 0 at +7, 2 at +6, the node at +32 (halfword), 1 at +4, and 24 words of zero from +36 to +128. Returns its address. | established |
| 0x463d0 | `(nasid)`: starts the node's table: the magic in the root, 24 at root +16, 80 at root +12, and at `(page word 72 + page word 88 - 3065) & ~7` plus 16: the same value plus 32 as a word and 0 in the doubleword at +8 (the page is the node's window at +0x2000). | established |
| 0x46494 | `(nasid)`: the heaps of a node (-1: this node). Prints the node, root and the length at page +92, clears that many bytes (0x4667c), starts the table (0x463d0), then for kinds 0 to 2 stores the running start in descriptor words 0 and 8, asks 0x46360 for the size (negative counts as 0), and either stores start plus size as the limit (and moves the start on) or, when that passes `page +72 + page +88 - 3072`, prints the kind and size and stores the start as the limit. Then it moves the first heap's limit to the midpoint of its start and limit and puts the heap 3 descriptor at that midpoint rounded up to 8, plus 16: start `midpoint + 144`, the same in word 8, and the limit of descriptor 2's start less 16. | established (every heap fits) |
| 0x474a8 | `(rec, from, kind)`: in the board record's entry table (count at +23, offsets from +36), the first entry after `from` whose first byte is `kind`; `from` zero starts at the first entry; no match gives 0; a `from` that is not in the table prints it and gives 0. | established |
| 0x475d0 | `(nasid, size, shift)`: from the node's page registers (+408 shifted right 13, +396): `*shift` is the bit length of the first and `*size` the second, rounded to half of 4096 << (length - 1) when it is not a multiple of that, in which case `*shift` is one less. | established |
| 0x40264 | `(node word, block, widget)`: bit 7 of byte 2 of the word at +12 of the Hub I/O register block these name (the block is `0x9200000000020000` plus the widget in bits 31:24, the block's low byte in bits 19:12 and its bit 7 in bit 8, the node in bits 47:32). | established |
| 0x402e8 | `(node word, block, high, widget)`: the word at +8 of the same block, with `high` shifted left 39 and OR'd into the block. | established |
| 0x40510 | `(nasid, len)`: when the node's allocator word plus `len` is below the end of the node's memory, calls 0x39f0c and returns the word as it was; else 0. | established |
| 0x3f7cc | `(nasid)`: reads the Hub status doubleword at +0x3a8 of `0x9200000001c00000` plus the node; when bits 7:4 and 19:16 differ, for each of bits 50:36 that is set reads the word named by the matching doubleword at +1024 (32 bytes apart, `(value >> 2) & 0x3ffffffffff` shifted left 3 in uncached memory) with a 100 microsecond wait; reads the status again and prints a line when the two still differ. | established (nothing pending seen); the loop inferred |

## Rebuild notes

The functions that came out larger than SGI's sit in free flash (`.text.ovf`). Array indexing by a variable index pulls in the panic machinery and makes
the linker fail with "Cannot allocate memory", so 0x3e34c writes its eight bytes by constant index. The differential harness found two defects
in the first version: the bad-magic line of 0x41b8c prints the magic value as well as the node, and the harness needed to accept a return through any alias
of its sentinel address for the two alias routines.
