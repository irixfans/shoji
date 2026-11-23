# O2 PROM `firmware` segment (4.18): memory, parameter block, panic and shared helpers

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-*.md (commit 41f1dda3).

Trace and emulator results are model behaviour, not hardware.

What eight small modules of the firmware segment do, in order, in our words. Written from the shipped
4.18 segment at its run-time addresses (load `0x81000000`), from request traces of it on QEMU's `o2`
(R10000 offering, console=d, AutoLoad=No) and from running the stock routines under an emulator on
recorded inputs. Grades: **established** = read in the instructions and seen in the trace or the
emulator run; **observed** = seen in the trace or emulator only; **inferred** = what a value means.
SGI's own names (`GetMemoryDescriptor`, `SizeMEM`-style routine names, assert text) are used where
a string or the ARCS vector gives one; the other names are ours. 4.8 was not read for this spec
except that the chips notes record its size routine as identical (at `0x81003b4c`).

The modules, with their stock ranges: memory-sizing `0x81003ce4`-`0x81003f04`; memory-descriptors
`0x81016410`-`0x81016950`; mem-clear-mte `0x81007010`-`0x810074e8`; spb-vectors `0x810174d0`-
`0x810175b8`; assert-panic `0x81003f04`-`0x81003fa4` and `0x8104101c`-`0x81041028`; panic-libsc-misc
`0x8103a678`-`0x8103a7f0` and `0x8103aa38`-`0x8103aa78`; crash-hooks `0x81002a60`-`0x81002b30` and
`0x8103a628`-`0x8103a678`; hw-primitives (five ranges, below).

## Memory size (memory-sizing)

**Total memory** (`0x81003cec`, established). Reads the eight CRIME bank-control doublewords at
`0x14000208`, `0x14000210` ... `0x14000240` (KSEG1 `0xb4000208` ...), one 64-bit load each, bank 0 first,
in address order, always all eight. The total starts at 128 MB when bit 8 of bank 0 is set, else 32 MB.
Each later bank whose whole 64-bit value differs from bank 0's adds 128 MB if its own bit 8 is set,
else 32 MB; a bank that reads exactly like bank 0 adds nothing (inferred: an absent bank reads back
as bank 0). The result is a 32-bit byte count (at most 1 GB). **Observed:** the model's registers read
`0x100, 0x104 ... 0x11c`, so the total is `0x40000000`. The stock routine and the host model agree on
register sets (the capture's, all-equal, all-zero, bank 0 alone, and random mixtures including
values with bits above bit 8). Callers: the init chain (`init_chain` at `0x810004cc`), the first-free
descriptor builder, and the configuration tree's memory component (`memory_component_key`).

**First free base** (`0x81003ce4`): returns 0 (the byte address of the first FreeMemory range's base,
before the 8 KB offset below).

**Initial FreeMemory** (`0x81003e4c`, established; called once, from `init_memory_descriptors`).
`size = memory size`; `limited = min_signed(size, 0x10000000)` (the helper at `0x81045484`, a signed
minimum); `pages = ((limited + 0xfff) >> 12) - 2`. Then `add_free_descriptor(first_free_base + 0x2000,
pages, FreeMemory)`, then `add_free_descriptor(0, 2, FreeMemory)`. So pages 0 and 1 and pages 2 up to
the first 256 MB are FreeMemory; memory above 256 MB is not listed. For the observed 1 GB machine the
list after this is `{FreeMemory, 0, 2}` then `{FreeMemory, 2, 0xfffe}`.

**Firmware descriptors** (`0x81003ebc`, established; called once from the init chain after the memory
clear). `split_descriptor_type(0x1000000, 0x100, FirmwarePermanent)`, then
`split_descriptor_type(0x1100000, 0x300, FirmwareTemporary)`, then
`split_descriptor_type(0xd50000, 0x2b0, FirmwareTemporary)`. With the 1 GB machine the list becomes
(type, base page, pages): ExceptionBlock 0/1; SystemParameterBlock 1/1; FreeMemory 2/0xd4e;
FirmwareTemporary 0xd50/0x2b0; FirmwarePermanent 0x1000/0x100; FirmwareTemporary 0x1100/0x300;
FreeMemory 0x1400/0xec00 (seen in the emulator run of the stock routines).

## Memory descriptor list (memory-descriptors)

**Node** (established), 20 bytes from the firmware heap (`malloc`, size 20): `+0` type, `+4` base page,
`+8` page count, `+12` magic `0x4b45565e`, `+16` next node address (0 ends the list). The first three
words are the ARCS `MEMORYDESCRIPTOR` loaded programs see; the magic and next pointer are private.
Types: 0 ExceptionBlock, 1 SystemParameterBlock, 2 FreeContiguous, 3 FreeMemory, 4 BadMemory,
5 LoadedProgram, 6 FirmwareTemporary, 7 FirmwarePermanent (the type names start at `0x81052ddc`; `0x81052da4` is the descriptor-dump format string).
The list head is the word at `0x81061770`, in the firmware's zero-initialised data; the list is sorted
by base page. Addresses and sizes in arguments are bytes; the node holds pages.

**GetMemoryDescriptor** (`0x81016410`, ARCS vector entry 18, established, not run in the stock boot).
With argument 0 returns the head. Otherwise reads the word at argument+12; if it is the magic returns
the word at argument+16, else returns 0.

**add_free_descriptor(addr, pages, type)** (`0x810167a8`, established; every list insertion goes
through it). Returns 0 and does nothing when `pages` is 0. `page = (addr + 4095) >> 12`. Cases:
head empty: allocate a node, make it the head, next 0. `page` below the head's base: allocate a node,
next = old head, make it the head. Otherwise walk from the head with `cur` and `next = cur.next`: stop
when `next` is 0 (append) or when `cur.base < page < next.base` (insert between); the walk advances
when either test fails, including when `cur.base >= page`, so a node with a base equal to an existing
one goes after it. Then allocate the node, set `cur.next = node` before checking the allocation, and
return 0 if it failed (so a failed allocation past the head leaves `cur.next` 0 and the rest of the
list unreachable: **established** quirk, exercised by the emulator replay); else `node.next = next`.
Finally the node gets magic, base `page`, type, count `pages`, and the node is returned. A failed
allocation at the head or empty-list cases changes nothing.

**split_descriptor_type(addr, pages, type)** (`0x81016568`, established; used for the ExceptionBlock,
SystemParameterBlock and the firmware ranges and by the loader). Finds the node with
`base*4096 <= addr < (base+count)*4096` (unsigned compares on 32-bit values). When none: prints
`0x%x does not fall within a valid memory descriptor` with `addr` (text at `0x8104c6f0`, through
`printf_console`) and returns 0. When `addr` is exactly the node's base: `add_free_descriptor(addr +
pages*4096, count - pages, old type)`, then the node becomes `count = pages`, `type = type`; returns
the node. Otherwise: `lead = ((addr - base*4096) + 4095) >> 12`; `add_free_descriptor(addr + pages*4096,
count - pages - lead, old type)`, then `add_free_descriptor(addr, pages, type)`; the original node's
count becomes `((addr - base*4096) + 4095) >> 12`; returns the node the second call made. It does not
check that the range fits inside the node: a range running past the end gives a negative-wrapped
count for the tail (**established**, unchecked). A zero `pages` after the split adds no node.

**free_descriptor_range(page, pages)** (`0x81016684`, established; callers are the loader at
`0x81015cf4`, `0x81015d4c` and `0x81015dbc`, none run). Finds the node holding `page*4096` as above;
none: prints the same text with `page*4096` and returns 1. Found: sets its type to FreeMemory (the
second argument is never read). Then walks the whole list from the head: where a FreeMemory node is
followed by a FreeMemory node it adds the follower's count into it, unlinks the follower
(`cur.next = next.next`) and frees it, repeating while the next node is also FreeMemory; contiguity is
**not** checked. Returns 0.

**init_memory_descriptors** (`0x81016448`, established). Reads the first-start word at `0x81054260`.
Non-zero (the stock boot): sets the head to 0 (before the call below), calls the initial FreeMemory
builder, then `split_descriptor_type(0x1000, 1, SystemParameterBlock)` and
`split_descriptor_type(0, 1, ExceptionBlock)`. Zero (a restart that kept RAM; **not run**): walks the
list the ARCS vector already holds (vector entry 18 called through the pointer in the SPB at
`0xa0001020`, entry `+0x48`, starting with 0) to count descriptors, allocates `count*20` bytes at once,
makes it the head and copies each descriptor's type, base and count into consecutive 20-byte nodes
with magic and next = this node + 20, the last next = 0. Called once from `init_firmware_services`
(`0x81016a10`).

Verification: the Rust list code runs against a recording heap; a fixture of 80 random operations
(splits, inserts, frees, with allocation failures armed on a fifth of them) recorded from the stock
routines under an emulator with a bump heap at `0x81400000` is replayed and every return value,
freed node, printed address and complete node list (addresses included) matches.

## Memory clear with the transfer engine (mem-clear-mte)

**clear_memory_mte(start, length)** (`0x81007010`, established; one call, `init_chain` at `0x810004dc`,
with `start = 0x41400000` and `length = memory size - 0x1400000`; observed length `0x3ec00000`).
Does nothing when `crime_revision` is 0 (the CRIME ID read is the only request), or when `length` is 0.
Otherwise loops, for each window: `want = length` when `length < 0x20001`, else `0x20000`;
`mte_window_split(start, want)` returns the bytes mapped; `chunk = min(want, mapped)` as signed
words; `mte_wait_fifo_room(5)`; then 32-bit stores to the engine: `+0x3030` start, `+0x3038`
`start + chunk - 1`, `+0x3018` 0 (mode), `+0x3008` `0xffffffff` (fill, all ones), `+0x3800` `0x11`
(command); then `mte_empty_stub` (one 32-bit read of `+0x4000`); `length -= chunk`, `start += chunk`.
Engine base `0xb5000000` (physical `0x15000000`), held by SGI in a data word. **Established and
observed** (trace: the last window ends at `0x7fffffff`). The request order in a window is: window-split status read, the
page-table writes, the five-slot status read, the five register writes, the stub's status read.

**mte_window_split(addr, len, 0x700, out)** (`0x810072b0`, established). `end = addr + len - 1`;
`first = addr >> 12`; `last = end >> 12`; `*out = 0`. If `first` is odd: `first -= 1` and
`*out = 0xfffff000` (minus 4 KB). If `end - (first << 12) >= 0x20000`: `last = ((first<<12) + 0x1ffff) >> 12`.
Then `mte_wait_fifo_room((last - first) >> 1)`. Then for `first` stepping by 2 while `first <= last`:
slot `(first & 0x1f) >> 1`; one 64-bit store at the engine's page table, `+0x1000 + 0x700 + slot*8`,
of the value `0xffffffff` in the upper word and `0x80000000 | (first + 1)` in the lower (the odd page
of the pair); `*out += 0x2000`. Returns the mask of slots written (SGI's caller ORs it into a local it
never reads again). **Established**; the stores go through `write64_join` (below).

**mte_wait_fifo_room(n)** (`0x81007418`, established). Reads the 32-bit status at `+0x4000`; free slots
`= 64 - ((status >> 18) & 0x7f)` (32-bit wrap; a larger count gives a huge unsigned value that
passes); while `free < n` (unsigned) calls `delay_us(1)` and reads the status again.

**mte_empty_stub** (`0x81007220`; the module map's name is wrong). It reads the status once and
returns: the condition that would make it wait is `(status == 0) << 6 >= 0` and cannot be false. The
polling loop after it (`0x81007268`..) is dead. **Established**.

**mte_pending_bytes** (`0x810071b0`, not run, no caller found): if `mte_not_busy_stub` is non-zero
(never: it returns 0) returns `0xffffff`; else reads the status; bit 25 set: 0; else `((status >> 18) & 0x7f)*256 + 768`.

Other stubs in the range: `mte_not_busy_stub` (`0x810074e0`) returns 0 and ignores its argument;
`0x810074d0`..`0x810074dc` are two return stubs, unreferenced.

Verification: twelve (start, length, status script, CRIME ID) cases recorded from the stock routine
under an emulator with a logging bus (odd start pages, lengths of 1 byte, 0x2fff, 0x20001, 0x100000,
0x60000, a status script that forces delays, CRIME revision 0) are replayed; the request sequence
(ID read, status reads, page entries with slot/high/low words, register writes, delay starts)
matches in order. The first two windows also match the stock trace's records.

## System parameter block and vectors (spb-vectors)

**Where** (established). SPB at `0xa0001000` (physical `0x1000`, written uncached); firmware vector
at `0xa0001800` (35 words); private vector at `0xa0001c00` (13 words).

**copy_arcs_vector_tables** (`0x81017514`, established). Only when the first-start word at `0x81054260`
is non-zero. In order: copy 140 bytes (35 words) from the firmware vector source table (`0x81058840`) to
`0xa0001800`; copy 52 bytes (13 words) from the private vector source (`0x810588cc`) to `0xa0001c00`
(both ascending, as `memmove`); call `build_spb`; then store the six words below.

**build_spb** (`0x810174d8`, established), in this store order, all to the uncached SPB:

| offset | width | value | meaning |
|---|---|---|---|
| +0x00 | 32 | `0x53435241` (bytes `S C R A`) | signature |
| +0x04 | 32 | `0x48` | length |
| +0x08 | 16 | 1 | version |
| +0x0a | 16 | 10 | revision |
| +0x0c | 32 | 0 | restart block |
| +0x10 | 32 | 0 | debug block |
| +0x2c | 32 | 0 | adapter count |

and from `copy_arcs_vector_tables`, after it: `+0x14` general-exception handler (stock: `0x810175c0`),
`+0x18` TLB-miss handler (stock: `0x810176b8`), `+0x1c` firmware vector length `0x8c`, `+0x20` firmware
vector `0xa0001800`, `+0x24` private vector length `0x34`, `+0x28` private vector `0xa0001c00`.
Bytes `+0x30`..`+0x47` (the length says `0x48`) are not written here. The handler words at `+0x14` and
`+0x18` were written earlier by the trap-vector set-up (the stubs at the bottom of RAM jump through
them); this routine writes them again, and a loaded program may overwrite them to take exceptions.

**Firmware vector** (ARC order; target in the stock 4.18 firmware; **inferred** roles from the ARC
order, established as targets): 0 Load `0x81014858`, 1 Invoke `0x8101499c`, 2 Execute `0x81014c6c`,
3 Halt `0x810005a4`, 4 PowerDown `0x810005d0`, 5 Restart `0x810005fc`, 6 Reboot `0x81000628`,
7 EnterInteractiveMode `0x81000578` (3 to 7 are overwritten with flash routines by the vector patcher
after the init chain), 8 and 19 zero, 9 GetPeer `0x8100bfb8`, 10 GetChild `0x8100bfc0`, 11 GetParent
`0x8100bfdc`, 12 GetConfigurationData `0x8100bfe4`, 13 AddChild `0x8100c030`, 14 DeleteComponent
`0x8100c2a4`, 15 GetComponent `0x8100fb40`, 16 SaveConfiguration `0x8100c3a0`, 17 GetSystemId
`0x8100f3c4`, 18 GetMemoryDescriptor `0x81016410`, 20 GetTime `0x8100f2fc`, 21 GetRelativeTime
`0x81003360`, 22 GetDirectoryEntry `0x8100f23c`, 23 Open `0x8100e900`, 24 Close `0x8100f0b8`, 25 Read
`0x8100ecc0`, 26 GetReadStatus `0x8100f3d0`, 27 Write `0x8100ef64`, 28 Seek `0x8100f180`, 29 Mount
`0x8100f490`, 30 GetEnvironmentVariable `0x8100f550`, 31 SetEnvironmentVariable `0x8100f530`,
32 GetFileInformation `0x8100f570`, 33 SetFileInformation `0x8100f614`, 34 FlushAllCaches `0x81004d18`.

**Private vector** (13 entries, stock targets): 0 device control `0x81016ebc`, 1 `0x8100b0ec`,
2 `0x81014928`, 3 `0x81014c48`, 4 `0x81014db8`, 5 register device name `0x8100ff1c`, 6 unregister
device name `0x8100ffbc`, 7 signal handler set `0x8100e2a0`, 8 `0x81032c28`, 9 adapter count stub
`0x810174d0` (returns 3), 10 CPU number `0x8103a678` (returns 0), 11 `0x810181d0`, 12 CPU clock rate
`0x81017e1c`. The SPB's adapter count is 0 while the private vector's adapter query answers 3;
the roles of 1, 2 to 4, 8 and 11 are **unknown** from firmware.

Our tables hold our functions in the same order. Entries whose stock targets are in parts of the
firmware that are not rebuilt (Load, Invoke, Execute, private 1 to 4 and 8) point at functions that
stop the machine with the name of the entry. The RAM at `0x1800`..`0x1c34` therefore differs from
stock in every word (code addresses).

## Assertion and panic (assert-panic, panic-libsc-misc)

**assert_fail(expr, file, line)** (`0x81003f5c`, established, not run). `sprintf` into a 128-byte
stack buffer with `assertion failure (%s) in file %s at line %d\n` (text at `0x810499a8`) and the
three arguments, then `panic(buffer)` with no further arguments (the text is the format).

**print_four_words(a, b, c, d)** (`0x81003f04`, established, not run, no caller): `sprintf` into an
80-byte buffer with `%08x %08x %08x %08x\n` (`0x81049990`), then `puts_raw_console` of it.

**abort_trap** (`0x8104101c`, established, not run): a `break` with code 1 (word `0x0000004d`) and
return. Called by `console_rx_handler` and `panic_notice`.

**panic(fmt, a1, a2, a3)** (`0x8103a76c`, established, not run in the stock boot). Reads the count word
at `0x81072114` and stores count+1. Count was 0 (first panic): `puts_raw_console("\r\nPANIC: ")`
(`0x81052afc`); `printf_console_buffered(fmt, pointer to a1)` (the three argument words are saved
contiguously on its frame); `putchar_console('\n')`; `panic_notice`; return. Count 1 (a panic during
the notice): `puts_raw_console("\r\nDOUBLE PANIC\n")` (`0x81052aec`) then spins for ever. Count 2 or
more: spins for ever without printing.

**panic_notice** (`0x8103a6e0`, established, not run). When the SPB word at `0xa0001010` (debug
block) is non-zero, calls `abort_trap`. Prints `\n[Press reset or ENTER to restart.]` (`0x81052ac8`)
through `printf_console`; reads characters with `getchar_console` until one is line feed or carriage
return; stores 0 in the panic count word; calls the EnterInteractiveMode stub (vector 7's stock target);
returns. (A string `quiet` at `0x81052ac0` is passed in an argument register to the trap and never
used; the module map's "quiet-aware" is not borne out.)

**Small ones.** `current_cpu_number` (`0x8103a678`, run, private vector 10) returns 0; four return-0
stubs follow it (`0x8103a680`..`0x8103a6a0`, unreferenced). `close_all_then_return` (`0x8103a6a0`, not
run, no caller found) calls the ARCS Close for descriptors 0 to 19 (the map says 0 and 1; the code
loops to 20). `print_file_offset(fd)` (`0x8103aa38`, not run, no caller found): zeroes two words,
`Seek(fd, &words, 1)`, prints `offset=0x%x 0x%x\n` (`0x81052b08`) with the two words in memory order.

## Crash hooks (crash-hooks)

All but two return at once. `0x81002a60` returns 0 (run once, early); `0x81002ab0` returns 0;
`0x81002af0` returns nothing; `0x81002b00` (before the init chain) and `0x81002b18` (after it) are
empty and run once each on a start. `0x81002a68` and `0x8103a628` print `CRASH calling cpu_savecfg\n`
(`0x81049690` and `0x81052aa0`) with `puts_raw_console` then spin on a branch to themselves; `0x81002ab8`
prints `CRASH calling ecc_error_decode\n` (`0x810496ac`) and spins. The code after each spin
(epilogue, nops) is unreachable; `0x8103a670` is an unreferenced return-0 stub. Callers of the
printing hooks: the configuration tree's SaveConfiguration, the exception-report code. **Established**
from the code; the printing hooks are not run.

## Shared hardware helpers (hw-primitives)

- `read64_split(addr)` (`0x81004d70`): one 64-bit load; returns it with the high word first (a
  64-bit return). Run by the RTC and ISA code.
- `write64_join(hi, lo, addr)` (`0x81004d84`): one 64-bit store of `hi << 32 | lo`. Used for the
  transfer engine's page table and the UART/RTC code. A second copy of this and of `crime_revision` sits at
  `0x81006280` and is unreferenced.
- `crime_revision()` (`0x81004d9c`): one 64-bit load of the CRIME ID register (`0xb4000000`), low nibble.
- `io_sync_stub` (`0x81004dac`): three 64-bit loads into register zero, in order: CRIME control
  (`0xb4000008`), the memory-control register (`0xb4000200`), the MACE ISA miscellaneous word
  (`0xbf310008`). The same reads as `start::sync_bus`; called after RTC and ISA accesses.
- `set_leds(clear)` (`0x81004e98`): 64-bit read of `0xbf310008`, OR `0x30`, AND NOT `clear & 0x30`,
  64-bit store. Same as `start::lamps`. **Observed in the code and an emulator run:** SGI's returns
  without undoing its 64-byte frame (the `addiu` that would restore it follows the `jr`, outside the delay
  slot), so each call leaves the stack 64 bytes lower; ours does not.
- `toggle_leds_delay` (`0x81004e6c`, not run): read `0xbf310008`, XOR `0x30`, store, then count a
  64-bit register down from `0x0008000000000000` (2^51; a typo for a short count, as it is meant as a
  delay) while it is positive; a call does not return in practice.
- `blink_error_forever_a` / `_b` (`0x81004e34`, `0x81004e50`, not run in the stock boot; callers are
  `cpu_harreset` and `cpu_softreset` and `gbe_no_reset_war_probe`): 64-bit store of `0x400` / `0x800`
  to the CRIME control register (`0xb4000008`), then `toggle_leds_delay`, for ever.
- `delay_us(n)` (`0x81006240`, established, run many thousand times): 64-bit store of 0 to the CRIME timer
  (`0xb4000038`); target = `n * 66` as a signed 32-bit product; then 64-bit loads of the timer until
  `target - low word (signed) <= 0`. `delay_us_second_copy` (`0x81006fd0`) is the same code at another
  address, used by the one-wire and Ethernet code.
- `delay_ms(ms)` (`0x81017de0`, not run): `delay_us(ms * 10000)` (the multiply is shifts and adds;
  it is 10 ms to the millisecond, as the code stands; **established**).

## Not rebuilt and not run

Not rebuilt: `0x81002a84`-`0x81002aac` and `0x81002ac8`-`0x81002af0` tails, the stub groups at
`0x8103a670`, `0x8103a680`, `0x810074d0`, the second copies at `0x81006280`. Rebuilt but not run in the
stock boot: GetMemoryDescriptor, `free_descriptor_range`, the restart half of
`init_memory_descriptors`, `mte_pending_bytes`, `mte_not_busy_stub`, `print_four_words`,
`assert_fail`, `abort_trap`, `panic`, `panic_notice`, `close_all_then_return`, `print_file_offset`, the
three CRASH printers, the blink loops, `toggle_leds_delay`, `delay_ms`. The restart half is checked by
a host test on a mock list; the others by reading.

## What would settle the open points

The role of private vector entries 1, 2 to 4, 8 and 11 and the meaning of SPB length `0x48` need a
program that reads them (an installer or kernel image run on the model). Whether SGI's `set_leds`
frame leak matters to callers is not seen: the stack there is not compared.
