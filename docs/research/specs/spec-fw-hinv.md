# O2 PROM `firmware` segment (4.18): the hinv command, the tree printer and the memory descriptor helpers

The stock ranges are `0x8103f830`-`0x81040808` and `0x810455d0`-`0x81045730` (load `0x81000000`; module
`hinv` in `firmware-modules.json`). Checked against the stock routines by the two runs below. No one other than the
author has reviewed it. Grades: **established** = read in the instructions and reproduced by running stock's code
under Unicorn; **observed** = seen in the console run; **inferred** = what a value means; **unknown** =
not settled. Unicorn and emulator results are model behaviour, not hardware.

Stock is the 4.18 firmware segment (sha256 `9cfc303d...`, promkit unpack of `ip32prom.image`, laid out at its
run-time addresses by `tests/record/fw418_flat.py`).

## How it was checked

**Unicorn comparison.** `tests/record/hinv_check.py` runs SGI's routines and ours on the same synthetic trees and
compares the text they print: 772 records, none differing. They cover the whole command (14 option lists on a full
tree and on a two-processor tree), the summary and tree printers for every node and flag word, the
configuration-data printer, the path builder, the two descriptor searches and the descriptor listing on five free
lists. Only `printf_console`, the heap, the measured CPU rate and (in the summary and raw-printer records) the
multi-CPU flag are stand-ins; the printf stand-in renders the text, so the builds compare as text. Our side is
`tools/hinv_keep_build.py`, a build of this tree that keeps every hinv routine the link would drop. Damaging one
letter of a string in our segment makes the check report differences (13 records for the secondary data cache
name) and it exits 1. Re-run for this revision; `tests/hinv_stock.txt` and
`tests/monitor_stock.txt` regenerate byte for byte from the same stock image.

**Console run.** Stock 4.18 on QEMU's `o2` (R10000 offering, console=d, AutoLoad=No, `--icount 3`, `--rtc vm`),
menu item 5 (the command monitor), then `hinv`, `-v`, `-t`, `-t -p`, `-t -v`, `-t -v -p`, `-p`, `-b`,
`-v -t -p -v`, `-x`, `-t -x`, `-tv` and `foo`, typed through `launcher console --send-hex/--expect-hex`. Stock's
transcript is `tests/hinv_console_stock.txt`. The same dialogue ran on a stand-in build: the command monitor and
the temporary menu entry from `m5-monitor` (`296546d`, `84176cb`) with this commit's `hinv.rs` in place of that
branch's own, packed over the stock image. Every line is equal except the network controller and peripheral
nodes and the PCI adapter with its two SCSI adapters, which other modules supply; the usage line and the silent
`-b` match. The stand-in is not committed, because this tree has no command table that calls `hinv_command`.

The `pathname` lines of `tests/monitor_stock.txt` are SGI's path-keyword routine under Unicorn for every class and
type, recorded by `tests/record/monitor_stock.py`. The file also holds records of the monitor routines it was
recorded with, which nothing in this tree uses yet.

## Command (`hinv_command`, `0x8103fb00`-`0x8103fc50`)

The command takes the monitor's argument vector. Each argument after the command name is matched exactly,
in this order, against `-v`, `-t`, `-p` and `-b`, and the matches are OR-ed into a flag word. Any other argument
ends the parse and the command returns 1, which makes the caller print its usage line. **Observed**: the
three bad-option lines. Options may repeat and come in any order.

`-b` is hidden. After the parse, when it is set, the command calls firmware vector 11 (the console input
routine's private vector) and returns 0 without printing (**observed**: nothing is printed). **Established**:
stock passes the verbose bit in the first argument register, and the vector's routine (`0x810181d0`) only stores
it in its caller's argument slot, so the argument has no effect. Ours passes nothing, which differs only in that
dead store.

Otherwise the command sets the multi-CPU flag (true when the tree holds two or more processor nodes) and walks
the tree from the child of the root, at depth 0.

## Two walks

Each walk visits a node, then its children one level deeper, then its siblings.

**Summary** (no `-t`). Each node that has a summary line prints one, through `hinv_print_summary`. `-p` does
not change it, and `-v` only adds cache lines (below). The label is right-aligned in a 25-column field.

- System: `System: ` and the identifier from its fifth character.
- Processor: `Processor: <MHz> Mhz <name>`, then `, (cpu N)` when the node's key is not zero, then `, with FPU`
  when its first child is an FPU and the machine has one CPU, then a newline. The MHz comes from the CPU clock
  measurement. With more than one CPU, the processor line also gives the secondary cache size in megabytes.
- Caches: one line per cache kind (primary instruction and data, secondary instruction and data, secondary,
  ternary), in KB or MB as the key gives it. With several CPUs, cache lines print only under `-v`.
- Memory: `Memory size: <key >> 8> Mbytes`.
- Graphics: `Graphics: ` and the identifier from its fifth character.
- Audio: for HAL2, the Iris audio processor line with version `A2` and the revision from the key; otherwise the
  identifier and the version from the key.
- MACE network: `Network: ` and the identifier after `MACE `, then ` revision N`. Only for identifiers that start
  with `MACE`.
- SCSI devices, disks, removable media and tapes: a line with the controller and unit numbers from the parent
  nodes (`scsi(A)disk(U)`, `scsi(A)cdrom(U)`, `scsi(A)tape(U)`, `Controller A, ID U, removable media`).

**Observed**: the system, processor, cache, memory and graphics lines on the console, for `hinv`, `-v` and `-p`.
**Established** (stock and ours agree under Unicorn on synthetic trees): the audio lines (HAL2 and others), the
MACE network line, the SCSI device, disk, CD-ROM, tape and removable-media lines, the cache lines (KB below code
9, MB from there, the shift wrapping in 32 bits) and the multi-CPU processor line with its secondary cache size.
The console tree of this build lacks the network node and the SCSI adapters, which other groups add.

**Tree** (`-t`). Each node prints one line, indented two spaces per depth level:

1. `<class name> <type name>`, then ` <identifier>` when it has one.
2. Its key as text: a cache's size, lines and line size from `cache_detail` (` N Kbytes (block N lines, line N bytes)`);
   main memory as ` N Mbytes`; disks and tapes as ` unit N`; anything else as ` key N`.
3. Under `-v` and only when the flags word is not zero, ` (` then each set flag name with its leading space
   (` Failed`, ` ReadOnly`, ` Removable`, ` ConsoleIn`, ` ConsoleOut`, ` Input`, ` Output`), then ` )`.
4. A newline.
5. Under `-v`, the node's configuration data (below).
6. Under `-p`, `<indent>p: <path>` when the path is not empty.

A class above 6 prints `invalid class` and a type above 0x28 prints `invalid type`, in place of the names.

**Observed**: `-t`, `-t -p`, `-t -v` and `-t -v -p` on the console, including the `p:` path lines and the
network node's `v:` line on stock, apart from the network and SCSI-adapter nodes ours lacks. **Established**:
the disk, tape, CD-ROM and removable lines, and the invalid class and type names, under Unicorn.

**Configuration data.** `GetConfigurationData` fills a buffer the size the node records. A failure prints
`GetConfigurationData FAILED!`. A zero size prints nothing. Otherwise the line starts with `v: ` at the indent,
then four strings (vendor, model, serial, revision), each `-` when empty. A network node adds its type, MTU and
hardware address; a SCSI disk adds its block size and block count. If the buffer cannot be allocated the routine
panics with `cannot malloc space for cfgdata`. **Established** for the network and SCSI-disk additions and the allocation path under Unicorn (the heap stood in);
**observed** for the network node's line on stock.

## Path builder

`path_name(class, type)` gives the path keyword of a node. Only classes 4 to 6 (adapter, controller, peripheral)
have one, and only for the 30 types in the stock table. Other types of those classes give `unknown`; other
classes give an empty keyword. **Established** by the Unicorn run: the `pathname` lines give the keyword for every
class 0 to 8 and every type 0 to 0x2a, and the Rust table matches them all (the test
`path_keywords_match_the_stock_routine`).

The path of a node (`hinv_fn_0456e4`, with `hinv_fn_045644` appending) is built from the root down. Each ancestor
adds its keyword and, when the keyword is not empty, `(key)`. An empty result gives no path, and nothing is
printed. **Observed**: `p: video(0)monitor(0)`, `p: serial(1)line(0)`, `p: pci(0)scsi(1)` and the rest of the
`-p` lines on stock; **established** under Unicorn for a deeper set of trees.

## Memory descriptor helpers

The loaders call two of these (`top_free_descriptor`, `fits_free`); the monitor and `hinv` use the listing.

- `hinv_fn_03f830`: the free descriptor with the most pages, or 0. Of equal ones the first in the list wins.
  **Established** under Unicorn on four lists.
- `hinv_fn_03f8b4(address, length)`: the first free descriptor whose base, in bytes, is at or below `address` and
  whose page count times 4096 is at least `length`. **Established** under Unicorn on four lists and nine
  address and length pairs each.
- `hinv_fn_03f954`: one line per descriptor, `Descriptor %2d: base = 0x%08lx, pages = %04ld, type = ` and then the
  type name and a newline. Types 0 to 7 name ExceptionBlock, SystemParameterBlock, FreeContiguous, FreeMemory,
  BadMemory, LoadedProgram, FirmwareTemporary and FirmwarePermanent; any other type prints `Unknown`. With no
  descriptors it prints `No memory descriptors available.`. **Established** under Unicorn on five lists.

## What the image carries

Nothing in this tree calls `hinv_command`. The monitor's command table calls it once the monitor group lands.
`tools/check_map.py` on this build (no stock trace) reports the command and the tree walk (`hinv_fn_040778`) as in
the map but not in the image: the linker drops them until something calls them. The two descriptor helpers the
loaders call, and the path builder (`hinv_fn_0456e4` with `hinv_fn_045644`) the install menu and the install-drive choice
call are in the image.

## Open items

- The console tree and summary for the network, PCI and SCSI-adapter nodes wait for the groups that add them;
  the console run should then be repeated with those nodes present.
- Cache sizes of 2 GB and up and codes past 38 wrap exactly as stock's 32-bit shift does (recorded in
  `tests/hinv_stock.txt`); no machine has such a cache.
