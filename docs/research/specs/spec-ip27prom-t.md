# IP27 CPU PROM 6.156, work package t: the node's identity chip, the letter-pattern check, the board entries and the secondary cache test

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200` with one
processor, from reset to the DONE after `Discovering local IO` (9,500,473 records). Grades: **established** = read in the instructions and seen
in the trace; **observed** = the function ran in the trace and its effect is in the requests, but not every input was seen; **inferred** = read
in the instructions only; **unknown**. Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs through the
mapped window.

## The identity chip

The node's NIC is a one-wire serial-number chip ("using BaseIO nic" on the console). 0x3e07c reads it; the others use the answer.

| Address | Behaviour | Grade |
|---|---|---|
| 0x3e07c | `(bus, a, out)`: with no `out` prints a line and gives 6. Probes the bus (0x3e054, a negative or zero-length answer is returned; a positive one prints two lines and gives 4). Then asks for chip identifiers (0x3ded8) until one has a family code of 4, 6, 8, 9, 10, 12, 137 or 145; sends the read command 0xf0 and two zero bytes (0x3de5c), reads 14 bytes (0x3ddf0) and checks that the first is 141, the second 10 and the CRC (0x3dd68 over the 13 bytes after the first, run twice from zero) is 0xb001; any failure asks for the next chip. The serial number is bytes 11 down to 6 of the reply, copied to `out` in that order | established |
| 0x3e3d8 | `(a, word, out)`: sets `*word` to 0x200000 (a missing pointer prints a line), then reads the serial number into `out` with 0x3e07c on the table at flash 0x05bc8, trying twice; the second failure prints the error. Gives the last answer | established |
| 0x3f4e4 | `(x, sel)`: nothing unless the machine word (flash offset 0x90) is set. Reads the chip of the I/O block `sel` of widget `x` (blocks below 2 are 2 MB apart from 2 MB, the rest 1 MB apart from 4 MB) into six bytes with 0x3e3d8, finds the node's first board of type 'A' (0x45884) and the entry in the table slot its count names (one past the last entry, as SGI reads it), which must be of kind 26 (else a line); the serial (the six bytes, big-endian; 0 and a line when the read failed) goes through 0x3e34c into the entry at +56. A missing board or empty table prints a line | observed |

## The letter pattern

| Address | Behaviour | Grade |
|---|---|---|
| 0x3e4d8 | `(verbose, go_on, base, index, id)`: checks the 126 doublewords 0x3e87c writes at `base + index * 2048 + 1024`: doubleword `i` must have its top four bytes equal to four consecutive letters starting at `'A' + 4 * (i mod 3)` and the low half equal to 0xc0c0c0c0 under the mask 0xc0c0c0c0 (the low six bits of each low byte are not compared). A bad doubleword counts; the scan ends after four, at the end, or at the first when `go_on` is 0. `verbose` prints the range, each bad doubleword (with the expected and read values and its number) and a summary. Gives the number of bad doublewords | established |
| 0x3e6c8 | `(rec, addr)`: sets the words of a request block at `rec` from 0x3e4c0 of `addr` (+180), the Hub register at +0x20 of the node's I/O space (+176: its low nibble in bits 31:28 and byte 4 of the address) and the constants 4095 (+204, +232), 0x101201ff (+184), 0x10120014 (+212) and -1 (+28) | established |

## The board entries

| Address | Behaviour | Grade |
|---|---|---|
| 0x3ed94 | `(base, rec, slot, ty)`: a new entry in the board record `rec` from 0x41d20 for the node in the halfword at `rec` + 32 (no room prints a line and gives 0): type `ty`, kind 49, all ones at +16, slot at +24, the high byte of `base` at +32, the node at +34, the low byte of the ID register of the block `base + slot * 4096` at +3, words +64 to +128 cleared, and a 32-byte allocation from heap 2 (0x41b8c) at +48 (-1 prints a line). Gives the entry | established |
| 0x3f1a8 | `(base, rec, slot)`: a new entry as above with type 6 and kind 17, and a second record at +72 and +128 (types 19 and 18, kind 17) with the same node, slot, ID byte and `base` high byte; +176 gets the heap 2 allocation. First it looks in the node's own table (four reads of the local node number through 0x5ac1c) for a live record whose +34 byte equals the high byte of `base`: found prints one line and sets bit 4 of byte 9 of `rec`, else another line | observed |
| 0x41410 | `(x)`: a board record for the node in bits 39:32 of `x` (0x4629c; none prints a line and gives 0): +5 is 33; +10 the number from 0x5485c when the machine word is set and 0x50fc0 finds no widget, else (low nibble, bit 5 set) from 0x5485c when the option flag at flash 0xa8 is set, else from 0x419cc over the high byte of `x` and 0x41b68. Gives 0x458ec of the node and record | inferred |

## The secondary cache test (hand assembly)

| Address | Behaviour | Grade |
|---|---|---|
| 0x035f4 | `(out)`: tests the secondary cache's tag array and data array with the index cache operations on every line of both ways: two pattern pairs read from flash at 0x74b00 (each XOR-ed with 0xffffcdff and 0xf and stored with index-store-tag, then read back with index-load-tag), a counting pattern, then the data array with the ErrCtl register set from the table and index-store/load-data. A mismatch stores ten registers through `out` and gives 5 or 6 (data array, way 0 or 1) or 18 or 19 (tag, way 0 or 1); a pass gives 0. The stock run takes the pass | observed |

## Rebuild notes

All but 0x035f4 are larger than SGI's or sit in the flash tail; 0x035f4 assembles to SGI's bytes. The call to `fn_3e3d8` from 0x3f4e4 keeps its result: the rebuilt 0x3e3d8 can fail like SGI's.
