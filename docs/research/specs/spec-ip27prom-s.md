# IP27 CPU PROM 6.156, work package s: the flash layer's verify, program, poll and identify routines and the promlog's variable writer

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200` with one
processor, from reset to the DONE after `Discovering local IO` (9,500,473 records). Grades: **established** = read in the instructions and seen
in the trace; **observed** = the function ran in the trace and its effect is in the requests, but not every input was seen; **inferred** = read
in the instructions only; **unknown**. Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs through the
mapped window.

The routines work on the flash context package d describes (base pointer at +0, bus kind at +8, hook at +16, the scrambled flag at +88, the log
cursor and banks from +104). Bus kinds: 0 a doubleword bus whose data byte sits in the high byte of a word read, 1 a halfword bus (the low byte of
each halfword is the data), 2 a bus of 16-bit data, 3 a doubleword bus read as signed. A chip is unlocked with three writes (0x5555 gets 0xaa,
0x2aaa gets 0x55, 0x5555 gets the command) through `0x0a6dc`, or on the halfword buses by three halfword stores at the matching byte offsets
(0xaaaa, 0x5554, 0xaaaa from the base).

## Verify, program and poll

| Address | Behaviour | Grade |
|---|---|---|
| 0x09c4c | `(ctx, off, src, len)`: compares `len` bytes at `src` with the chip from byte offset `off`: kinds 0 and 3 read aligned doublewords and take the bytes from the top, kind 1 reads one halfword per byte (all of it must equal the source byte), kind 2 reads bytes. A difference gives -4, a match or a length of 0 gives 0. Kinds 1 and 2 return 0 when `off` is not below `off + len` (32-bit sum). Any other kind gives 0 | established for kind 0, inferred for the others |
| 0x09e64 | `(ctx, idx, src, len)`: programs `len` bytes from `src` at index `idx`. Kind 0 and 1: one byte at a time; a byte equal to the chip's is skipped, a byte that needs a bit set that is clear gives -3 (the check is `want & ~current`), otherwise the unlock, the command 0xa0 and the data (a doubleword store at `idx * 8` for kind 0, a halfword at `idx * 2` for kind 1), then the poll; a poll error is returned. Kind 2: halfwords, both source and length must be even (else -7), index in bytes, the poll checks the low byte. Other kinds and lengths that are not positive give 0 | kind 0 observed, the rest inferred |
| 0x0a164 | `(ctx, idx, want)`: waits for the chip to finish the byte at `idx`. The byte read back (kind 0 through a word read, kind 1 the low byte of the halfword at `2 * idx`, kind 2 the byte at +1) equals `want`: 0. Otherwise, when the timeout flag (bit 5, bit 2 on a scrambled bus) is set in it, one more read decides: still not `want` gives -2, else 0; without the flag the hook is run and the wait goes on. The hook (when present) runs once first, and a non-zero answer from it at any point gives -5, as does an unknown bus kind | kind 0 observed, the rest inferred |
| 0x1be24 | `(ctx, off, src, len)`: the programmer, then the verifier; the first negative answer is returned, else 0 | established |

## Identifying the chip

| Address | Behaviour | Grade |
|---|---|---|
| 0x0a888 | `(ctx, id_a, id_b)`: resets the chip (0x0adac), sends the autoselect command (unlock, 0x90 at 0x5555) and reads the manufacturer and device codes: kind 0 reads the bytes at base and base + 1 (bit-reversed when the scrambled flag is set), kinds 1 and 2 the halfwords at +0 and +2. The codes go to `*id_a`, `*id_b` and the context (+92, +96), the chip is reset again, and the pair decides: (1, 0x22da), (32, 0xd7) and (4, 0x22da) set the bus kind to 2 and give 0; (173, 213), (32, 241), (1, 213) and (1, 173) give 0; every other pair gives -6 | established for the parts the stock run finds, inferred for the rest |
| 0x2ad8c | `(ctx, id_a, id_b)`: clears the scrambled flag and identifies; on failure sets the flag and identifies again; when that fails too the flag is cleared and the first answer returned | observed |

`functions.txt` held 0x2ad8c as one entry of 432 bytes; it is three functions: 0x2ad8c (112 bytes), 0x2adfc (212, which prints the identification and is not run before the menu) and 0x2aed0 (108). Only the first is executed.

## The promlog's variable writer

The log is two banks of entries; each entry has a header word (bit 31 valid, bits 30:29 kind, bit 28 the log's stamp bit, bits 27:24 the name length, bits 22:16 the value length), then the name and the value.

| Address | Behaviour | Grade |
|---|---|---|
| 0x16194 | `(ctx, name, value)`: reads the entry at the cursor (0x12b14 first: its error is returned). A header that is not valid or has kind 3 gives -6. Reads the name (length from the header, starting 2 bytes after the cursor) and the value (after the name) through 0x2ac3c into the buffers given, each ended with a zero byte; a buffer pointer of 0 skips that part. A read that fails prints the error (0x1c09c names it) and gives -1 | established |
| 0x16320 | `(ctx, name, kind)`: moves to the next entry of that kind (98 means any): when the cursor lies in the second bank and the kind is not 2 or 98 it first goes to the start of bank 0. Then it steps (0x12820) until the entry's name matches (0x4791c); gives 0 on a match and -5 at the end marker | observed |
| 0x1257c | `(ctx)`: the cursor to the start of bank 0, then to the first live entry (0x12820 with 3), unless the first entry is an end marker, which gives 0. 0x12b14's error is returned | established |
| 0x125e8 | `(ctx, flags, ...)`: lists the log. Bit 0 of `flags` takes a count from 0x32cbc, else all; bit 1 a number of entries to skip from 0x32cbc; bit 2 the node from 0x32cbc, else the local node. Opens the log (0x1bc5c, kind 4) and, with no skip, goes to the first entry of kind 2 (0x1642c); with one, rewinds (0x1257c) and steps over that many (0x1240c with 2). For each of up to the count entries it reads the name and value (0x16194), tests the entry kind against a mask (0x32d30, bit 23) and prints `%c %-5s: %s` with A or B by the stamp bit. An error other than -5 is printed with its name | observed for the unlimited listing, inferred for the rest |
| 0x12ec8 | `(ctx, name, value)`: rewinds and checks whether an entry of `strlen(name) + strlen(value) + 2` bytes fits behind the cursor in the bank (limit: the bank's end less 4): 0 when it does. Otherwise goes to the start of bank 0 and walks to the end marker adding up the live entries of kinds 0 and 1 (each rounded up to a multiple of 4); gives -8 when the survivors and the new entry fit the other bank, else -9 | inferred |
| 0x130c0 | `(ctx, name, value, kind, write)`: writes the header word (valid, the kind, the stamp bit, the two lengths) and then the name and the value behind the cursor through 0x1be24, or with `write` clear only checks them (0x05c10). A name of 16 or more bytes or a value of 128 or more gives -10. A failed step prints the error and gives -1, except that a check failing with -3 gives 0. A clean write gives 0 and a clean check 1 | inferred |
| 0x132e8 | `(ctx, name, value)`: sets a variable. Finds it (0x1642c, then 0x16320 by name); if found, a check of the new value in place (0x130c0 with `write` clear) that gives 1 is followed by the write; a check that gives 0 means the old entry must be replaced. Otherwise cleans the bank (0x13010), makes room (0x12ec8, and when it says -8 the bank swap 0x12c94) and writes behind the cursor. Errors other than the "not found" -5 are returned | inferred |

## Rebuild notes

Eight of the routines are larger than SGI's and sit in free flash. Two properties of the rebuilt callees needed care: `fn_2ac3c` always returns 0, so the
compiler dropped the error paths of its callers until the call went through a pointer it cannot see through; and the log open routine is not marked
never-inline, so it was inlined into the lister until it was called at SGI's address. A match on four bus kinds became a jump table in a data section the flash has no room for;
plain tests on a value the compiler cannot see through stop that.
