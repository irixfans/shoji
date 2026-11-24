# IP27 CPU PROM 6.156, work package d: node flash access, the environment log, the widget ID probe and console output

Reviewed against the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock run's request trace on QEMU's `origin200`. Trace and emulator results are model behaviour, not hardware.

The functions in the ranges `0x0a630`-`0x0adcc`, `0x12820`-`0x12c94`, `0x157fc`-`0x16728`, `0x1bc5c`-`0x1be24`, `0x2ac3c`-`0x2ad8c`, `0x326e8`-`0x328ac` and `0x4cf50`-`0x4cfa8` that the stock boot runs, in our words, from the disassembly of the shipped payload (flash offsets, the PROM runs them at `0xc00000001fc00000` plus the offset) and from the stock request trace. Grades: **established** = read in the instructions and seen in the trace (or in a published description); **observed** = in the trace only; **inferred** = what a value means; **unknown**. The record layout of the log and its sector use agree with the PROM environment page in the chips repository (`platforms/ip27/prom-environment.md`); the page's source is not ours to cite here.

## Where it sits in the boot (observed)

First-run record numbers in the stock trace: the log is opened eight times, first at 249060 (`fn_1bc5c`), then at about 1.45 million (five times), 2.75 million and 2.94 million. Each open resets the flash (a doubleword write of `0xf0` to the node's boot window at offset 0, eight in all), reads the two sector headers (80 doubleword reads in all) and looks for the first entry. The widget ID probe runs once, at 2487862, reading the 32-bit word at `+4` of widget 0 on node 0. The console UART writer first runs at 2941965, after the last log open, and sends 63 characters (63 line-status reads and 63 transmit writes, no timeouts). The string copy first runs at 1451294.

## The flash context (established)

A 0x8c-byte structure of big-endian words that every function below takes as its first argument. It lives in the caller's data or stack; `fn_1bc5c` builds a blank one on its own stack.

| Offset | Size | Meaning |
|---|---|---|
| `+0x00` | 8 | base address of the chip as the Hub's boot window shows it (`0x9000000010000000` for the local node; a remote node adds its node number in bits 32 and up) |
| `+0x08` | 4 | access kind: 0 or 3 the chip sits on the doubleword bus, one byte per doubleword slot on writes, packed bytes on reads; 1 and 2 halfword and byte buses |
| `+0x58` | 4 | "scrambled" flag, set when the chip's data and address lines are wired in reverse (see below) |
| `+0x68` | 4 | first flash sector of the log, 14 on this machine (`0xe0000`) |
| `+0x6c` | 4 | a time stamp stored by the opener (the Hub-clock-derived value `fn_5aa80` returns) |
| `+0x70` | 4 | cleared by the opener |
| `+0x74`, `+0x78` | 4, 4 | start and end of the first sector's entry area: sector base + `0x100`, sector base + `0x10000` |
| `+0x7c`, `+0x80` | 4, 4 | the same for the second sector: base + `0x10100`, base + `0x20000` |
| `+0x84` | 4 | read cursor, a flash offset |
| `+0x88` | 4 | the four-byte entry header last read at the cursor |

The first 0x68 bytes are what a caller hands to the opener as a template. The four bounds are derived from `+0x68` by a small routine (`fn_0a6a4`), which stores them in the order `+0x80`, `+0x7c`, `+0x78`, `+0x74` and returns the value stored at `+0x78`.

## Chip access

**Reading** (`fn_2ac3c`, flash offset, destination, length): returns 0 whatever happens (every path ends with a zero result), so the "read error" paths of its callers cannot run (established, read in all paths). Length 0 does nothing. Kinds 0 and 3 read the aligned doublewords that cover the range, as many as needed, one doubleword load each, and store the bytes most-significant first, one store of one byte per byte; the next doubleword is loaded only when bytes remain. Kind 1 reads one halfword per byte at twice the offset and keeps its low byte. Kind 2 reads one byte per byte. Any other kind does nothing. A range whose end is not above its start (signed) reads nothing. Established; the trace shows only kind 0.

**Writing** (`fn_0a6dc`, index, value; no result): kind 0 stores a doubleword at the base plus eight times the index. With the scrambled flag set it first transforms the request: the index keeps bits 0-3 and 16-31 and has bits 4 to 15 mirrored (bit 4 swaps with bit 15, 5 with 14, and so on), and the value is the low byte with its eight bits reversed; the store is then a doubleword at base + eight times the new index. Kind 3 stores a doubleword at the same place holding the low halfword of the value, sign-extended. Kinds 1 and 2 store a halfword at base + twice the index. Any other kind does nothing. Established; the trace shows seven plain writes of `0xf0` and one scrambled write (see "Stale stack" below). The mirrored index and reversed value are an arrangement of data and address lines for a chip wired the other way round; **inferred**, no other reader is known.

**Reset** (`fn_0adac`): one write of `0xf0` at index 0, the AMD-style read-array command.

## The log

Two 64 KiB sectors, 14 and 15, each with a 16-byte-aligned header at `+0x10` (magic `0x504c4f47`, version, a sequence number at `+0x18`) and entries from `+0x100`. Entry header, four bytes: bit 31 valid (0 means cancelled), bits 30-29 type (0 variable, 1 list, 2 log, 3 end), bits 27-24 key length, bits 22-16 value length; an entry is `2 + key + value` bytes rounded up to a multiple of four after adding 3 (that is, `(key + value + 5)` rounded down to a multiple of four). Established (see the page named above); the arithmetic is read from the entry walker.

**Open** (`fn_0acdc`, context, template, sector, stamp): copies 0x68 bytes of template into the context, clears `+0x70`, stores the sector and stamp, derives the four bounds, then reads 28 bytes at the start of each of the two sectors (flash offsets `sector << 16` and `(sector + 1) << 16`) into two 32-byte stack buffers, through the reader above. The first sector is current when its header magic is present. When both have the magic, the one with the larger sequence number (compared as unsigned 32-bit words) is current, the second winning only when its number is strictly larger. When the second is chosen, `fn_0a5fc` runs (SGI's bytes; it makes the second sector the active one). When neither has the magic the result is -2. Otherwise the cursor is set to the first sector's entry start and the result is 0.

**Header read** (`fn_12b14`, context): the cursor must lie in `[+0x7c, +0x80)` or `[+0x74, +0x78)`, else -3. It then reads four bytes at the cursor into `+0x88`. The failure path (message, result -1) cannot run because the reader cannot fail.

**Walk** (`fn_12820`, context, kind): finds the next entry of type `kind`, or any live entry for kind 98. Before the first read, a cursor already in the second sector is moved to the first sector's start unless the kind is 2 or 98. Each step reads a header and then: an end entry (type 3) ends the walk when it is the very first entry read and the second sector is not the one being walked (-5); otherwise it ends it with 0 when the kind is 98 or 3, and else, if the walk started in the second sector, wraps once to the first sector's start, and else gives -5. Any other entry that is not the first one read, is live (bit 31) and has the wanted type (or the kind is 98) ends the walk with 0; otherwise the cursor advances by the entry's size. A read error is returned unchanged. Established by reading; all of these branches were also compared against SGI's code on generated contexts.

**Locate** (`fn_1642c`, context, kind): sets the cursor to the second sector's start for kind 2 and the first's otherwise, reads that header, and returns 0 at once when it is live and of the wanted type (or the kind is 98); otherwise it runs the walk.

**Look-up** (`fn_16680`, context, key, buffer, fallback): locate with kind 0, then `fn_16320` (SGI's bytes, finds the key) then `fn_16194` (SGI's bytes, copies the value into the buffer); the first negative result stops the chain. On failure with a non-null buffer it stores a one-byte terminator, or a copy of the string at `fallback` when that is non-null. It returns the failing result. Established; observed once in the stock run.

**Open entry point** (`fn_1bc5c`, context, node, flags): builds the template, resets the chip, optionally probes it, opens the log and optionally rewrites headers. The template is either a copy of the first 13 doublewords of the caller's context (flag 8) or a blank context whose base is the local node's boot window (node negative, or equal to the node number `fn_5ac1c` reads from the Hub's node register at `0x9200000001600000`) or the remote node's (node shifted left 32 plus the remote base). Then in order: reset the chip; with flag bits `0x13` call the chip probe `fn_2ad8c` (SGI's bytes) on the template and give up with its error if negative; take the stamp `fn_5aa80` returns; open the log from the template at sector 14; a result of -2 is an error unless flag 1 is set; with flag bits `0x11`, run `fn_0ab68` (the sector header writer, SGI's bytes) with flag 1 passed on, and return its error. With flag 4 each error prints one line through the console printer, with a text for the failing step; the texts are in the image. Observed: all eight stock calls end with 0.

## The widget ID probe (`fn_157fc`, node, widget, flags)

Reads the 32-bit word at `+4` of the widget's window in the node's I/O space (uncached address `0x9200000000000000` plus node << 32 plus widget << 24) under a bus-error guard: `fn_5aee4` installs a handler and saves the registers (it returns twice, like a set-jump), `fn_5af4c` removes it. Normal path: the word read, sign-extended, is the result. On a bus error: with flag 1 it prints a line naming the widget and the address, then runs `fn_18eb4` (node, widget) and `fn_157d4` (node, which stores `0xffffffff` as a doubleword at `+0x1f8` of the node's register page at `0x9200000001c00000` plus node << 32, **inferred** a clear of an error register) and returns -1. The error path is unobserved. The one stock call reads the ID of widget 0 on node 0.

## Console output and string helpers

**UART write** (`fn_327f8`, character): characters below 256 go out as they are, except newline (10), which sends carriage return (13) first, and the call fails if that fails; 256 and above send the value less 256 and no translation. It gets the UART's register block from `fn_03fec` (the pointer the PROM keeps in a floating-point register), reads the Hub's real-time counter (`fn_5ad4c`, the counter scaled by 8/10), and waits for bit 5 of the line status at `+5` (transmit holding register empty): one status read, then in a loop one counter read and one status read until the bit is set or the counter passes the start plus 10000, which returns -1. The transmit write is one byte at `+0`. Established; observed 63 times, no timeout.

**Write through the console descriptor** (`fn_32740`, argument): calls the function at `+0x20` of the structure `fn_03f98` returns (the console descriptor the PROM keeps in a floating-point register) with the same argument and returns its result.

**Byte store through a cursor** (`fn_32728`, byte, cursor address): stores the byte at the address the cursor holds, advances the cursor by one and returns 0 (the string writer's output hook). **Byte fetch** (`fn_326e8`, not rebuilt: never run before the banner) takes bytes most-significant first from a doubleword stream kept in the global data, reloading a doubleword when its eight bytes are used.

**String copy** (`fn_4cf50`, destination, source): copies bytes up to and including the NUL, loading the aligned 32-bit word that holds each byte and picking the byte out of it, so every byte costs one word load. Returns the destination.

## Quirks and unknowns

- **Stale stack in the blank context (established read, unknown content).** `fn_1bc5c` stores only four fields of its blank context (base, width, two zero words) and then resets the chip through it; the reset reads the scrambled flag at `+0x58`, which nobody has written, and the opener copies all 0x68 bytes of the same unwritten words into the real context. The flag is therefore whatever the stack held at that address. In the stock run the first seven opens see zero and write the plain `0xf0`; the eighth, at record 2941030, sees a non-zero word (the first word of the sector header the seventh open read into a buffer that sits at that address) and writes the scrambled form, `0x0f`. The model's flash accepts both. The rebuild zeroes the blank context, so it writes plain `0xf0` on the eighth open and the request comparison stops there. A run in which the eighth open's word was forced non-zero compares identical for all 264,171 compared requests and the console.
- The reader returns 0 on every path, so none of its callers' error messages can print. The rebuild keeps the callers' error paths, but the compiler removes the ones it can prove dead.
- The probe's error path, the look-up's failure copy, the 8-bit and 16-bit buses, the scrambled write on any open but the eighth, and the end-of-log wrap in the walk never run in the stock boot; they are verified by reading and, for the reader, the log walker, the writer and the string copy, by running SGI's bytes under an instruction emulator against the rebuild's rules on generated inputs.
- `fn_129a4` and `fn_12bc4` (the ranges' other functions) and `fn_326e8`, `fn_0a888`, `fn_0ab68` and the other functions of the ranges never run before the banner and stay SGI's bytes. `functions.txt` splits `fn_12820`, `fn_12b14` and `fn_326e8` where the heuristic joined two functions.

## Unverified paths covered by the differential harness

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_2ac3c` on the halfword bus (kind 1), the byte bus (kind 2), kind 3 and kind 0 with unaligned offsets, a zero length and a negative length (8 scenarios): every device read and every byte stored match. The probe's error path, the look-up's failure copy, the scrambled write on any open but the eighth and the log wrap stay read-only.
