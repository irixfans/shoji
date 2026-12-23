# prom-trace: what a PROM does to the machine

A trace is the ordered list of requests the firmware makes of the hardware. Two PROMs that make
the same requests in the same order, with the same values, behave the same for any hardware
answering identically, so the comparison does not depend on how accurate the emulator is. It does
not show that the model answers as hardware does.

`scenario.py` captures a trace on QEMU's `o2`, `origin200` or `origin300` through the run tool's `run prom` and the pc-trace
plugin's `dev` mode, or on iris's `indy` and `indigo2` through its bus trace; `promtrace.py` compares two.

## Raw trace (what the plugin writes)

JSON lines. First line `{"schema":"prom-trace-draft/1",...}`, last line
`{"k":"end","n":N,"ic":I,"stop":"text|ic|limit"}`. Every record has `n` (sequence), `ic`
(instructions executed so far) and `k`:

| `k` | Fields | Meaning |
|---|---|---|
| `io` | `pc` `va` `pa` `w` `d` `v` `dev` `rep`? `last`? `ic2`? | A load or store the machine serves as a device. `va` is the virtual address, whose segment is the cache attribute; `w` the width in bytes; `v` the value as an integer. A run of reads of one register with nothing logged between is one record: `v` the first value, `last` the final, `rep` the count. |
| `cp0` | `pc` `op` `reg`? `sel`? `v`? | `mtc0`, `dmtc0` (register, select, the source register's value), `tlbwi`, `tlbwr`, `eret`. |
| `cache` | `pc` `op` `va` | A `cache` instruction: the 5-bit op and the effective virtual address. |
| `sync` | `pc` `stype` | A `sync`. |
| `rep` | `len` `rep` `last` | origin300: a poll loop that reads `len` registers a pass (two to four) repeated `rep` passes with the same shape (pc, address, width, device, value; a timer register's value is not part of the shape). `last` holds the last pass's `io` bodies. `raw()` reads it as those records. |
| `cache` with `h` | `pc` `op` `va` `rep` `h` | origin300 (`dev foldcache`): a run of `rep` cache operations and cache tag or data register writes (`cp0` 28 and 29) with no other record between them. `va` and `op` are the first's; `h` hashes each one's operation and address. Compares by `rep` and `h`. |
| `ram` | as `io`, no `dev` | A plain RAM store, with `dev ram`. |
| `tb` | `va` `pa` `len` | The first run of a translation block, with `dev tb`. |
| `xseg` | `from` `to` `fs` `ts` | A move between address segments, with `dev tb`. |

## Channels

`promtrace.py diff STOCK OURS` compares:

- **Requests.** `io` (except RAM devices), `cp0`, `cache` and `sync` records in one ordered stream.
  A write compares by width, virtual and physical address and value. A read compares by width and
  address; the value read is only counted. A read of a time-dependent register (the CRIME timer,
  MACE's UST, the DS1685's clock bytes) compares as "a read happened here"; a folded run of such
  reads passes when ours lasts at least as long as stock's, less stock's average read-to-read step.
  Program counter, sequence, instruction count and device name are attribution only.
- **Polls (origin200).** A poll runs as many passes as its build is early or late by, so how often it
  loops is not compared; what it read is. A run of reads of one register is one event whose first and
  last value (all the plugin records of a folded run) must equal the other trace's. A loop that reads
  the counter each pass is a sequence of passes: the reads up to and including a counter read, with
  their values. Equal passes in a row are one, so the poll is the distinct passes it went through, with
  the last one, which holds the value that ended it, and everything after it still compared. A wait on
  the counter alone keeps the elapsed-ticks rule above. The junk-bus UART's status and data answer by the
  counter's phase on the model (a code that cycles with it, and the length of a pass depends on the code),
  so reads of them and the counter are one wait compared by registers, with no elapsed rule. The Hub timer
  at `0x1a000a8` (loaded, then counting) and reads of the flash (the PROM's own bytes, which differ where
  code is rebuilt) compare by presence only. Not checked: the values between a folded run's first and
  last, which the plugin does not record; and how long a poll waited (a loop that exits too early on a
  value that agrees is not seen).
- **RAM stores** (`--ram`, traces made with `dev ram` and `dev tb`). The R10000 model serves the
  cache-resident stack as a device (`r10k-staged-lines`), so its stores count here and its loads are
  ignored. From reset to the first block outside the loader's segment; runs of three or more stores
  at a constant address stride and value step fold into one record. `--allow` names a divergence
  list of `ram LO HI reason` lines for stores that deliberately differ.
  `--whole-run` compares them to the end of the traces, past the firmware's first block, and also applies
  the list's `ramfw LO HI reason` lines, which exclude the firmware's own memory (statics, heap, stack).
- **Stack rules** (origin200, `--stock-image` and `--ours-image` name the two PROM images). A ram record
  carries the pc of its store, so a rule can read the instruction there. `ramown LO HI reason` drops the
  stores through sp by code in flash offsets `[LO, HI)`: they write the storing function's own frame,
  which rebuilt code lays out its own way. A store through any other register, even into the stack, still
  compares. Two lines declare the pointer stores that then differ, by code range and memory window
  (`ramloc PCLO PCHI ALO AHI reason` compares them by width and value without the address, `ramstk ...`
  not at all). Code in the overflow tail (`--ovf-map`) counts as the function it stands for, as for `ramfn`.
- **Stack-frame class** (`ramframe LO HI reason`, flash offsets; needs `--stock-image`, `--ours-image` and `--functions`). A store
  through sp at an offset inside the storing function's own frame (return-address saves, callee-saved spills, locals) is
  implementation detail, so a Rust function may lay out its frame and place its calls as it likes. The trace has no register values,
  but such a store gives sp itself (its address less the instruction's offset), so the frame is `[sp, sp + N)` with `N` read from the
  function's `addiu`/`daddiu sp, sp, -N` and nothing is tracked between stores, whatever the processor. It applies to RAM stores and to
  the stack device's writes in the requests (`promdata-filter`, the Origin 300's). Not folded, still compared exactly: a store through
  any other register (a callee writing a caller's local through a pointer, an output parameter), a store through sp past the frame (the
  caller's), a store by code whose frame size is not found, and every request outside the stack. `diff` prints how many stores each side
  folded, per channel, so the class is never silent. `ramown` is the older, wider rule (any store through sp, by code range).
- **Free link** (`--link-map MAP`, origin200 and origin300; needs `--functions`; excludes `--ovf-map`). Our code sits anywhere, so
  a pc of ours is taken back to SGI's function and offset by the address map the link writes beside the image, one line per placed
  section: `fn_<SGI offset> <our offset> <length> [span=<bytes> | piece] [label=<offset in the section> ...]`, hex numbers, `#` comments.
  A section holds SGI's code from `<SGI offset>` on, in order, and the sections do not overlap. A pc outside every section counts as
  SGI's offset of the same number (data stays where SGI had it). `span` is how many bytes of SGI's code the section stands for (the
  function's size in `functions.txt`): a function that grew is longer than its span, and a pc of ours past it is SGI's last word of the
  function rather than the start of the next one. This holds for a function left at SGI's offset as for a moved one. Without `span` the
  section's length is the span. An overflow piece is a further section of a function whose first section has its own line: it repeats the
  function's `fn_<offset>` with `piece` (no `span`), has no SGI offsets of its own and stands for the function as a whole, as an entry of
  the overflow list does; a store through sp in a piece takes the frame size from the function's first section. Every rule above that names flash offsets (`ramown`, `ramloc`, `ramstk`, `ramfn`, `ramframe`) then
  names SGI's, and `ramframe` reads the frame size from the prologue at our address in `--ours-image`. `reqval`, `cp0val` and `cacherun` lines name SGI's offsets too, and `skip` lines drop stock code and so
  already name SGI's offsets. `ramcode LO HI reason` (SGI offsets) declares code that stores our code addresses, through any base
  register: such a value, one of a section the link moved, is taken through the map and compared with stock's value as the SGI
  function it lands in, so the address of a neighbouring function, or SGI's own value left unrelocated, diverges. Stores by other code that
  hold a moved code address stay raw and diverge, so every such store needs a line. A pointer to data or to code left in place compares as
  in any run. A `--ovf-map` run ignores `ramcode` lines and compares every code address as its function.
  `tools/pack/freelink.py image` writes the map (a pinned function at its own offset is a line too, each overflow piece is a `piece` line, and a label is the symbol our code exports for an address inside the function); `freelink.py check` fails when a line's span is not the function's size. `scenario.py --link-map` records the map's hash in `meta.json`; `ip27/prom/tools/precopy.py` and `copycheck.py` take `--link-map` too.
- **Little-endian traces** (`--stock-le`, `--ours-le`). A load or store wider than a byte is compared by the bytes at its address, and a
  Config write carries the byte-order bit the strap set. What the strap or the stored mode word decides, and the PROM does not, is declared:
  `lewrite PA BITS reason` (an io write: CRIME control bit 8), `lewrite ram:PA BITS reason` (a RAM store: the mode word's copy, whose bit 15 is
  clear in a little-endian flash) and `lewrite cp0:REG BITS reason` (`mtc0` and `dmtc0`: `cp0:16 0x8000` for Config). Each ORs BITS into
  our value. A list with any `cp0:` line replaces the built-in Config rule with its own lines.
  `lewindow LO HI MAXREC reason` (SGI's flash offsets) declares a timing window, where a poll's pass count follows the instruction count and
  the two runs drop out of step and come back (the O2's SCSI selection time-out). With any such line `diff` resynchronises after each divergence
  (as `--resync`) and fails unless every window is covered by one line: each request in it, on both sides, was issued from code in
  `[LO, HI)` (ours taken through `--link-map` or `--ovf-map` first; a pc outside the flash is in no range), and neither side has more than
  MAXREC requests in it. A window that is too long, comes from other code or never ends in a run that agrees again is reported as
  `NOT DECLARED` with the reason. Only the requests' alignment is excused: what a window's requests carried is not compared, so a line
  names the narrowest code and bound that holds. Without `lewindow` lines `diff` stops at the first divergence as before.
- **Skipped stock code.** A build that does not yet rebuild a module (the graphics console, say) leaves
  that module's requests out. The divergence list names them in the stock trace: `skip LO HI reason`
  drops requests and stores issued from code in `[LO, HI)`, and `skipn LO HI reason` those with record
  numbers in `[LO, HI]`, which also takes the shared helpers (a delay, a doubleword store) the module
  called. Record numbers belong to one stock capture, so such lines say which. Nothing is dropped from
  our trace.
- **Console.** The bytes written to the transmit register of MACE port A.
- **State files.** `files` compares the four stores a run leaves; `--mask FILE[:LO-HI]` ignores bytes
  that follow the virtual clock, because the host times the quit that ends a run.

`selfcheck` confirms the plugin's register handles read right: the first CP0 record is
`mtc0 12 0x24000000`.

## Base I/O PROM (origin200 and origin2000)

The monitor the CPU PROM loads runs from RAM, so its requests and RAM stores are what is compared, from its first instruction.
The plugin's `dev from pc ADDRESS` line records nothing until the instruction at ADDRESS runs (`dev from text PA TEXT`, after a
console text), and a `dev stop text` is matched only once recording has started. The monitor's first instruction is at
`0xa800000001c00140`, its image's physical address through the uncached alias; it maps itself to `0xc000000011c00000` a few
hundred instructions on. `--code-window BASE,BASE:SIZE` tells `diff` that the code is one image run at those addresses, so a stored
code address compares as the function holding it, `ramown` and `--functions` take offsets from the load address, and `--stock-image` and
`--ours-image` are the monitor's ELF, not the PROM's. `promtrace.py cut TRACE TEXT OUT` copies a trace up to the record that completes a
console text and ends it there, so one long stock capture serves every slice. The `origin2000` scenario profile is one node with two
processors and a BaseIO card whose flash is written from `--io-prom` (`io6prom.img`); the plugin must trace processor 0 only.

## Origin 300

`--machine origin300` (QEMU's `origin300`, two processors, the Bedrock real-time counter at `0x20001030100` as the time register). The console
is a buffer of byte stores in the node's shared data page, so `scenario.py` stops on a text written anywhere in physical `0x103000` to `0x105000`.
Capture with `scenario.py --steady`. QEMU's round-robin loop is kicked by its RCU thread a host-time after each memory remap, which cuts a
vCPU's slice at an arbitrary instruction; the two processors then reach the PROM's races in a different order. `--steady` skips those kicks
(`steady.gdb`, through the run tool's `qemu-gdb`, so it needs a QEMU build with symbols and gdb in the build image), after which two captures of
one image are byte-identical and `diff` is a pass-or-fail check between two runs of one image. Without it two captures differ from
the first cache sweep on. The 17-function hybrid is request-identical to stock in slice 1 (475,356 requests, 16 console bytes) since the rebuilt
functions retire SGI's instruction counts: QEMU cuts a processor's slice by the count, so a rebuilt function two instructions shorter moved the first cache run (prom notebook, 2026-11-26).
This machine's cache-resident stack is the `promdata-filter` device, which is not a RAM device, so its stores are in the requests. `--ram` records the stores into RAM proper, which from slice 3 on are the PROM's copy of itself to `0x1a00000` (184,600 stores in 172,798 folded records); compare them with `--whole-run`, with the Rust functions' copies declared in `ip35/prom/divergences.d/s3.txt`.
A sweep whose pass count differs between captures of one image (slice 4's cache-index loop at `0x3720` to `0x372c`: 19,677, 20,562 or 20,565 passes) is named by `cacherun LO HI reason`, flash offsets of the run's first operation: it compares as "a run happened here", its length and hash are not compared, and adjacent such runs are one request. The request before it and every request after it still compare; the instruction counts after it are attribution only, as everywhere. Declared in `ip35/prom/divergences.d/s4.txt`.

`cachecode OP LO HI REASON` leaves the virtual address of cache operation OP out of the comparison when it lies in `[LO, HI)`, the PROM's own code: the O2 flush fills the line of its own loop (operation 0x14), and a rebuilt loop sits elsewhere. The operation, its order and every other operand still compare. Declared in `ip32/prom/divergences.txt`.
`topup POS STATUS TIMER LO HI REASON` (physical addresses) declares a timing window: a run of requests that are writes of POS, reads of STATUS and reads or writes of TIMER, with the RAM stores in it, that starts at a write of POS and ends at any other request. The O2 chime's top-up loop is one: a pass waits on the timer, reads the play position, copies a chunk into the ring `[LO, HI)` and writes the new write position, and how many passes it takes follows the timer's phase. The run compares as one request: the bytes stored into the ring in order (hash and count), the ring's final image and the last POS written. Each POS write must equal the bytes stored so far modulo the ring's size. Passes and chunk sizes are not compared; a loop with no ring store is an error. `diff` prints each side's loop. Declared in `ip32/prom/divergences.txt`.
The profile's state files are the flash, the NVRAM and its clock; `files --mask nvram0-clock.raw:8-9 --mask nvram0.raw:32761-32762` ignores the
clock bytes the host's quit time moves.

## Indy and Indigo2 (iris)

`--machine indy` (and `indigo2`, the same profile): iris's `ci_clock` build with the bus trace (`iris-bus-trace/1`, branch `det/prom-trace`), the only emulator that runs
either machine. The trace has no device names and no virtual addresses, and the CPU's uncached accesses to RAM come as `io` records, so the profile names
physical ranges: RAM (`0` to `0x1f000000` and `0x20000000` up) is not a request, and reads of the PROM's own window (`0x1fc00000` to `0x1fc80000`) are data whose value is
not compared. The time register is the memory controller's refresh counter (`0x1fa01004`), the console the second serial channel's data register (`0x1fbd9837`).
`scenario.py` cuts the trace after the console byte that completes the stop text, so two builds end at the same logical point whatever the host did.

With `ci_clock` two stock captures of one image are identical (the whole trace, byte for byte); the state files differ in the DS1386's hundredths-of-a-second
byte, which `files --mask nvram.bin:0-14` ignores. Differences the profile adds to the channels above:

- **RAM stores** come from the `io` records in the RAM ranges, so `ramfn`, `ramown` and the other stack rules reach them too. A block of up to eight store records that repeats
  back to back is one copy (`fold_repeats`): a poll loop that calls a delay routine makes its frame stores once a pass, and how many passes it runs depends on how early or late
  the build is. Both builds are folded alike; what is hidden is how often a loop ran, not what it stored.
- **Console waits.** The console's transmit wait loops in passes (a strap read, a delay read, three status reads) that end on the console status register `0x1fbd9833`, and iris's `ci_clock` makes
  how many it runs follow the instruction count, so a rebuilt routine that retires a few instructions fewer runs one pass more. A pass is the reads up to and including a run of status reads;
  equal passes in a row are one (the origin200 rule), and the status run keeps only its last value, because the first depends on where in the pass the device turned ready. A wait compares by
  its distinct passes and the value that ended it. The passes' stores repeat with them, so the Indy's RAM stores fold repeated blocks of up to 64 records, not 8 (`INDY_FOLD_LONGEST`).
- **Values that follow the instruction count** (CP0 Count and Random saved into a block) are named by `ramfn LO HI reason` ranges of one store each in the divergence list.
  iris's trace (`d8231dfc0` and later) also records CP0 reads, which compare as requests with their value; `cp0val LO HI reason` names the flash offsets of an `mfc0` whose value
  is not compared (the read, its register and its place still are).
- **A slice with no console text to stop on** (the Octane's slice 3, whose stock run goes to a graphical screen) is captured past its end and cut by `promtrace.py --stop-block PA`, which ends every
  trace it reads before the first run of the block at physical address `PA` (a `dev tb` record).
- **Polls whose pass count follows the instruction count** (a graphics board's status registers) are named by `pollgroup LO HI reason` physical ranges: reads in a range with nothing else
  between them are one request, keyed by the registers read. `ramabs LO HI reason` is `ramfn` for code the PROM copied to RAM, by absolute address.

## Not covered

Interrupts delivered, DMA done by devices, CP0 reads, the effect of `cache` and `tlbp`, and
instructions that reach I/O through partial loads. A GPR is read as 4 or 8 bytes by CPU mode, so a
value can differ in sign extension between two builds that agree on the low word.
