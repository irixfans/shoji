# recomp: the generated PROM crates and their runtime

The crates the [decompile-to-Rust pipeline](../tools/recomp/README.md) generates, for the O2 PROM (IP32, R5000 to R10000) and
the Origin CPU and base-I/O PROMs (IP27, then IP35; R10000). None is generated yet.

| Path | What |
|---|---|
| `rt/` | the runtime: one privileged instruction per function, the exception entry, the O2's stack switches and jumps, device windows and big-endian table reads. The only inline assembly under `recomp/` |
| `hand/` | the routines written by hand, the O2's at the top and the IP27's in `ip27/`, each directory listing its own with their reasons in `routines.tsv` |
| `probe/` | links every runtime function for `test_rt.py`, which reads each one's instruction and runs the exception entry in Unicorn |
| `Cargo.toml` | the workspace of the runtime, the probe and the generated crates |
| `build.sh` | builds the probe for both byte orders of MIPS IV o32 and n64 and runs the test |

Build and test with `tools/build recomp`. The step also runs [`tools/recomp-lint`](../tools/recomp-lint) over this directory,
which fails on `asm!` outside `rt/`, a register name, an address used as a name or a function pointer, or a `goto` state machine. The step also runs clippy with warnings as errors, on the lint and on the runtime for each target.

[`tools/recomp-crate`](../tools/recomp-crate) assembles translated routines (one `r_<addr>.rs` each) that pass the
per-routine check into one PROM's crate (`--image o2`, the default, `ip27`, `io6` or `ip35`), outside any checkout because they are decompiled SGI code. A callee in the set is
imported, so rustc checks the caller against its definition; `report.tsv` lists the rest and any disagreeing signatures or
types. `--registers FILE` takes the `registers.rs` that `sgi-rulesgen` writes beside its `rules.toml`, as
`crate::registers`; units the rewrite rules changed need it. In the toolchain image,
`tools/recomp-crate/count.sh [--image NAME] [--registers FILE] [--strict] UNITS RESULTS.json WORKDIR` builds the crate in both byte orders,
leaving out what does not compile, then runs `recomp-lint` and clippy over what is left. Each crate's `report.tsv` gets a
`check` line per rule (`asm`, `raw address`, `register name`, `state machine`, `clippy`, which includes rustc's warnings) and
`findings.tsv` lists every finding; `--strict` fails on any.

`recomp-link` (built beside `recomp-crate`; runs in the toolchain image) links such a crate and SGI's data into the O2
`firmware` segment and packs it with [`pack.py`](../tools/pack/pack.py) into `OUT/prom.bin`:

```sh
recomp-link CRATE ip32/targets/TARGET.json OUT PROM.json --facts IMAGE --segment FILE [--measure | --trap-missing] [PACK_ARGS...]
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
| `0x810f4000` to `0x81100000` | what of ours did not fit below, then our `.bss` | the end of the megabyte the PROM lists as FirmwarePermanent |

Bytes of SGI's text region are never read. The data regions are copied whole, including bytes no data row names. A
`g_<address>` is that address. Every pointer in the data that the facts are sure of is rewritten to the new routine,
keeping its cached or uncached alias; those they are not sure of are listed (`unsure`) and left alone.

SGI stored the data big-endian, and translated units read it natively. A little-endian link therefore reverses every
item a data row types (integers, and arrays of them) and every sure pointer, and leaves strings and single bytes as they
are. What no row types, or a row only calls an array of bytes, keeps SGI's order and is listed in `OUT/unswapped.tsv`:
a routine that reads it wider than a byte reads it wrong. The link also refuses a little-endian image whose routines call
the runtime's `be_read16`/`32`/`64`, which would reverse swapped data a second time. A big-endian image is not changed.

Sections nothing refers to are discarded and the routines lost that way listed (`discarded`; one inlined into all its
callers is listed too). The roots are the entry routine, every routine in `hand/routines.tsv`, the routines SGI's
pointers name and the runtime's `exception_entry`. It writes no image when there is no entry routine; when a name is
unresolved (listed with the number of routines that declare it or pointers that name it); when a routine has an integer
constant that points into SGI's code (`sgi-code`); when the ELF has a MIPS release 2 opcode; or when the result does not
fit below `0x81100000` or in the 512 KiB flash.

Only the firmware segment's routines are linked, with whatever they call. Routines of the flash's other segments (the
first stage's loaders) are listed as `not-linked`, and what they lack does not count.

`--trap-missing` is for finding the next blocker, not for making a PROM. Each missing routine, including one only SGI's
pointers name, becomes a `break` whose code is its number in `OUT/traps.tsv` (number, address, name), and the output is
`OUT/prom-with-traps.bin`. Run it with QEMU's `-d int`: the first break's EPC is the routine reached. Names the compiler's
library defines stay the library's, and constants into SGI's code are only listed.

`--measure` links the same crate with every missing routine as a stub and every firmware routine kept, reports the sizes
and the fit, and leaves no image. It reads small by whatever the missing routines would add.

An Origin PROM's crate (`ip27`, `io6` or `ip35`, known by its package name) is linked and measured only:

```sh
recomp-link CRATE ip27/prom/targets/TARGET.json OUT --facts IMAGE --segment FILE --measure
```

`IMAGE` is `ip27prom-6.156.img` or `io6prom-6.156.img` under the facts' `ip27/generated`, or `ip35prom-6.210.img`
under `ip35/generated`, and `FILE` the segment unpacked from your own image. Those facts give no regions, so
everything after the last routine is taken for SGI's data, and `code space` is what lies before it. Nothing is written: an image needs `rb_fn_` sections for
[`freelink.py`](../tools/pack/freelink.py) and the hand-written machine routines, which go in `hand/ip27`,
`hand/io6` and `hand/ip35`.

Routines the per-routine check cannot verify and no translator can express are written by hand in `hand/`, from
[their spec](../docs/research/specs/spec-fw-recomp-hand.md): one line of `hand/routines.tsv` (address, name, reason) and
one `r_<addr>.rs`, which is a single function or a `pub use` of a runtime routine. `recomp-crate` takes a listed routine
over any translated one for its address, also under the name `fn_<addr>` and the translated unit's name. `tools/recomp-crate/tests/hand.rs` links them
over stand-ins and runs them under Unicorn in both byte orders. The O2's `init_trap_vectors` points the
four vectors at the runtime's exception entry.

The IP27's are in `hand/ip27`, with [their own spec](../docs/research/specs/spec-fw-recomp-hand-ip27.md):
the cache clears, self-tests and the cache-as-RAM fill. `tools/recomp-crate/tests/hand_ip27.rs` links and runs them; the
reset routine and exception vectors are not written.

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
