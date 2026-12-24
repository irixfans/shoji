# The base I/O PROM: banner to the System Maintenance Menu

Status: the first slice was captured and the scoping below was written on 2026-11-24. Main has since built the monitor in
[ip27/baseio](../../ip27/baseio/README.md), and that README is the current state. The decisions and results here are the
ones taken then; the harness options this page names (`--start-text`, `--io-firmware`, the `baseio` comparer profile and the
plugin patch) are on the branch, not on main. Ratings are the project's six; what the capture shows is observed.

Read against: shoji `main` `6a5bbb8` plus the branch `ip27prom-s4-baseio-menu`; QEMU `sgi-origami` `d48d8dabc8b`; the run tool
`b3649ec215c` with two unmerged run-tool changes (`87c4eae8873` and `52f0093bc28`) merged and
a plugin patch (`pc-trace-start-text.patch`, not on main) on top, pushed to the run tool's branch
a run-tool branch (`4027820f9ea`).

## What the image is

The Origin 200's CPU PROM ([the rebuild](../../ip27/prom/README.md)) loads a second program at "Loading BASEIO
prom": the BASEIO PROM Monitor, which prints its own banner, walks the SCSI adapters, rebuilds the hardware
inventory and stops at the System Maintenance Menu's `Option?` prompt. It is a separate image with its own
payload, function list and trace, so it is not part of `ip27/prom`.

- The user's `io6prom.img` is 6.156, "built 11:26:28 AM Nov 18, 2003", sha256 `024d2f28b526933e8f00d964fefdfcd9b0e873d504a43d9307099579e2b59ae9`
  (365,328 bytes; the IRIX 6.5.30 installation media carry it beside the node PROM). Nothing of it is committed.
- A promgen64 container (`JFKSWCSM` at 0x40) holding one gzip-compressed segment behind a 0x1000-byte header
  (observed). The segment is an ELF64 executable, big-endian, entry `0xc000000011c00140`, one load segment of
  773,406 bytes at `0xc000000011c00000` with 0x364b20 bytes in memory (observed).
- It runs from RAM, not from flash: the CPU PROM inflates it to physical `0x11c00000` and enters it. Code ends at
  payload offset `0x85030` and read-only data follows (inferred from the last return in the listing and the
  highest block the capture ran, `0x85008`).
- The CPU PROM takes it from the cabinet's flash part (`io0-flash`) on QEMU's `origin200-gigachannel`
  topology and prints `Loading BASEIO prom from XBOX Flashprom....  DONE`. The plain `origin200` and the
  loopback topology fit no such part and run the CPU PROM's reduced internal copy, built 11:05:48 (software
  expectation, from the QEMU functional test; not re-measured here), which is a different
  program from the same source line, so it is out of scope.

## Decisions

1. **A second crate, `ip27/baseio`, beside `ip27/prom`.** Different payload, different load address
   (RAM `0xc000000011c00000`, no reset-vector alias and no `.text.k1` sections), a function list of its own
   (the slice's list had 1,613 starts, against 1,251 in the CPU PROM's list then; main's `ip27/baseio/functions.txt` has 1,806 and `ip27/prom/functions.txt` 1,335), its own packages and trace. The overlay places a function by the
   low 20 bits of its address, which equal the payload offset here, so `tools/pack/overlay.py` serves both; the
   crate's `build.rs` needs a RAM base and no flash tail. Sharing `hw.rs` waits until a second crate has code to
   share, so the first slice adds none.
2. **Two replaced images need no launcher change.** The launcher looks for `io6prom.img` next to the node PROM
   and binds it to `io0-flash`. `scenario.py` takes `--firmware` for the
   CPU PROM, as before, and a new `--io-firmware` that it copies to that name in the run's asset directory. A
   hybrid is the payload (stock plus overlaid functions) packed back into the user's container by
   [`tools/pack/baseio.py`](../../tools/pack/baseio.py) (`embed` and `card-embed`), which keeps the container's header and
   replaces the segment's body and lengths. GNU gzip level 6 reproduces SGI's deflate stream
   byte for byte, so repacking the unchanged payload returns `io6prom.img` exactly (observed).
3. **The slice starts at the banner and ends at `Option?`.** The plugin gained `dev start text PA TEXT`
   (recording and numbering begin at the byte store that completes TEXT; blocks first run after that are the
   slice's), and `scenario.py --start-text`, `--stop-text` use the cabinet's IOC3 transmit register
   `0x20009620178`. Start text is `BASEIO PROM Monitor`; stop text is `Option?`, which the menu prints as its last
   line before it waits for a key.
4. **Capture conditions** (each observed):
   - one processor: with two the plugin refused to start, and with the refusal lifted two stock captures
     differed (4,460,484 and 4,460,872 records, first record 20,212 instructions apart), because QEMU's
     round-robin time slices follow the host clock;
   - 64 MiB, the least this topology accepts; the CPU PROM sets up directory memory in 8,388,890 device stores
     for it, which the start text keeps out of the trace;
   - `--icount 7`: at the O2 captures' shift 3 the CPU PROM's 15-million-tick peer wait (one tick is about 100
     instructions there) was still running after 10 million records;
   - `--tb --ram` for the executed list and the RAM channel.
5. **The comparer gets a `baseio` profile** (`promtrace.py --machine baseio`): the cabinet's console register,
   RAM code addresses for stored-pointer comparison, the Hub timer rule of the CPU PROM's profile, and the
   `io0-flash.raw` state file.
6. **What the user's image supplies.** Everything of SGI's: the container header, the compressed segment, every
   function not yet rebuilt, strings and tables. The repository holds Rust, offsets and sizes
   (`functions.txt`, `executed.d/`), the tools, and specifications in our own words.

## Results

Two stock captures of the slice are byte-identical (sha256
`f7e2797166d150e0f814fb8170eef5b29958b2bf740f9f7d3b51b988ee0a686c`): 4,449,504 records from the banner to the `?` of
`Option?`, 2,699,785 compared requests, 1,722,943 RAM stores, a console of 1,384 bytes. The images were the user's
`io6prom.img` above and CPU PROM 6.156 (container sha256 `0dbd5d5f...`, payload `c2c69bf3...`); QEMU
`d48d8dabc8b`; the run tool as in the header. The flash, I/O flash and module NVRAM files match; `nvram0.raw` and `nvram0-clock.raw`
differ in clock bytes that follow the host timing of the quit.

A hybrid with no function rebuilt (`ip27/baseio/tools/trial.sh`: payload, repack, boot, compare) reaches the
same stop text with requests identical (2,699,785), RAM stores identical (1,108,787 records after folding) and the
console identical (1,384 bytes). Because the repack is exact, that image is the stock image; the run shows the
harness path and the packing, not a rebuilt function.

One result bears on decision 3 (where the slice starts and stops). A repack with zlib's stream (361,146 bytes against SGI's 361,208) diverged at the first
timed wait after 2,493,413 requests: stock waited 1,925 ticks, the hybrid 1,897. The CPU PROM's inflater runs a
different number of instructions on a different stream, which moves every later deadline. A rebuilt function
changes the compressed length, so the comparer's slack of 16 ticks (set for the CPU PROM's rebuild) will not cover
it. The timed-wait slack has to be settled before the first package: either state the slack the inflater's cost implies, or
pad the packed segment to the stock stored length so the loader copies the same number of bytes.

## What the slice holds

The slice's `functions.txt` listed 1,613 function starts (main's `ip27/baseio/functions.txt` lists 1,806); the capture ran 5,814 blocks in 516 of them (183,448 bytes of code).
The branch's `origint/baseio/tools/modmap.py` (not on main) cuts those into twelve planned packages of about 15 KB of executed code. The list
comes from `jal` targets, frames opened after a return and data words that point at a frame, so a function reached
only through a table of leaf functions is missed; ten executed blocks follow a return and no start, and look like
jump-table cases. Both are checked when a package's translator reads the code.

## Decisions for the owner

- Is this image in scope for the rebuild? The package rebuild does not start until it is.
- A separate crate (decision 1).
- The plugin patch belongs to the run tool's unmerged `dev` mode; it needs offering there, since the captures depend on it. (Asked on
  2026-11-24; not re-checked.)
- A rebuild of this image needs its own clean-room specifications, in the `spec-io6prom-*.md` series
  ([docs/research/specs](../research/specs/)), written in our own words for each package, before any Rust. On 2026-11-24
  none existed for this image's packages. The chips reverse-engineering repository (separate from this tree) has IP27 pages
  cover the CPU PROM; whether they cover the monitor was not checked, because the checkout was unavailable
  to this work.

## Not done (as of 2026-11-24)

Rebuilding the packages, the specifications, an independent review of this design, and any capture of the
Onyx2 or Origin 2000 topologies, which need four or more processors and so a traced vCPU of a multiprocessor run.
