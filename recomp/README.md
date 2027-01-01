# recomp: the generated PROM crates and their runtime

## The translated Indy PROM in one command

```sh
export SGI_RETOOLS_DIR=/path/to/sgi-retools CHIPS_DIR=/path/to/chips
tools/bootslot/bootslot tools/recomp-image/build-image ip24 --diagnostic -w DIR /path/to/ip24prom-5.3revB10.bin
```

It runs sgi-retools' pipeline on your own 5.3 Rev B10 image (or `IP24PROM_PAYLOAD`), links the crate with the NT ARC layer
and prints the flash image, `DIR/ip24-translated.bin`, and its sha256. `--big-endian` prints
`DIR/ip24-translated-be.bin` instead, with no NT layer; it starts IRIX. Both repositories are read at the commits in
[`tools/recomp-image/pins`](../tools/recomp-image/pins), so their checkouts' state does not matter; shoji's own tree is
used as it is. `DIR` must be new and outside any git tree, and holds SGI code. It needs git, python3, podman and the
`localhost/shoji-toolchain` image (`tools/build image`); the first run also builds sgi-retools' images, Ghidra among them.

`--diagnostic` takes every unit as passing the check and turns each missing routine into a trap, and the command says
how many and which. No image without it links today.
`SHOJI_REPRODUCE=NEWDIR python3 -m unittest test_reproducible`, in `tools/recomp-image` under `bootslot`, builds twice
and compares.

The check can also replay calls recorded from real boots with sgi-retools' recorder
(`tools/recomp/record`). They hold SGI data, so none are committed, and
without them more units are unproven. `--calls DIR` gives it every `*.jsonl` in `DIR`, which holds one image's
recordings, and the command prints each file's sha256: a build's inputs include them.

## The translated O2 PROM in one command

```sh
export SGI_RETOOLS_DIR=/path/to/sgi-retools CHIPS_DIR=/path/to/chips CRIME_DIR=/path/to/crime
tools/bootslot/bootslot tools/recomp-image/build-image ip32 --diagnostic -w DIR /path/to/ip32prom.image
```

The same command for the O2, on your own 4.18 installer image (431,872 bytes, `ip32prom.image`; or `IP32PROM_IMAGE`).
The GBE and CRIME register descriptions come from `crime`, pinned beside the other two. It prints
`DIR/ip32-translated.bin`: little-endian, `console=g` and `AutoLoad=Yes`, with our first two stages and the NT ARC layer.
`--big-endian` prints `DIR/ip32-translated-be.bin` instead, with the factory variables and no layer; it starts IRIX. `--diagnostic` means
what it does for the Indy, and no O2 image links without it either. `SHOJI_REPRODUCE_IMAGE=ip32` makes
`test_reproducible` compare two O2 builds.

The crates the [decompile-to-Rust pipeline](../tools/recomp/README.md) generates, for the O2 PROM (IP32, R5000 to R10000) and
the Origin CPU and base-I/O PROMs (IP27, then IP35; R10000), the Indy PROM (IP24; R4x00, 32-bit) and the Octane PROM (IP30; R10000). None is generated yet.

| Path | What |
|---|---|
| `rt/` | the runtime: one privileged instruction per function, the exception entry, the Origin reset entry, cache clears, fault report and fault buffers, the Indy's reset entry, the IO6's entry and vectors, the O2's stack switches, jumps and stack pointer read, device windows, big-endian device memory through plain pointers (`bus`), the O2 routines' bus accesses and big-endian table reads, and a routine's return address. The only inline assembly under `recomp/` |
| `hand/` | the routines written by hand, the O2's at the top, the IP27's in `ip27/`, the IP35's in `ip35/`, the IO6's in `io6/`, the Indy's in `ip24/` and the Octane's in `ip30/`, each directory listing its own with their reasons in `routines.tsv` |
| `probe/` | links every runtime function for `test_rt.py`, which reads each one's instruction and runs the exception entry in Unicorn |
| `Cargo.toml` | the workspace of the runtime, the probe and the generated crates |
| `build.sh` | builds the probe for both byte orders of MIPS IV o32 and n64 and runs the test |

Build and test with `tools/build recomp`. The step also runs [`tools/recomp-lint`](../tools/recomp-lint) over this directory,
which fails on `asm!` outside `rt/`, a register name, an address used as a name or a function pointer, a call through a fixed address, or a `goto` state machine. The step also runs clippy with warnings as errors, on the lint and on the runtime for each target.

[`tools/recomp-crate`](../tools/recomp-crate) assembles translated routines (one `r_<addr>.rs` each) that pass the
per-routine check into one PROM's crate (`--image o2`, the default, `ip27`, `io6`, `ip35`, `ip24` or `ip30`), outside any checkout because they are decompiled SGI code. A callee in the set is
imported, so rustc checks the caller against its definition; `report.tsv` lists the rest and any signatures that make a different call, or disagreeing
types. `--registers FILE` takes the `registers.rs` that `sgi-rulesgen` writes beside its `rules.toml`, as
`crate::registers`; units the rewrite rules changed need it. In the toolchain image,
`tools/recomp-crate/count.sh [--image NAME] [--registers FILE] [--strict] UNITS RESULTS.json WORKDIR` builds the crate in both byte orders,
leaving out what does not compile, then runs `recomp-lint` and clippy over what is left. Each crate's `report.tsv` gets a
`check` line per rule (`asm`, `raw address`, `unnamed routine`, `register name`, `state machine`, `clippy`, which includes rustc's warnings) and
`findings.tsv` lists every finding; `--strict` fails on any.

Units define the structures they use, so to rustc two units' `struct node` are two types. A call whose declaration
names one keeps the declaration and links by symbol.

A translated routine under a runtime symbol's name (`memset`, `memcpy`, `strlen` and the like) that does not take and
return as much as C's is exported as `sgi_<name>`, which rustc accepts; its callers follow.

`recomp-link` (built beside `recomp-crate`; runs in the toolchain image) links such a crate and SGI's data into the O2
`firmware` segment and packs it with [`pack.py`](../tools/pack/pack.py) into `OUT/prom.bin`:

```sh
recomp-link CRATE ip32/targets/TARGET.json OUT PROM.json --facts IMAGE --segment FILE [--measure | --trap-missing] [--trace-devices] [PACK_ARGS...]
```

`IMAGE` is the path of the reverse-engineering repository's `ip32prom-4.18.image.{prom,code,pointers}.json` without
those endings, and `FILE` the `firmware.bin` unpacked from your own 4.18 image (its sha256 must be the facts'). Neither
it nor anything linked from it may be committed. `PROM.json` is [`ip32/prom/layout.json`](../ip32/prom/layout.json)
with `--replace sloader=... --replace post1=...`.

| Where in RAM | What | Why it is ours to use |
|---|---|---|
| `0x81000000` to `0x81048e70` | SGI's header, the entry routine, our code, read-only data and data | where SGI's code was, none of which the image carries |
| `0x81048e70` to `0x8105ffe0` | SGI's read-only data and data, whole, at SGI's addresses | the facts call both regions data and put no routine in them |
| `0x8105ffe0` to `0x810f3164` | SGI's zero-initialised data and heap | the last variable the facts name ends at `0x810f3164`, and no address SGI's code builds lies between there and `0x81100000` |
| `0x810f4000` to `0x81100000` | big-endian: what of ours did not fit below, then our `.bss` | the end of the megabyte the PROM lists as FirmwarePermanent |
| `0x81300000` to `0x81380000` | little-endian: the same | between SGI's DMA tiles, which end at `0x81250000`, and its stack, seen down to `0x813fa000`; `reserve_image` adds it to the PROM's memory list as FirmwarePermanent |

SGI's code writes RAM its symbols do not name: the frame buffer below `0x81000000`, the DMA tile pool from `0x81100000`,
the stack below `0x81400000`, the chime's buffers above it. `recomp-link` holds these ranges and writes no image that
overlaps one ([how they were found](../docs/notebooks/recomp-o2.md)).

Bytes of SGI's text region are never read. The data regions are copied whole, including bytes no data row names. A
`g_<address>` is that address, and on the O2 one in RAM below the PROM is that RAM (the GBE tile list). Every pointer in the data that the facts are sure of is rewritten to the new routine,
keeping its cached or uncached alias; those they are not sure of are listed (`unsure`) and left alone.

SGI stored the data big-endian, and translated units read it natively. A little-endian link therefore reverses every
item a data row types (integers, arrays of them, the ARC `COMPONENT` and the tune voices) and every sure pointer, and
leaves strings and single bytes as they are, as it does a byte array the facts mark as read that way. It fails when
anything else is not zero (no row, a row that only calls it an array of bytes, a pointer the facts
are unsure of), listing the address, size and reason of each: those need a type in the facts. The link also refuses a
little-endian image whose routines call the runtime's `be_read16`/`32`/`64`, which would reverse swapped data a second
time. A big-endian image is not changed.

An O2 crate's translated routines load and store through the runtime (`bus_read`, `bus_write`, `bus_load64`,
`bus_store64`) wherever the pointer is not proven to be RAM. On a little-endian CPU those reverse a value moved between
CRIME and the flash (0xb4000000 to 0xbfc00000, but not MACE's PCI I/O window at 0xb8000000), so a routine sees a device
register as SGI's big-endian CPU did, at the same address and width. RAM and the flash are read as they are.

An Indy (`ip24`) crate's accesses go the same way, with the other rule. Its registers hold the same values in either
order, so a little-endian CPU changes the address: an MC word is four bytes lower, and a byte or halfword in a GIO slot or
the HPC3 is in the other lane of its word (chips `platforms/ip22/reset-byte-order.md`, section 6). SGI sets the
HPC3 up for big-endian DMA, so a little-endian store also keeps bit 1 set in `GIO_MISC` (descriptor order) and the two
SCSI channels' control registers (data order; chips `devices/hpc3/byte-order.md`). Ethernet and audio are not covered.

The generator decides per access. It is RAM when the pointer comes from the routine's own locals or a static, or from a
constant in KSEG0 or KSEG1 below the machine's devices (CRIME; on the Indy, the GIO slots at physical 0x1f000000) plus
constants. A parameter, anything loaded or returned, and a variable
whose address is taken are not proven, so their accesses go through the runtime. `report.tsv`'s `accesses` line
counts both.

The decompiler also joins two adjacent halfword loads into one word load, which faults at a halfword address and, on a
little-endian CPU, swaps the halves. A word read through a halfword pointer becomes `read_halves`, the two loads again.

The decompiler reads part of a scalar (the low half of a `u32` parameter) at its big-endian offset. In every image's
crate a little-endian CPU takes it from the other end. The same goes for a byte or halfword loaded or stored at a
constant address inside a RAM word that a unit accesses whole, and for a word store the decompiler split into four byte
stores (three zeros and a value, through a byte pointer). Not covered: pointers built at run time, 32-bit halves of a
doubleword on the stack, parts of a stack frame's fields, and a halfword at an offset from a named word.

[`tools/recomp-devtrace`](../tools/recomp-devtrace) checks that against a boot: every device access of a translated
routine must be made by an accessor. A miss is a bug in the analysis; no site is listed by hand.

A little-endian image needs two more things. Its load map is LZ4-compressed in the flash (`OUT/firmware.lz4.bin`, a
segment of type 4) and `post1` unpacks it at 8 MB before loading it. It is bigger, so it takes the second window in the
table above. What devices read by DMA (the SCSI chip's
command blocks, scatter lists and queue arrays, GBE's tile list) and the flash segment headers are big-endian.
`recomp/project.toml` lists those structures under `[device_memory]`, so the units reach them through `recomp_rt::bus`.
An access through a plain pointer copied out of one is the pipeline's to cover.

Sections nothing refers to are discarded and the routines lost that way listed (`discarded`; one inlined into all its
callers is listed too). The roots are the entry routine, every routine in `hand/routines.tsv`, the routines SGI's
pointers name and the runtime's `exception_entry`. It writes no image when there is no entry routine; when a name is
unresolved (listed with the number of routines that declare it or pointers that name it); when a routine has an integer
constant that points into SGI's code (`sgi-code`, which for an Origin PROM includes a hand-written routine's physical and
cached kseg0 addresses); when the ELF has a MIPS release 2 opcode; or when the result does not
fit its window or the 512 KiB flash, or overlaps RAM that is written.

Only the firmware segment's routines are linked, with whatever they call. Routines of the flash's other segments (the
first stage's loaders) are listed as `not-linked`, and what they lack does not count.

`--trap-missing` is for finding the next blocker, not for making a PROM. Each missing routine, including one only SGI's
pointers name, becomes a `break` whose code is its number in `OUT/traps.tsv` (number, address, name), and the output is
`OUT/prom-with-traps.bin`. Run it with QEMU's `-d int`: the first break's EPC is the routine reached. Names the compiler's
library defines stay the library's, and constants into SGI's code are only listed.

`--measure` links the same crate with every missing routine as a stub and every firmware routine kept, reports the sizes
and the fit, and leaves no image. It reads small by whatever the missing routines would add.

An Origin PROM's crate (`ip27`, `io6` or `ip35`, known by its package name) takes no PROM.json:

```sh
recomp-link CRATE ip27/prom/targets/TARGET.json OUT --facts IMAGE --segment FILE [--measure | --trap-missing]
```

`IMAGE` is `ip27prom-6.156.img` or `io6prom-6.156.img` under the facts' `ip27/generated`, or `ip35prom-6.210.img`
under `ip35/generated`, and `FILE` the segment unpacked from your own image. The image is flat, the segment's size: SGI's
data where SGI had it, our code and constants in the other code regions, and in each vector slot a `j` or `jal`, as SGI's
had, to the routine of ours. `.bss` goes above the RAM the facts say SGI's PROM uses. `OUT/prom.bin` is a CPU PROM
payload with SGI's byte sum. A base I/O PROM is written as `OUT/monitor.bin`, its ELF with our sizes, with a jump at the
entry. What SGI's code regions cannot hold of it is linked above its `.bss` and carried in the file after SGI's data, and
the entry copies it up (a program with no hand-written
entry gets the runtime's, which does that and goes on to SGI's); `tools/pack/baseio.py card-embed io6prom.img OUT/monitor.bin OUT/io6prom.img` puts it on the card's image.
An IP27 or IP35 CPU PROM also carries a second program, the base I/O monitor it runs from RAM when no base I/O card
answers. Where the facts split its segment (`<segment>-elf`, with a region of kind `zero` for `.bss`), `recomp-link`
links that program from the same crate into `OUT/second/monitor.bin`, at SGI's load address and with its own data,
traps and hand-written entry, and puts it into the flash compressed with zopfli by [`baseio.py`](../tools/pack/baseio.py), which rewrites the
container's lengths and sums. A stream longer than SGI's is refused. Facts without the split keep SGI's program.
Ours compresses shorter than SGI's, and the flash program's code and constants that SGI's code regions cannot hold go on
into the bytes it leaves, which the PROM sums with the rest and runs from flash. The `ip27`, `ip35` and `ip24` crates are
built with LLVM's wider delay-slot search, which saves room; `io6` and the O2 are not. `ip27` also folds fixed SGI data
addresses before code generation, enables LLVM's GVN hoist and sink passes, and orders its monitor routines by
instruction bytes so similar bodies share DEFLATE's 32 KiB window.
The IO6's and the IP27's base I/O monitors boot IRIX to the console login in the emulator, started by SGI's flash
program. Builds so far are diagnostic (`--trap-missing`), and a routine nothing translated reports its own trap; [the notebook](../docs/notebooks/recomp-origin.md) records how far each got. A
little-endian
image also needs `tools/pack/ip27le.py`, which has not been tried on one.

The Indy's crate (`ip24`) links the same way:

```sh
recomp-link CRATE ip22/prom/targets/TARGET.json OUT --facts IMAGE --segment FILE [--measure | --trap-missing] [--layer FILE]
```

`--layer` puts the NT ARC layer (`sh devarc/build.sh ip22chain OUT`, `OUT/layer-ip22.bin`) in a flash slot of a
little-endian image: a table on a 256-byte boundary and after it the record page and the layer, as
[`tools/pack/layerslot.py`](../tools/pack/layerslot.py) lays them out, in the largest free run left. The boot check
`indy-translated-desktop` boots such an image, named by `IP24_TRANSLATED_IMAGE`, to the NT desktop;
[`build-image`](#the-translated-indy-prom-in-one-command) makes one.

`IMAGE` is `ip24prom-5.3revb10.bin` under the facts' `ip22/generated` and `FILE` your own 512 KiB image. The image is flat
at 0xbfc00000, with pointers SGI stored through the cached window at 0x9fc00000 kept there; `.bss` is at 0xa8720000, and
the exception vectors are the slots from 0x200 up. A little-endian image is written in the flash's word order, each
word's bytes reversed; linking one needs chips' facts from commit 81d9b0a4b874 or later
([notebook](../docs/notebooks/recomp-indy.md)).

A little-endian Indy image does not fit with its code in place. Its translated routines, but those a vector slot jumps
to, and `counter_delay`, which times the loop one of them runs, are linked at 0x88680000 and carried LZ4 high-compressed
in the flash's free code bytes; the runtime's `packed::unpack` puts them there before `recomp_reset` calls any. A `jal`
cannot leave its 256 MB, so this link is built with long calls. The link prints the largest free run left, and
`reserve_image` (in `hand/ip24/hooks.tsv`) splits 0x08680000 to 0x08740000 off the PROM's memory list as
FirmwarePermanent. A big-endian image runs from the flash.

| Where in RAM (physical) | What | Why it is ours to use |
|---|---|---|
| `0x08680000` to `0x08720000` | the unpacked routines | nothing wrote it from SGI's PROM's memory clear to the program it loads |
| `0x08720000` to `0x0873e000` | our `.bss`, both byte orders | the same |

The link holds the ranges around these and writes no image that reaches into them.

`recomp-data` writes SGI's data alone, for a checker that runs SGI's code at its own addresses over little-endian data:

```sh
recomp-data --image o2|ip27|io6|ip35|ip24 --facts IMAGE --segment FILE OUT
```

`IMAGE` and `FILE` are `recomp-link`'s. `OUT` must be outside any checkout and gets SGI data, so none of it may be committed:

- `data.bin`: every data region of the facts, swapped as above, one after another in address order;
- `regions.toml`: a `[[region]]` per data region, with `address` (a hex string, the virtual address the original has it
  at), `offset` into `data.bin` and `size`. Every data byte is in a region. SGI's zero-initialised data
  is in neither.

It fails on untyped data as the little-endian link does.

Pointers are byte-swapped and not relocated: they still point where SGI's did.

Routines the per-routine check cannot verify and no translator can express are written by hand in `hand/`, from
[their spec](../docs/research/specs/spec-fw-recomp-hand.md): one line of `hand/routines.tsv` (address, name, reason) and
one `r_<addr>.rs`, which is a single function or a `pub use` of a runtime routine. `recomp-crate` takes a listed routine
over any translated one for its address, also under the name `fn_<addr>` and the translated unit's name. A later line
with the same name is another copy of the routine at another address, and has no file. A translated
routine that hand-written ones call by a name of ours is listed in `hand/callees.tsv` (address, name). `recomp-link`
refuses a hand-written routine that defines or declares a name the facts hold only as a working label (C's `setjmp` and
`longjmp` excepted). `tools/recomp-crate/tests/hand.rs` links them
over stand-ins and runs them under Unicorn in both byte orders. The O2's `init_trap_vectors` points the
four vectors at the runtime's exception entry. A translated routine that declares the facts' name for `recomp_exception`'s address gets that
entry too.

`hand/hooks.tsv` (caller, callee, module, reason) runs `hand/<module>.rs` after a call a translated routine makes, on
the little-endian build only. `nt_start` offers the O2's Start System to the NT ARC layer in flash segment `arcfw`
(`sh devarc/build.sh o2prom OUT`, then `recomp-link ... --append arcfw=OUT/flash-o2prom.bin`): the layer gets the
console, environment, memory list and disks through the PROM's ARCS calls, and the display from GBE, so it needs
`console=g`. It reads disks with the SCSI routine under `dksc`, which itself refuses a disk with no SGI volume header.
The layer's tables are its own, built little-endian.

The Indy's `nt_start` follows `autoboot`'s message, so it covers Start System and the power-on countdown. It takes the
layer devarc builds for our little-endian Indy PROM (`sh devarc/build.sh ip22chain OUT`) from a flash slot, as
[`tools/pack/layerslot.py`](../tools/pack/layerslot.py) lays one out, with the table at any 256-byte boundary. It moves
the RAM banks from 0x08000000, where SGI's PROM puts them, to physical 0 and enters the layer; with no slot it returns.
`recomp-link --layer` packs the slot ([notebook](../docs/notebooks/recomp-indy.md)).

The monitors' entry is `rt/`'s too (the crate's `monitor-entry` feature), for the IO6 and for the IP27's and IP35's
second programs, with its Rust halves in each image's directory
([spec](../docs/research/specs/spec-fw-recomp-entry-io6.md)); `tools/recomp-crate/tests/hand_io6.rs` links and runs
them. Each monitor's ARCS Halt, PowerDown, Restart, Reboot and EnterInteractiveMode, its `init`
command and the call that starts a loaded program on its own stack are in the same directories, as is the
routine the IO6 and IP27 launch on another node to set its module number. The same test runs them over stand-ins.

The IP27's are in `hand/ip27`, with [their own spec](../docs/research/specs/spec-fw-recomp-hand-ip27.md):
the cache clears, self-tests, the cache-as-RAM fill, the register dump, CP0 and FP registers by number, the loop the
other processors wait for a launch in and both programs' fault buffers. The IP27's and
IP35's TLB routines, which run part of the way from the boot flash's uncached alias, have
[a spec of their own](../docs/research/specs/spec-fw-recomp-hand-tlb.md).
The reset entry is `rt/`'s (the crate's `ip27-reset` feature), with its Rust half listed at 0x1cd8
([spec](../docs/research/specs/spec-fw-recomp-reset-ip27.md)).
The IP35's in `hand/ip35` are the CP0 and FP register moves by register number, the instruction cache pinning (which does
nothing yet), two secondary cache tag stores, the loop the other processors wait for a launch in, the same entry under
its own feature (`ip35-reset`) and Rust half
([spec](../docs/research/specs/spec-fw-recomp-reset-ip35.md)), and the second program's copies of the fault buffer
routines. `tools/recomp-crate/tests/hand_ip27.rs` links and runs both.

The Indy's are in `hand/ip24`, with `rt/`'s reset entry (the crate's `ip24-reset` feature), which brings up the memory with
the little-endian Indy PROM's [`mcinit.rs`](../ip22/prom/src/mcinit.rs)
([spec](../docs/research/specs/spec-fw-recomp-reset-ip24.md)). The serial console, cache, EEPROM, interactive-mode entry and
timing routines have [their own spec](../docs/research/specs/spec-fw-recomp-hand-ip24.md). `tools/recomp-crate/tests/hand_ip24.rs` links
and runs them, and `tests/indy.rs` links a synthetic crate.

Each Origin image has a `recomp_exception` that reports a fault on the lamps and stops
([spec](../docs/research/specs/spec-fw-recomp-exceptions-origin.md)).

## The translated Origin 200/2000 PROMs

```sh
tools/bootslot/bootslot tools/recomp-image/build-image ip27 --diagnostic -w DIR /path/to/ip27prom.img
tools/bootslot/bootslot tools/recomp-image/build-image io6 --diagnostic -w DIR /path/to/io6prom.img
```

The CPU PROM and base I/O PROM 6.156 of your own media (`usr/cpu/firmware`, or `IP27PROM_IMAGE` and `IO6_PROM`), with
`SGI_RETOOLS_DIR` and `CHIPS_DIR` as above, big-endian only. `ip27` does not link: its flash program is 17,832 bytes too long. Its
monitor does, and `DIR/link/second/segment.bin` is SGI's flash with that monitor in it, a `-bios` for QEMU's `origin200`.
`io6` prints a card image for QEMU's `io-prom`.

## The translated Origin 300 PROM in one command

```sh
export SGI_RETOOLS_DIR=/path/to/sgi-retools CHIPS_DIR=/path/to/chips
tools/bootslot/bootslot tools/recomp-image/build-image ip35 --diagnostic -w DIR /path/to/ip35prom.img
```

The same command for the IP35 CPU PROM, on your own 6.210 `ip35prom.img` (or `IP35PROM_IMAGE`). It prints
`DIR/ip35-translated-be.bin`, big-endian only, and lists the traps of the flash program and of the second program. The
whole build took 80 minutes on 16 processors at the pinned commits. The PROM it prints stops before it loads the second
program, and [the notebook](../docs/notebooks/recomp-origin.md) has what each boot needs.

## The Octane's (IP30) PROM

```sh
tools/bootslot/bootslot tools/recomp-image/build-image ip30 --diagnostic -w DIR /path/to/ip30prom-4.17.bin
```

The image is big-endian only, and `IP30PROM_PAYLOAD` may name SGI's image in place of the argument. It prints
`DIR/ip30-translated-be.bin`, with no NT layer. No image boots yet
([notebook](../docs/notebooks/recomp-octane.md)). The crate is `recomp-crate --image ip30`: n64 code, 32-bit pointers
in SGI's data, linked where SGI's was at 0x9fc00000 and entered through 0xbfc00000. The reset entry
(`rt/`, the crate's `ip30-reset` feature) sizes the memory with no stack and goes on to SGI's main start-up
([spec](../docs/research/specs/spec-fw-recomp-reset-ip30.md)). `tools/recomp-crate/tests/ip30_memory.rs` runs the bank
sizing over a model, and `tests/hand_ip30.rs` runs the linked reset with no stack under Unicorn at every opt level.

## What a generated crate must do

- Place each IP27 or IP35 routine in `.text.fn_<offset>` (`.text.k1.` at the reset-vector alias) and export it as
  `rb_fn_<offset>`, the offset into the PROM's unpacked payload, so [`tools/pack/freelink.py`](../tools/pack/freelink.py)
  places it. The O2 links normally and packs whole segments.
- Define `recomp_exception(&mut recomp_rt::Frame)` if it takes exceptions, and jump to `exception_entry` from its vectors.
  The entry saves one level only, and the handler may not use floating-point registers.
- Space CP0 and TLB writes itself. The runtime adds no hazard nops; QEMU models none, so only real hardware shows a missing
  one.

The rewrite rules and register constants are generated, never edited: `sgi-rulesgen` (sgi-retools `tools/recomp/rulesgen`)
builds them from the chips address map, register descriptions and code maps, with `--project recomp/project.toml`.

## Sources

The MIPS IV instruction set and the R5000 and R10000 user's manuals. No SGI code.
