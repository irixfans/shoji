# IP30 PROM 4.17, work package j: the rest of start-up up to `Re-Initializing PDS` (slice 2)

Written from the shipped 4.17 image (sha256 `ee4722ca...`, see [work package a](spec-ip30prom-a.md)) and the stock trace on QEMU's `octane` that stops at the console text `Re-Initializing PDS`.
Grades and conventions are [work package g](spec-ip30prom-g.md)'s; callee names are flash offsets and mean no more than what the callee does here. The flash data store (PDS) is the
PROM's name for the non-volatile record area its variables live in; its layout below is what these routines read, not a datasheet.

Slice 1 ends at the first console line. The stock run goes on for 3,321,762 more instructions, prints `WARNING: Bad/Uninitialized Flash Persistant Data Storage Header` and
`         Re-Initializing PDS`, and runs 222 functions in all, 29 of them new (5,748 bytes, 28 to 648 bytes each). They are the flash data store walkers, the console-variable table
routines, the variable block, the print helpers and the string leaves the first slice did not need. The 26 that make calls or keep frames are SGI's instruction sequences in assembly (the
stack stores and delay-slot work are in the compared trace); the three string leaves that fit are Rust.

The data store: a header (`FPDS`, a CRC-16 over 24 bytes) at the base word's value plus `0xf0000` in uncached xkphys, then records from byte 24, each a halfword with a type
flag in its high byte and its text length in halfwords in its low byte, a halfword that is `0xffff` once erased, and the text (`name=value`); a header halfword of `0xffff` ends the list.
The variable block: a 2 KiB structure of 8-byte text pointers from offset 0 (null-ended), text from offset 512, the next free text address at +1792 and the record count at +1800.

| Address | Behaviour | Grade |
|---|---|---|
| 0x4a21c | `(name, value, mode)`: looks `name` up in the console-variable table in flash (24-byte records, count at +168, names compared with `fn_8dfd0`). A name that is not in it goes to `fn_6b610`; a record with flag bit 0 set gives result 2, one with bit 1 set has its target word cleared, and under mode 1 a `*` value for a record with bit 2 set calls `fn_6b808(1)`. The value is stored in the variable block (`fn_80a40`, or `fn_80a98` to remove it). | established; observed |
| 0x62394 | `(skip)`: reads the store's base word, checks the header magic and its CRC-16 (`fn_88100` over 24 bytes), warns with the text `WARNING: Bad/Uninitialized Flash Persistant Data Storage Header` and `Re-Initializing PDS` when the header is wrong, scans the record list for its end, caches that at +2128 and returns it. | established; observed |
| 0x62508 | Calls `fn_62394(0)` when the cached end of the store is still null. | established; observed |
| 0x62778 | `(prev, mask)`: the first record after `prev` (the first record for null) whose type word has a bit in `mask` and is not erased; a pointer outside the store is reported (`Flash: Ptr 0x%x out of PDS bounds 0x%x`). | established; observed |
| 0x62ca0 | `(prev, name)`: the next environment record whose text begins `name=`: `fn_62778` with type 0x100, `fn_8e080` to compare the name's length and a check for the `=`. | established; observed |
| 0x62dd8 | `(callback, arg)`: for each environment record calls `callback(name, value, arg)` with the text copied and split at its `=`; stops at the first non-zero result and returns it; a record with no `=` in 128 bytes is reported (`Bad PDS env entry at 0x%x`). | established; observed |
| 0x62f54 | `(name, value)`: builds `name=value` with `fn_8be88` (127 bytes at most; longer is reported with `string too long (%d), > %d` and result 7), finds the record (`fn_62ca0`), compares the values (`fn_8f8e8`), erases an old record (`fn_62908`) and appends the new text (`fn_62b24`); a null or empty value only removes. Result 8 when the append fails. | established; observed |
| 0x6b610, 0x6b728, 0x6b744, 0x80a98, 0x86018, 0x8cdd0 | Wrappers of 7 instructions: the frame, one call and the return, to `fn_6be94`, `fn_62dd8`, `fn_62f54`, `fn_80ab4` (third argument 0), `fn_4a21c` (third argument 1) and `fn_8cd24`. | established; observed |
| 0x6b7dc | Calls `fn_6b45c(2, 1, &7)` with the byte 7 stored on its frame. | established; observed |
| 0x6be94 | `(name, value)`: finds the variable's 48-byte record (table at `0x9fcd_4de8`, names compared with `fn_8dfd0`, ending where a record's word at +44 is 0) and applies the value by the record's kind word at +40. Kinds 20, 11, 103, 555 and 0xb210 have their own handling (folding the value's first byte through the character table; comparing it with the text of `fn_5e4f8` and reporting `Invalid baud rate, setting dbaud to %s`, else adding it with `fn_80db8`; a further call to `fn_581c4`; `fn_6b744`; `fn_6c1ec`); the others are stored by `fn_6b45c`. | established; observed |
| 0x6c11c | `(bytes)`: formats six bytes as `xx:xx:xx:xx:xx:xx` into the buffer at `0xa800_0000_20f3_c058 + 8`, one `fn_8be88` call each, and returns it. | established; observed |
| 0x6d774 | `(buffer, result, length)`: reads the part's Ethernet address with `fn_6d498`, two tries; a null result pointer is reported (`nic_get_eaddr: bypassing gpcr_s enable in ioc3`), else `*result` is set to `0x200000`; a failure after both tries is reported with the error code. | established; observed |
| 0x80a40 | `(name, value, block)`: removes the record `name` from the block (`fn_80ab4`, keeping the spelling it stored) and adds `name=value` (`fn_80db8`). | established; observed |
| 0x80ab4 | `(name, block, copy)`: finds the record whose text begins `name=` (`fn_8e080`), shifts the pointer table down over it and decrements the count; the stored name goes to `copy` when given and shorter than 79 bytes (`fn_9051c`). | established; observed |
| 0x80db8 | `(name, value, block)`: appends `name=value` to the block when the count is under 63 and the text fits (`fn_810c4` makes room once), else reports it and returns -1; 0 on success. | established; observed |
| 0x8bde0 | `(c)`: stores `c` at this processor's record buffer pointer (+32 of its 128-byte record, found through the table at `0x20f00028` and `fn_5818c` when the multiprocessor flag at `0x20f318f8` is set) and advances the pointer. | established; observed |
| 0x8be88 | `(buffer, format, ...)`: saves the argument registers, sets this processor's buffer pointer, formats through `fn_8c318` with `fn_8bde0` as the sink, ends the text with a NUL and returns its length (`fn_8f98c`). | established; observed |
| 0x8cd24 | `(buffer, value, base)`: writes `value` as text in `base` (digits from a table in flash; a negative base is signed and puts `-` first for a negative value), most significant digit first, and a NUL. A zero base traps. | established; observed |
| 0x8cdec | `(sink, text, width, max, pad)`: sends at most `max` bytes of `text` (a built-in text for null) through `sink`, padded with `pad` to `width` on the left, or on the right for a negative width. | established; observed |
| 0x8df90 | `(c)`: `c` mapped through the character table in flash when its flag bit 0 is set (the folded byte is 257 bytes on), else `c`. Rust. | established; observed |
| 0x8dfd0 | `(a, b)`: compares two strings byte by byte through `fn_8df90`; the difference of the first unequal pair, else 0. | established; observed |
| 0x8e080 | `(a, b, n)`: the same, limited to `n` bytes; 0 once `n` is used up. | established; observed |
| 0x8f8e8 | `(a, b)`: the difference of the first unequal bytes of two strings, else 0. Rust. | established; observed |
| 0x8f948 | `(dst, src)`: copies the string and its NUL and returns `dst`. Rust. | established; observed |

The harness (`tools/ip27prom-diff/scenarios_ip30.py`, group `j`) runs seeded scenarios as group `i` does. Their inputs are set in `init`: strings, a variable block, a data store with
a header and records, the print helpers' per-processor records. The leaf callees (`fn_8f98c`, `fn_8e080`, `fn_8df90`, `fn_8f948`, `fn_8f888`, `fn_8f8e8`, `fn_8dfd0`) run for real where
the semantics matter, and each callee's logged calls carry only the argument registers it takes, because a real callee leaves other registers different from SGI's. The 26 assembly functions
are byte-identical to SGI's, so their scenarios show that the paths run, not that anything differs; the three Rust leaves are the ones the scenarios compare.
