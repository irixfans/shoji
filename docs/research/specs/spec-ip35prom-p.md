# IP35 CPU PROM 6.210, work package p: the config-record builders, the serial DMA diagnostic and the request entry helpers

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the slice 4 stock trace ([notebook](../../notebooks/prom.md)). Grades and conventions as in [package a](spec-ip35prom-a.md),
[package k](spec-ip35prom-k.md) and [package m](spec-ip35prom-m.md): established (the instructions were read), observed (the stock run executed the routine on the model).
These are 23 of the 117 routines slice 4 adds (reset to `becoming partition master`): none of them runs before `Copying PROM code to memory ... DONE`. Arguments are in `a0` upward in SGI's order,
"calls F" is a call of the routine at flash offset F, "reports" is a call of `0x680cc` with a string of the PROM's own data, and "pool `p` of a node" is a take of memory from the node's heap by `0x53fb0`
(package o's bump allocator: the node, a pool number and a size; the result is an offset, -1 when full).

**What the slice does with them.** After the memory test and the copy of the PROM to RAM, the PROM discovers the node's local I/O: it walks the slots of a bridge, reads each device's identifier
and adds a record under the node's configuration tree for each one it knows. The builders below make those records: each takes a 192-byte record from pool 1 of the node (`0x54494`), links it
into its parent (a count byte at +23 and offsets from +36), fills in a type byte at +0 and the fields that depend on the device, and takes a block (32 or 296 bytes) from pool 2 for the record's own
data, reporting an "add failed" or "allocation failed" message and returning 0 when either fails. `0x47fe8` is the walker. `0x46fa0` is a diagnostic that runs a DMA test through the serial ports of the I/O chip
when the walker asks for it. `0x63d38`, `0x63e18`, `0x640f4`, `0x64198` and `0x49cf8` handle a table of 24-byte request entries (a state word at +328: -1 free, 0 open) used for a request to a node.
The record layouts are read from the stores only: what the type numbers and the fields mean is not known beyond what the messages say.

| Address | Behaviour | Grade |
|---|---|---|
| 0x45990 | Zeroes the words at +188, +192, +196 and +200 of `rec` and stores 0x1201ff at +184; when the node's kind word (bits 15:12) is 0x8000, or the global one is 0x4000, it also zeroes +216 to +228 and stores 0x1201ff at +212. | established |
| 0x45a2c | Stores 0x80000000 at +184 of `rec`, waits 2 with 0x6b79c, stores 1 there; for the same two node kinds it mirrors both values at +212. | established |
| 0x45b90 | Fills the first 1,008 bytes of 2 KiB block `n` of `buf` with doublewords whose bytes count up in threes (0x41 to 0x4c, four to a word) over 0x40404040. | established |
| 0x45c08 | Zeroes `n` blocks of 1,024 bytes at `buf`. | established |
| 0x46470 | Adds a type 0x22 child of `parent` (node from its halfword at +32) with `slot` at +24 and takes 32 bytes from pool 2 (+48); a failed add or take is reported with 0x680cc. | established |
| 0x46a04 | Adds a child of `parent` for slot `slot` of the block at `addr`: type 0x25 with `kind` at +56, or for `kind` 0x2e type 0x2e and 40 at +56; byte +3 is the word at `addr` + `slot` * 4096 + 0x20008. Zeroes `n` doublewords from +64, stores `n` at +60. | established |
| 0x46bcc | Adds a type 6 child of `parent` for slot `slot` of the block at `addr`, fills the two sub-records at +72 (type 0x13) and +128 (0x12), sets bit 4 of `parent`'s byte at +9 and takes 32 bytes from pool 2 (+176). | established |
| 0x46f58 | Reads the doubleword at +936 of the node's block; reports with 0x680cc when its bit fields 7:4 and 19:16 differ. | established |
| 0x46fa0 | The diagnostic that sets up two DMA test buffers for the serial ports of an IOC3 (mode in the low 4 bits of `mode`, flags 0x10, 0x20 and 0x40) and polls for them to finish; reports its timeouts and allocation failures. Behaviour not decoded line by line. | established |
| 0x47be0 | The node block lookup of `node_word_8` (0x47c98) with `b` and `c` swapped and 0 as the fifth argument; returns bit 23 of the word at +12. | established |
| 0x47ee4 | Adds a type 5 child of `parent` for the device at `addr` (its id word at +4 gives the bytes at +3 and +10), takes 296 bytes from pool 2 (+48), sets +56 to 0xff and +57 to 7. | established |
| 0x47fe8 | Walks the slots of a bridge, reads each one's identifier and adds records under `parent` by it (calls 0x49e48, 0x46a04, 0x4662c, 0x46470, 0x46bcc, 0x4653c, 0x46af4 and 0x46324); reports each slot, with `flags` bit 0 for more output. 1,026 instructions, 432-byte frame; behaviour not decoded line by line. | established |
| 0x48ff0 | Reports and returns 0 for a zero `rec` or `raw`. Otherwise copies `label` to +153 of `rec`, adds a record for `raw` with 0x47ee4 (slot byte raised by 16 for one id and class), stores a heap copy of `name` at +136 of it, saves it through `out` and returns 1; 0 when the add fails, or for id 0xc002 with bit 5 of the word at +12 clear. | established |
| 0x4925c | Allocates a record with 0x54a90 for the node of `addr` (or the halfword at +150 of `src` when its byte at +4 is 2), copies `src`'s kind and fields into it, puts `idx` at +5 and links it with 0x54568; returns it, or 0 after a report. | established |
| 0x49cf8 | Claims an entry for the node in `ctx` (a halfword) with 0x640f4, builds a 128-byte request, polls it with 0x63e78 and 0x63d38 and hands the reply to 0x63b24; releases the entry and returns -100 or -103 on failure. | established |
| 0x49e48 | Adds a child of `parent` of type `kind` for slot `slot` of the block at `addr`; a nonzero `with_class` reads byte +3 from the table at +0x20008. Takes 32 bytes from pool 2 (+48). | established |
| 0x50934 | Sums the words at +0x2048 and +0x2058 of the node's block, reads the word at offset (sum - 3,065, rounded down to 8) + 16 and, when it plus `size` is below the sum, calls 0x44d08 and returns it; else returns 0. | established |
| 0x54494 | Takes 192 bytes from pool 1 of `node` with 0x53fb0 and, unless that fails (returns 0), links it into `parent` (count byte at +23, offset table at +36), gives it the default header fields and returns it. | established |
| 0x54a90 | Takes 192 bytes from pool 0 of `node` with 0x53fb0 and fills in its header (type byte 1 at +4, 0xff at +5, -1 at +24 and +144, `node` at +32); returns it, or 0 when the take fails. | established |
| 0x63d38 | Calls 0x534b0 on entry `idx`; while it returns -6, waits (0xeefc, 500) and tries again up to 49 more times. On a result of 0 or more it returns the result of 0x533e4 on the entry with 2,000,000 ticks, else that error. | established |
| 0x63e18 | Entry `idx` (24 bytes each, word at +328): returns -7 unless that word is 0; else marks it free (-1), clears the word at +336, zeroes the 140 bytes its pointer at +344 names and clears the pointer; returns 0. | established |
| 0x640f4 | Picks entry `n` \| 16 (`n` from 0xf2e8); returns -10 when its word at +328 is not -1. Else clears +328 and +336, stores `value` at +332 and points +344 at one of three 140-byte buffers at +904 (entry number below 4, 4, above 4); returns the entry number. | established |
| 0x64198 | Calls 0x58948 with a zero fill value: zeroes `len` bytes at `dst`. | established |

**Rebuild.** All 23 are SGI's instruction sequences in `naked_asm` with SGI's registers, frame and delay slots, and assemble to SGI's bytes (the overlay's output differs from the shipped payload in these 10,996
bytes in none). Rust was not tried: the builders run on the path QEMU schedules the two processors by instruction count, and every one is a chain of field stores whose count a rewrite would move.
`0x45b90` and `0x640f4` use `movn` and `movz`, which `tools/pack/asmgen.py --n64` decodes as the R10000 (MIPS IV).

**Harness.** `tools/ip27prom-diff/scenarios_ip35.py` holds 222 scenarios named `p.*`, all identical to SGI's bytes. They drive each routine's stores, calls and results from scripted callee results (pool takes that succeed
and fail, a node kind word at the two values the routines compare, device ids, request replies). They reach every instruction of 21 routines. `0x46fa0` is reached in 417 of 684 instructions and `0x47fe8` in 515 of 1,026:
the rest needs more of the callees' behaviour than the scripts give (a second DMA pass, the identifiers of devices the walker has a path for but the scenarios do not name).

Unverified: what the type bytes, the +56 words and the pool 2 blocks are for; what the DMA test writes and polls (the test pattern `0x45b90` fills is read, the registers `0x46fa0` polls are not); the 267 and 511
instructions of the two large routines no scenario reaches; the paths of `0x48ff0` for an id other than the two it compares.
