# O2 PROM `firmware` segment (4.18): the ARCS program loader

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the sixteen routines at `0x81014830` to `0x81015e78` do, in our words: the ARCS Load, Invoke and Execute entries
and the three private-vector variants of them, the list of loaded programs, the reader for COFF and a.out files, and the
error line the loaders share. Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`,
addresses are run-time addresses) and from running the stock routines under an emulator on generated files, with the
firmware around them replaced by scripted stand-ins. Grades: **established** = read in the instructions and reproduced
by running the stock routine against generated inputs, compared with the Rust line by line; **inferred** = what a name,
field or value means; **not run** = read in the instructions, no input reached it.

Rebuilt in `windo2/prom/firmware/src/arcs_loader.rs` (constants in `arcs_loader_regs.rs`, the services it calls in
`loader_ext.rs`); its host test replays `tests/arcs_loader_stock.txt`, recorded by `tests/record/arcs_loader.py` on the
scripted world of `tests/record/loader_world.py`. The ELF loaders it hands files to are described in
[spec-fw-loader-elf32.md](spec-fw-loader-elf32.md); the relocating loader for COFF files, the memory-descriptor
routines, the string tables and the other services it calls are separate modules and are scripted here.

## Who calls what (established, by call sites and the stock trace)

The firmware vector (`0x81058840`) points its first three slots at Load (`0x81014858`), Invoke (`0x8101499c`) and
Execute (`0x81014c6c`); the private vector (`0x810588cc`) has the others in its slots 2 to 4: Load from the top of free
memory (`0x81014928`), a second entry for Invoke (`0x81014c48`) and Execute at the file's own addresses (`0x81014db8`).
Inside the firmware, the boot command (`0x81047a00`) calls the private Load and Execute and the public Load and Execute
directly, and Execute is also called by the monitor's command loop (`0x8103dec0`), by `start_system` (`0x81045a20`) and
by a menu action (`0x8101466c`). The routine at `0x81014830` empties the list; the service initialisation runs it right
after the memory descriptors are built. It is the only routine here the boot to the first prompt runs; the stock trace
executes nothing else in this range.

What these routines call, all scripted in the tests: the ARCS Open, Read, Seek and Close; the memory allocator (plain
and DMA-aligned) and its frees; `printf` and `putchar` on the console; the memory-descriptor split and free; the string
tables (`strtab_init`, `get_entry`, `delete`, `add`, `delete_by_name`); the largest-free-memory question, the "does this
range fit a free area" question and the "is this range already used" question; the environment's default path
variable and the splitter for path lists; the retry prompt; the error-text routine; the idle poll, the restart-block
flag setter, the instruction cache flush, the routine that closes stale descriptors, the routine that runs a loaded
program; the two ELF loaders; and the relocating loader. `strchr`, `strrchr`, `strcasecmp`, `strncpy` and `strncat` run
as they are.

## State (established; stock statics `0x81060d20` to `0x81061770`)

| Address | Size | Name here | Meaning |
|---|---|---|---|
| `0x81060d20` | word | `OPPOSITE_ENDIAN` | set while the file being read is of the other byte order; cleared at the start of every `loadbin` |
| `0x81060d24` | word | `FIXED_ADDRESS` | set by the private entries: load at the file's own addresses and never relocate; cleared by a successful `loadit` |
| `0x81060d28` | word | `LOAD_STARTED` | set by Load; nothing in the boot reads it (the stock service initialisation zeroes it, the Rust does not) |
| `0x81060d2c` | word | `LOAD_LIST` | head of the list of loaded programs |
| `0x81060d30` | word | `LOAD_NEWEST` | the node added last |
| `0x81060d34` | word | `DEBUG_NODE` | the node of a `.dbg` file, freed together with its program by Invoke |
| `0x81060d38` | word | `DEBUG_FILE` | set by Load when the file name ends in `.dbg`, taken by the next node added |
| `0x810611b0` | 0x50 | `NO_HEADER` | zeroed stand-in for the file header, so the clean-up always has a section pointer to look at |
| `0x81060d40` | 0x470 | `LOAD_TABLE` | string table that Load fills from its path list (count in the last word, offset `0x46c`) |
| `0x81061200` | 0x470 | `PATH_TABLE` | string table of the directories of the default path |
| `0x81061670` | 0x100 | `PATH_BUFFER` | the path being tried |

A **load-list node** is 12 bytes: next node, the memory descriptor the image occupies, and the lowest address of the
image. A memory descriptor is the usual three words (type, base page, page count); a loaded program's has type 5.
Nothing outside this module reads the list. The Rust keeps the statics as `Global`s; their addresses are not part of any
contract a loaded program sees.

## Load (`0x81014858`; established)

`Load(path, top, entry_out, low_out)`. The path variable is split into a list (the second argument of the variable
routine is 0) and put in `LOAD_TABLE`; an empty list returns 7. A path whose last dot is followed by `dbg`, any case
(compared whole, so `.dbgx` does not count), sets `DEBUG_FILE`. `LOAD_STARTED` is set, then `loadit` runs with the path,
a one-word result slot, `LOAD_TABLE` and `top`. Any error from it is returned as it is. On success the entry address goes
to `*entry_out` and the lowest address of the newest node to `*low_out`.

**Private entry 2** (`0x81014928`): finds the largest free memory (`0x8103f830`); none prints "No free memory descriptors
available." through the loader's error line and returns 16. Otherwise it sets `FIXED_ADDRESS` and calls Load with `top`
as the end of that area in KSEG0 form (base plus pages, shifted by 12, with bit 31 set) and its own slot for `low_out`.

## Invoke (`0x8101499c`; established)

`Invoke(entry, stack, argc, argv, envp)`, the fifth argument on the caller's stack.

1. An entry of 0 prints "Cannot invoke addr 0." and returns 7.
2. The physical address (entry masked to 29 bits) is looked up in the list: the first node whose descriptor satisfies
   `base << 12 <= address <= (base + pages) << 12` (the upper bound is inclusive). None prints "Cannot invoke 0x%x: no
   memory descriptor found." and returns 7. The descriptor's type is not looked at.
3. Two string tables of 0x470 bytes each are made on the stack. The argument table takes the strings of `argv` when
   both `argc` and `argv` are non-zero (a string that will not go in returns 16); then, for each of the seven names
   `ConsoleIn`, `ConsoleOut`, `SystemPartition`, `OSLoader`, `OSLoadPartition`, `OSLoadFilename`, `OSLoadOptions` that the
   table does not already hold, the environment's value is added when there is one (failure returns 16). The environment
   table takes the strings of `envp`, or of the firmware's own environment table when `envp` is 0 (failure returns 16).
4. The program is started (below). Then the program's node and descriptor are freed (a failure returns 16); a pending
   `DEBUG_NODE` is freed the same way and cleared. Returns 0.

Private entry 3 (`0x81014c48`) calls Invoke with the same five arguments.

**Starting a program** (`0x81015b08`): the idle poll runs, the restart-block flags get the value 8, the program runs
with the count from the argument table's last word, the two tables, the entry and the stack, and then the stale
descriptors are closed. Always 0, whatever the program returned.

## Execute (`0x81014c6c`; established)

`Execute(path, argc, argv, envp)`. No free memory prints "Cannot execute %s." and "No free memory descriptors
available." and returns 16. Otherwise Load runs with `top` the end of the largest free area (not set to KSEG0 form,
unlike the private Load) and two local words for the entry and the lowest address. An error is returned; before that, 14
(not found) prints "Load err %d" only with `DEBUG`, any other error prints "Unable to execute %s:  %s" with the error
text. A file of the opposite byte order prints "WARNING: file loaded but not executed: opposite endian" and returns 0
without invoking. Otherwise Invoke runs with a stack of 0; a failure prints "Invoke err %d" with `DEBUG` and is
returned. Private entry 4 (`0x81014db8`) sets `FIXED_ADDRESS` and runs Execute.

## loadit (`0x8101594c`; established)

A path containing `(` names its device and goes to `loadbin` as it is; success clears `FIXED_ADDRESS`, failure prints
"loadit: loadbin1 failed %d" with `DEBUG` and returns the error. Any other path is tried under each directory of the
default path variable: no variable prints "No default device and path in environment." and returns 7; the variable is
split into `PATH_TABLE`, and for each entry in order the directory is copied into `PATH_BUFFER` (at most 0x100 bytes),
the path appended (same limit) and `loadbin` called. The first success ends the walk; a failure of 16 or 15 is returned
at once, any other goes on to the next directory. Running out of directories prints "loadit: path not found" with `DEBUG`
and returns 14. On success the matched name is deleted from the argument table (`delete_by_name`, index 0, on
`LOAD_TABLE`) and `FIXED_ADDRESS` is cleared.

## loadbin (`0x81014e24`; established)

`loadbin(path, entry_out, top)` reads a program of any format. `DEBUG` prints "enter loadbin %s".

1. The path is opened (mode 0). Busy (5) is retried up to five times: the first time with `VERBOSE` prints "Waiting for
   the tape to become available...", then each attempt asks the retry prompt, called with 0xf, an empty string and a
   string holding only ESC (what those mean is inferred); an answer of 0 gives up and returns 5. Any other open error is returned.
2. A 0x50-byte DMA-aligned buffer (none: close, 16) takes the first 5 bytes. A failed or short read says "Problem reading
   file magic id, err %d cnt %d." and returns the error, or 15 for a short one. The bytes `7f 'E' 'L' 'F'` mean ELF:
   `DEBUG` prints "binary is ELF", class 1 goes to the 32-bit loader and class 2 to the 64-bit one with the path, the
   descriptor, `entry_out` and the buffer; that loader closes the file, `loadbin` frees the buffer and returns what it
   returned, without further clean-up. Another class says "unknown ELF class %d.", frees the buffer, closes the file and
   returns 15.
3. Otherwise 0x47 more bytes make the COFF file header (20 bytes) and the a.out header (56 bytes); a failure says
   "Problem reading coff header, err %d cnt %d." and returns the error or 15. The first halfword must be one of the
   MIPS magics `0x160`, `0x163`, `0x140` (this byte order) or, after swapping the halfword, `0x162`, `0x166`, `0x142`,
   which marks the file as the opposite order; anything else says "Illegal f_magic number 0x%x, expected MIPSELMAGIC or
   MIPSEBMAGIC." and returns 15.
4. For the opposite order the header fields are turned around: the section count and the symbol-table pointer, the
   a.out magic, the three sizes, the three start addresses and the entry. Stock swaps the entry word twice, so it keeps the file's order; the
   Rust keeps that.
5. The section headers (40 bytes each, count times) are read into a new DMA buffer whose address is stored in the
   buffer's last word (no memory returns 16; a read error says "Problem reading section headers, n sections=%d." and
   returns it; a short read says "Incorrect section header size 0x%x, expected 0x%x." and returns 8). For the opposite
   order each header's fields are swapped. The relocation counts of all sections are added.
6. With `FIXED_ADDRESS` set or no relocation records, text, data and bss together must fit a free area at the text start (`0x8103f8b4`, else "Text start
   0x%x, size 0x%x doesn't fit in a FreeMemory area." and 16) and the OMAGIC reader runs; with `DEBUG` it prints "load
   noreloc err %d". Otherwise the relocating reader runs, with "load reloc err %d" under `DEBUG`.
7. The clean-up frees the section headers and the buffer, closes the file, and with `DEBUG` prints "loadbin: return
   %d". The header buffer pointer starts as the zeroed stand-in, so a failure before the headers were read frees
   nothing twice.

## The OMAGIC reader (`0x810154c4`; established)

The a.out magic (sign-extended halfword) must be `0x107`, else "Illegal a_magic number 0x%x, expected OMAGIC." and 15.
The file is sought to the first section's file pointer (failure: "Error seeking to text offset 0x%x."). Text, data and
bss are then handled in that order, each at its own address from the header: with `VERBOSE` the size is printed (`%d`
for the text, `+%d` for the others), the range is checked against the loaded programs (`0x81039980`; a hit prints "Range
check failure: text start 0x%x, size 0x%x." (data, bss) and then "Text section would overwrite an already loaded
program." (Data, Bss) and returns 16, whichever segment it was), and for text and data the bytes are read in place ("Error reading text section: start
0x%x, size 0x%x." and the read's error; a short read "Error reading text section: cnt=0x%x, expected 0x%x." and 8;
"data" for the second). The bss is
cleared. With `VERBOSE` the entry is printed (" entry: 0x%x"), the entry goes to `*out`, the instruction caches are
flushed, and the pages from the text start (page-aligned) to the end of the bss are put in the list. A failure there
returns 16.

## The relocating reader (`0x81015818`; established, relocating loader scripted)

A file with relocation records and a symbol-table pointer of 0 prints "Cannot load and relocate %s.", "Relocation
entries found, but symbol table missing." and "File has probably been stripped." and returns 8. Otherwise the image is
placed at the end of the given memory: top with bit 31 set, minus text, data and bss sizes, rounded down to a word; the
data starts at base plus the text size. A node is added for the pages it covers (none: 16). The relocating loader runs
with the descriptor, base, data start, the header and a word for its error code. A result of 0 frees the node and returns
7; otherwise the entry goes to `*out` (printed with `VERBOSE`) and the result is 0.

## The load list (`0x81014830`, `0x81014de0`, `0x81015b64`, `0x81015cc4`; established)

- **Reset** clears the head, the newest node, the `.dbg` flag and the `.dbg` node.
- **Add a node** (`0x81015b64`): a 12-byte node is allocated and linked after the last one (or becomes the head) before
  anything is checked; out of memory prints "Cannot create load list node, out of memory." and returns 0. The pages
  from the address (masked to physical) for the size rounded up to whole pages are split off with type 5; no descriptor
  frees the node, clears the previous node's link and returns 0 (when the list was empty the head still points at the
  freed node: kept). Otherwise the node gets its descriptor and address, becomes the newest, and takes the `.dbg` role
  when `DEBUG_FILE` was set (which it clears).
- **Note pages** (`0x81014de0`), for the ELF loaders: an end of 0 does nothing and returns 0; otherwise the address is
  rounded down to a page and a node added for the range to `end`; failure returns 16.
- **Free a node** (`0x81015cc4`): the descriptor's range is freed (failure prints "Error freeing memory descriptor at
  0x%x" and returns 1) and the node unlinked and freed. A node that is not in the list prints "Error freeing load list
  node." and returns 1.
- **The error line** (`0x81015e2c`): prints a newline-led "Cannot load PATH." line, then the given format with three
  values, then a newline. The third value is read from the caller's argument slot above the fourth argument register, so
  a caller that passes only two values leaves it unread.

## What was run

`tests/record/arcs_loader.py` runs the stock routines under Unicorn in 51 scenarios on generated COFF and a.out files:
every entry and private entry; the list with success, no descriptor, no memory, a `.dbg` node, and each branch of the free
(first, middle, absent, failing descriptor); `loadbin` with each of the six magics, both byte orders, every short or
truncated file, each failing read, open and allocation, busy retries and give-up, ELF classes 1, 2 and 3 and a bad ELF
magic, a segment that does not fit or overlaps, and the fixed-address and relocation paths; `loadit` with a device path,
each directory of a path list and each stopping error; Load with a `.dbg` name and a `.dbgx` one; Invoke with a node at
and just past the end of its descriptor, default variables, table-full errors in each of the three places and descriptor
free errors; Execute with every error branch; the program start; and the relocating reader on a file with symbols, one
without, a refusal by the relocating loader and a missing descriptor. The stand-ins log their calls in order, and the
final value of the statics and of the watched memory is dumped after each call. The Rust replays each scenario on the
same stand-ins and compares return value, call log, statics and memory; all agree. Run twice from scratch, the recorder
reproduces the 46 scenarios of an earlier recording byte for byte.

Verified by that replay: every routine here. Not on the console: the boot never loads a program (AutoLoad is off), so the
routines are not run on QEMU, and the stand-ins stand for the services' real behaviour (inferred).

## Differences from stock the rebuild has for now

- The other modules' routines keep their placeholder signatures of four arguments. Start-program passes the stack as a
  fifth value that the placeholder drops, and the relocating reader drops the fifth (error word) argument; both are
  re-added when those modules are rebuilt, and the replay scripts them with all five.
- Until those modules exist the entries reach a placeholder that stops the machine visibly, so a program cannot yet be
  loaded on the rebuilt firmware.

## Not run, read only

- The real services behind the stand-ins: the retry prompt's input, the descriptor split and free on real memory
  maps, the string-table limits of the argument and environment tables.
- A program that returns from the start routine (the stand-in returns immediately; a real one may not).
