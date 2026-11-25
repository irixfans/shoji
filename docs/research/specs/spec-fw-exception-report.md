# Exception reports and handler tables (4.18 firmware, 0x81018514 to 0x81019154)

Status: the Rust in `windo2/prom/firmware/src/exception_report.rs` matches stock on the recorded cases
(`tests/record/exception_tables.py`, `tests/exception_tables_stock.txt`). Nothing in the boot calls these
routines yet: the trap set-up that would install them is still stock.

## What the module covers

Eight stock routines, a set of three handler tables, and the data the formatted reports read.

| Stock address | Rust item | Role |
|---|---|---|
| 0x81018514 | `install_exception_handler` | put a handler in a table entry |
| 0x8101867c | `remove_exception_handler` | put the default handler back |
| 0x810187b0 | `fill_all_exception_handlers` | point the tables at one handler |
| 0x8101883c | `unexpected_exception` | the default handler every entry starts with |
| 0x810188cc | `report_exception` | report an exception, or a nested one |
| 0x81018d70 | `report_current_exception` | report on the CPU the caller runs on |
| 0x81018d98 | `report_saved_regs` | print the saved registers |
| 0x81018fe0 | `cache_error_decode` | print the cache error register |

## Tables

- **Fault table**: 32 words at 0x81058980. Index is the low byte of the index word, the table is selected by
  the kind byte (see below).
- **Interrupt table**: 8 words at 0x81058a00.
- **Cache-error table**: 3 words at 0x81058a40.
- **Register-dump flag**: one word at 0x81058a58, initially 1. Nonzero makes a report dump the saved registers.
- **Current-exception word**: 0x81061824, cleared at the start of each report.

Every entry starts out as the default handler. The Rust sets the entries in `init_tables()`, which the trap
set-up (`init_exception_tables`) calls.

The per-CPU record is 0x200 bytes at 0x81061838 for the boot CPU (CPU 0 is the only one). The word offsets the
reports use:

| Offset | Field |
|---|---|
| 0x04 | EPC |
| 0x10 | bad virtual address |
| 0x14 | Cause |
| 0x1c | Status |
| 0x20 | exception code (a separate word from Cause's code field) |
| 0x24 | word zeroed by the jump-buffer path |
| 0x34 | report depth (nesting count) |
| 0x38 | first-exception PC |
| 0x48 | frame pointer |
| 0x4c | jump buffer pointer |
| 0x50 | cache error register |
| 0x54 | ErrorEPC |

The frame is 0x100 bytes of saved registers at the frame pointer. Its return address is at 0x7c.

## Install and remove

Both take a 32-bit index. The kind is `index & 0xff00`.

- **install** masks the index to 16 bits first. A handler that is not word aligned is refused: it prints
  `Bad install handler address. Not word aligned` and `Address %x`, and returns 1.
- Kind 0x100 (fault): index 0x100 exactly is refused; otherwise the low byte must be below 32.
- Kind 0x200 (interrupt): the low byte must be below 8.
- Kind 0x400: fill all, with the handler.
- Kind 0x500 (cache error): the low byte must be below 3.
- Any other kind: refused with the fault-tables message.

A refused index prints its own message (for example `Bad install index into IntTbl: %x`) and returns 1.
A stored entry returns 0.

**remove** does the same checks without masking, and stores the default handler instead of a given one. Kind
0x400 fills every table with the default handler.

## Fill all

Prints `FillAll(addr= %x) Routine`, then stores the handler into fault entries 1 to 31, all 8 interrupt
entries and all 3 cache-error entries. **Fault entry 0 is not touched.** Stock's first loop starts one word in.

## Default handler

Run when a table entry is taken as an exception.

1. If the frame pointer is zero, point it at the frame area (see below).
2. If the jump buffer pointer is set, clear it and clear the record word at 0x24, then longjmp to the buffer
   with value 1. This does not return.
3. Otherwise: report the exception (below), reset the exception state, and panic with `Unexpected exception`.

The reset (0x81018320) takes the report's current-exception word and the time-out timer back to idle and clears the
record's jump-buffer and nesting words. It is `sys::reset_exception_state`.

## The vector code and the dispatch (4.18 firmware, 0x810175c0 to 0x81017d2c and 0x8101839c)

The four vector stubs at the bottom of RAM jump to four entries, which share one body (rebuilt in
`exception_vectors.rs`; **established** by reading the instructions, **observed** by running a read and a write
TLB miss on QEMU's `o2` against the stock PROM, see below).

- **Entries**: general (kind 1), user TLB miss (2), extended TLB miss (4) and cache error (5). Each saves the
  interrupted `ra`, the stub's saved `at` and `v0` into the record (offsets 0x3c, 0x08, 0x0c), puts its kind in
  `v0` and falls into the body. The general entry first checks for a `break 1` at the exception address (one word
  on from it in a branch delay slot), and when the parameter block names a debug hook (the word at 0x80001010 and
  the hook word at +4 are both non-zero) jumps to the hook instead.
- **Body**: saves the kind, EPC, Status, BadVAddr, Cause, `sp`, CacheErr and ErrorEPC into the record (a cache
  error also sets Status bit 16). It takes the record's stack word (offset 0x44) as the stack, aligned down to 16
  bytes, and when no exception is already being handled (the nesting word at 0x24 is not 1) sets that word and saves
  the whole context into the frame the record points at: the 31 registers (with `k0` and `k1` marked 0xbad00bad and
  0xbad11bad), HI and LO, the CP0 registers, the floating-point registers and control words when Status.CU1 is set,
  and, outside the R4600, R4700, R5000, RM7000 and RM5200, the watch registers and XContext. On those five parts
  stock stores the two watch words as zero into the **record** at 0x150 and 0x154, not into the frame (kept). It
  then clears the interrupt-enable and exception-level bits of Status and calls the dispatch.
- **Dispatch** (0x8101839c, `decode_exception_cause`): a cause code above 0 calls the fault table's entry for
  it. Code 0 is an interrupt: except in a cache error, each line from 7 down to 0 that is both pending in Cause
  and enabled in Status calls the interrupt table's entry, and the results are or-ed. The default entry never
  returns: it reports and panics.
- **Restore** (0x81017ab8): reloads the context from the frame in the reverse order, clears the nesting word, takes
  EPC from the frame and returns through the `ra` the entry saved (not through `eret`; the stub's `eret` after the
  call is never reached). Not run: nothing the boot does returns from an exception.

The record and the frame sit at SGI's addresses (0x81061838 and 0x81061a38), which the report prints, so the
linker script places them there.

## Report

Called with the CPU number. Clears the current-exception word, reads the frame pointer, and increments the
depth. Then:

- **Nested** (depth was not zero): prints `\r\nNESTED EXCEPTION #` and the depth, then ` at ErrorEPC: ` (code 5)
  or ` at EPC: ` with the value, `; first exception at PC: ` with the first-exception PC, and `\r\n`. Then it
  spins. Nothing else is printed.
- **First**: prints `\nException: %r` (the code, named from the exception-name table), `Status register: %R`.
  - Code 5: stores ErrorEPC as the first-exception PC, prints `Error EPC: %#x`, decodes the cache error register
    (below), then calls the ECC hook, which prints and spins.
  - Any other code: stores EPC as the first-exception PC, prints `Cause register: %R` and
    `Exception PC: 0x%x, Exception RA: 0x%x` (EPC and the frame's return address). Then:
    - Code 2: prints ` exception, bad address: 0x%x` with the bad virtual address.
    - Otherwise the case is picked by Cause bits 2 to 6, scaled by 4 (call it `b`). See the case list.
- The end of a report: an empty hook, a second call that returns 0, the register dump if the flag is nonzero,
  then depth = 0.

### Cases by `b`

`b` is Cause's exception code times 4.

| `b` | Output |
|---|---|
| 0 | `Interrupt exception` |
| 4 | `TLB Modified`, then bad address |
| 8 | `Read TLB miss`, then bad address |
| 12 | `Write TLB miss`, then bad address |
| 16 | `Read address error`, then bad address |
| 20 | `Write address error`, then bad address |
| 24, 28 | `%s Bus error` with `Instruction` (stock's test for `Data` never fires: `b` is 24 or 28 here) |
| 32 | `System call` |
| 36 | `Breakpoint exception at address 0x%x` (bad virtual address) |
| 40 | `Reserved Instruction exception, contents of PC = 0x%x` (the word at EPC) |
| 44 | `Coprocessor Unusable` |
| 48 | `Integer overflow` |
| 52 | `Processor Trap exception at address 0x%x` (bad virtual address) |
| 56 | `Instruction-Fetch Virtual Coherency`, then bad address |
| 60 | `Floating-Point: 0x%x` (FCR31) |
| 92 | `Watchpoint-Reference exception at address 0x%x` (bad virtual address) |
| 100 | nothing |
| 104 | nothing |
| 124 | `Data-Read Virtual Coherency`, then bad address |
| any other | `  ??, showfault, bad \`cause' case:  code %d (0x%x)` |

Codes 16 to 22 and the other unlisted values fall to the last line.

## Register dump

Prints six lines from the frame, each beginning with the record address (stock passes whatever `$5` holds at
that point, and a printf that keeps it leaves the record address; the Rust and the recording pass that):

- `  Saved user regs in hex (&gpda 0x%x, &_regs 0x%x):` (record, frame)
- `  arg: %x %x %x %x`: frame words 0x20, 0x24, 0x28.
- `  tmp: %x %x %x %x %x %x %x %x`: frame words 0x40 to 0x58, in steps of 4.
- `  sve: %x %x %x %x %x %x %x %x`: frame words 0x80 to 0x98, in steps of 4.
- `  t8 %x t9 %x at %x v0 %x v1 %x k1 %x`: frame words 0xc0, 0xc4, 0xc8, 0xcc, 0x08.
- `  gp %x fp %x sp %x ra %x`: frame words 0xe0, 0xe4, 0xf0.

An empty frame pointer is replaced by the frame area first.

## Cache error decode

Prints `CacheErr %R` with the value. Then `--> ECC/Parity ERROR ` always.

- Bit 27 set: `RESULTING FROM EXTERNAL RQST!` and stop.
- Else bit 26 set: `on the SysAD bus` and stop.
- Else: ` during %s reference, %s cache` with the first `%s` `data` (bit 31) or `instr`, and the second `secondary`
  (bit 30) or `primary`.
- Then, from bits 29 and 28: neither, nothing more; bit 29 with bit 28 clear, `%s-field error` with `data`; bit 28
  only, `%s-field error` with `tag`; both, `        data- AND tag-field error`.

## Field tables

`%r` and `%R` print a value by a table of fields (`libc_stdio::format`, `register_fields`). The tables here are
the stock ones, copied field for field: the exception-name table (one field, `vector`, with six named values),
the status register (through the `DM` field, which has mask 0 and ends the table, so `ERL`, `EXL` and `IE` are
never printed), the cause register (through `EXC`, with `CE` shifted down by 28) and the cache error register.

## Rebuild differences

- The default frame. Stock points an empty frame pointer at 0x81061a38, the next CPU's record. The Rust points at
  the frame area that follows the boot record, which is where the trap set-up already puts the frame. Reachable
  only if the frame pointer is zero, which the trap set-up does not leave.
- The tables and the flag are Rust statics, initialised by `init_tables()`. Stock has them in the image.
- On the vector code, the entry of the cache-error stub loads the handler's address from a word `traps::install`
  sets (stock keeps the word at 0x810625b0 and sets it the same way), and the stack fallback the body uses when the
  record names none is a Rust static holding the same top as the record's.
- `read_fcr31` reads the register with an inline `cfc1`.
- Strings are the stock bytes, copied as C strings.

## How it was checked

`tests/record/exception_tables.py` runs the stock routines on the 4.18 firmware segment under Unicorn, with the
console, the panic, the longjmp, the reset and the CP0 status read replaced by logging stand-ins. The segment is
placed by its load map: the rodata chunk is 8 bytes and the data chunk 0x10 bytes further into the flat blob than
their addresses. Cases cover:

- install and remove for every table, each index limit, misaligned and high-bit indices
- fill all through install and remove
- the default handler with and without a jump buffer
- the report for each Cause code, code 2 and code 5, and a nested report
- the register dump with and without the flag, and with an empty frame
- the cache error decode across its bits

`tests/exception_tables_stock.txt` holds the recording (4186 lines). `fixture_tests.rs` replays each case on the
Rust with the same stand-ins and compares return values, the calls and their arguments, and the tables, record
and flag after each call. Making fill-all start at entry 0 fails it.

## Not verified

- The stock printf, the number formatter and the console are not in this module. The recording calls the real
  number formatter; printf and puts are stand-ins that log their arguments.
- The first value on the register-dump lines (stock's `$5`) depends on the printf in use. The recording does
  not run the real printf, so it cannot say what value stock would print there.
- `reset_exception_state` and `cfc1`'s value on hardware. The FCR31 value in the recording is a fixed test
  value; the Rust reads the register.
- Timing and the behaviour of the spin and ECC hook on hardware.
- The restore routine, the nested-exception path, the cache-error and extended-TLB entries and the interrupt
  dispatch have not run. The general entry has: `dump -b 0xa0000000 0x40` (the second argument is read as an
  address, 0x40, and loading from it takes a read TLB miss) and `fill -b -v 1 0x40#4` (a write TLB miss) print
  the stock report and panic with `Unexpected exception`. The console is identical to stock's except the lines the
  compiled code decides: the exception PC and RA, the saved registers, and the BD bit of Cause when the faulting
  store sits in a delay slot. (QEMU `sgi-origami` `bee53b3eb8f`, console=d, R10000, stock image `11230c35...`.)
