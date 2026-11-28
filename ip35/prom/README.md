# IP35 CPU PROM rebuild

SGI's IP35 CPU PROM (6.210, big-endian R14000: Origin 300 and 3000, Fuel, Origin 350, Tezro), rebuilt in Rust a function at a
time and checked against the stock image by what it does to the machine on QEMU's `origin300`. The method is the IP27 rebuild's
([origint/prom](../../origint/prom/README.md), [the PROM pipeline design](../../docs/designs/prom-rust-pipeline.md)); the first
step of the ladder in [authentic firmware](../../docs/designs/authentic-firmware.md). No SGI code or data is in this repository:
images come from the user.

The image is one flat segment of 1,476,264 bytes that runs from flash at `0x1fc00000` (through the reset-vector alias, then a mapped
window). `promkit unpack` of `ip35prom.img` (sha256 `d74b4b7e...`) gives it (sha256 `55492438...`) in its first segment:

| Range | What |
|---|---|
| `0x00000`-`0x00400` | the reset-vector table: 8-byte `j` slots, the configuration record at `0x60`-`0xaf` (QEMU rewrites it), entry stubs at `0x100` |
| `0x00400`-`0x8bbb0` | the CPU PROM's code: 1,357 functions found (`functions.txt`) |
| `0x8bbb0`-`0x12be47` | the base I/O PROM, a gzip of a 1,468,990-byte ELF (sha256 `f903b3ce...`) the CPU PROM loads and runs; not rebuilt here |
| `0x12be48`-`0x1686a8` | the CPU PROM's data: strings, the global pointer table (gp = `0x1fd6f740`), jump tables |

| Path | What |
|---|---|
| `src/pk_*.rs` | one module per work package: a flash range each (below) |
| `functions.txt` | offset, size and neutral name of every function, from `tools/pack/funcmap.py` with `hand.txt` |
| `hand.txt` | the starts and removals set by hand |
| `build.sh` | builds `ip35prom.elf` in the toolchain image; the target is the IP27 rebuild's |
| `../../tools/pack/overlay.py --profile ip35` | lays the ELF's functions over the user's unpacked segment |
| `../../tools/compare` | captures a run on QEMU's `origin300` (`scenario.py --machine origin300`) and compares two traces |
| `../../tools/ip27prom-diff` | the Unicorn differential harness (`run.py --machine ip35`, `scenarios_ip35.py`) |

```sh
promkit unpack ip35prom.img --out UNPACK          # sgi-retools; 6.210 is sha256 d74b4b7e...
ip35/prom/build.sh OUT                             # OUT/ip35prom.elf
python3 tools/pack/overlay.py --profile ip35 UNPACK/segments/ip35prom.bin OUT/ip35prom.elf ip35/prom/functions.txt hybrid.bin
python3 tools/compare/scenario.py --steady --origami LAUNCHER --qemu QEMU --machine origin300 --firmware hybrid.bin \
    --out CAPTURE --limit 20000000 --tb --stop-text 'Aug 26, 2004'
python3 tools/compare/promtrace.py --machine origin300 diff STOCK_TRACE CAPTURE/trace.jsonl --allow ip35/prom/divergences.d/*.txt
```

`--steady` makes two captures of one image byte-identical ([SPEC](../../tools/compare/SPEC.md#origin-300)); without it they differ.
`scenario.py` needs the pc-trace plugin of Launcher's an earlier change with three additions (`dev foldcache`, `dev timer`, a repeated-poll
fold, and a stop text over a range) and a one-line Launcher change that lets the Origin 300 launch boot a hybrid image
([notebook](../../docs/notebooks/prom.md)); both live in a private Launcher worktree until they are proposed.

## Work packages

| Module | Flash range |
|---|---|
| `pk_a` | `0x6b600`-`0x6b84c`: the microsecond timer (start, hold, release, set, read, wait); all but hold and release are SGI's instructions in `naked_asm` |
| `pk_b` | leaf routines of slice 1 (`0x03a2c`, `0x03a38`, `0x03a70`, `0x03a80`, `0x040e0`, `0x066dc`, `0x0b4d8`, `0x0fa38`, `0x128f4`, `0x6b530`, `0x6b890`) |
| `pk_c` | 33 leaf routines of slices 1 and 2 (constants, record and register accessors, parity, string length and copies, a register-set save); 31 are SGI's instructions in `naked_asm` ([spec](../../docs/research/specs/spec-ip35prom-c.md)) |
| `pk_d` | 22 more leaf routines of slice 2 (string search and compare, number to text and back, register sequences, a memory line write and check, a fill); 20 are SGI's instructions in `naked_asm`, `0x3c994` and `0x556d4` are Rust ([spec](../../docs/research/specs/spec-ip35prom-d.md)) |
| `pk_e` | 44 routines of slice 2, all SGI's instructions in `naked_asm`: twelve leaves of coprocessor 0, the caches and the TLB (cache sizes, Cause, PRId, tag walks, a TLB clear, a floating-point register swap) and 32 routines that make one call (forwarding wrappers, a number printer, a bounded formatter, node register bit setters) ([spec](../../docs/research/specs/spec-ip35prom-e.md)) |
| `pk_f` | 39 more routines of slice 2, all SGI's instructions in `naked_asm`: the leaves that were left (string, number and table routines, a byte copy, an integer parser, node register sequences) and routines that make one call (cache tag checks and clears, port and interrupt-bit routines, a performance-counter loop) ([spec](../../docs/research/specs/spec-ip35prom-f.md)) |
| `pk_g` | 27 routines of slice 2 that make two calls, all SGI's instructions in `naked_asm`: two waits on a node register with a ten-second timeout, a message ring pop, a polling callback loop, a byte visitor, status-bit and record polls, field copies, a device id check, a text hash, a processor handshake, an option finder, a port field setter, a node classifier and two print wrappers ([spec](../../docs/research/specs/spec-ip35prom-g.md)) |
| `pk_h` | 23 routines of slice 2 that make three calls, all SGI's instructions in `naked_asm`: the processor's reset-time set-up (`0x1580`, 240 instructions), the bus command routines of the timer clock, a poll callback loop, record readers and copiers, the table-entry readers, a substring search, an id record parser, node block probes and the formatted print routine ([spec](../../docs/research/specs/spec-ip35prom-h.md)) |
| `pk_i` | 23 routines of slice 2 that make four or five calls, all SGI's instructions in `naked_asm`: a guard around a floating-point register swap, a node-register lock and a busy-bit claim, a framed byte writer (flag, escapes, 16-bit check), the padded string writer, two block readers, the device probes and the record unpacker ([spec](../../docs/research/specs/spec-ip35prom-i.md)) |

## Rules a rebuilt function lives by

As in [IP27](../../origint/prom/README.md): `#[inline(never)]`, export name `rb_fn_<offset>`, section `.text.fn_<offset>`, SGI's frame size,
SGI's instruction count (the harness checks it: QEMU schedules the two processors by it, and a shorter function moved the hybrid's requests), calls to other functions through `extern` `fn_<offset>`. Not carried over: the
IP27 byte-sum fix-up (no sum of the IP35 image is known) and the flash-tail overflow functions (see below).

## Not known yet

- How far the PROM's copy of itself to RAM reaches ("Copying PROM code to memory" is printed after the banner), so overflow code is refused by `build.rs`:
  code past the copy would not exist after it.
- The PROM checks its own sum while it copies itself ("Copying PROM code to memory", slice 3): it sums the first `0x1686a8` bytes of the flash and a hybrid fails
  with `RAM checksum is incorrect (0x11)`. Stock's byte sum is `0x8472100` (low byte 0), the 50-function hybrid's `0x8471e11` and the 228-function hybrid's `0x8471f2c`, the figures the PROM printed, so the byte
  sum's low byte probably has to be 0; no fix-up byte is chosen or tried yet.
- The flash that is free: the boot window at `0x1fc00000` reaches 4 MiB, the payload ends at `0x1686a8`, so 2,718,040 bytes lie after it in the window;
  the environment store sits at `0x9e0000`, outside it.
