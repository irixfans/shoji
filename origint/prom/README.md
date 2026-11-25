# IP27 CPU PROM rebuild

SGI's Origin 200 and Origin 2000 CPU PROM (6.156, big-endian R10000), rebuilt in Rust a function at a
time and checked against the stock image by what it does to the machine on QEMU's `origin200`. The
method is [the PROM pipeline design](../../docs/designs/prom-rust-pipeline.md); the O2's rebuild is
[windo2/prom](../../windo2/prom/README.md). No SGI code or data is in this repository: images come from
the user.

The PROM is one flat segment of 908,752 bytes that runs from flash, first through the reset-vector
alias (`0xffffffffbfc00000`), then, after its own TLB entry, through a mapped window at
`0xc00000001fc00000`; both show the same flash bytes. The rebuild keeps SGI's layout. Every rebuilt
function is a Rust function with the section `.text.fn_<flash offset>` (`.text.k1.fn_<offset>` to link
it at the reset-vector alias), and `build.rs` places it at SGI's address for that function, so code
pointers the PROM stores and every jump into it still land. A function SGI's image has and the rebuild
does not yet is called through the symbol `fn_<offset>`; its bytes stay the user's. `functions.txt` lists
every function start and its size, from the image's own control flow.

| Path | What |
|---|---|
| `src/` | the Rust, a module per behaviour group |
| `src/pk_*.rs` | one module per work package: a flash range each (below) |
| `functions.txt` | flash offset, size and neutral name of every function |
| `targets/mips64-r10000-none.json` | big-endian MIPS IV, n64 |
| `build.sh` | builds `ip27prom.elf` in the toolchain image |
| `../../tools/pack/overlay.py` | lays the ELF's functions over the user's unpacked payload |
| `../../tools/compare` | captures a run on QEMU's `origin200` and compares two traces |

```sh
promkit unpack ip27prom.img --out UNPACK          # sgi-retools; 6.156 is sha256 0dbd5d5f...
origint/prom/build.sh OUT                          # OUT/ip27prom.elf
python3 tools/pack/overlay.py UNPACK/segments/ip27prom.bin OUT/ip27prom.elf origint/prom/functions.txt hybrid.bin
python3 tools/compare/scenario.py --origami LAUNCHER --qemu QEMU --machine origin200 --firmware hybrid.bin \
    --out CAPTURE --limit 4000000 --tb --ram --stop-text 'Nov 18, 2003'
python3 tools/compare/promtrace.py --machine origin200 diff STOCK_TRACE CAPTURE/trace.jsonl --ram --whole-run \
    --allow origint/prom/divergences.txt
```

Traces are 450 MB for the first 2.94 million requests: keep them in scratch and delete them after the
comparison.

## Work packages

| Module | Flash range |
|---|---|
| `pk_a` | `0x00000`-`0x01a58`: vector table, reset vector, exception vector, reset assembly |
| `pk_b` | `0x01cd8`-`0x034ec` |
| `pk_c` | `0x034ec`-`0x06674` |
| `pk_d` | `0x0a630`-`0x0adcc`, `0x12820`-`0x12c94`, `0x157fc`-`0x16728`, `0x1bc5c`-`0x1be24`, `0x2ac3c`-`0x2ad8c`, `0x326e8`-`0x328ac`, `0x4cf50`-`0x4cfa8` |
| `pk_e` | `0x1878c`-`0x1bb4c` |
| `pk_f` | `0x25c88`-`0x2716c` |
| `pk_g` | `0x2716c`-`0x27ddc` |
| `pk_h` | `0x371ac`-`0x3e07c` |
| `pk_i` | `0x3e7cc`-`0x41efc` |
| `pk_j` | `0x4421c`-`0x474a8` |
| `pk_k` | `0x5399c`-`0x54e84` |
| `pk_l` | `0x55590`-`0x57e78` |
| `pk_m` | `0x57e78`-`0x595cc` |
| `pk_n` | `0x595cc`-`0x5af80` |
| `pk_p` | scattered helpers slice 2 runs (`0x2826c`-`0x28460`, `0x2a840`, `0x2af60`-`0x2afd4`, `0x3296c`, `0x37fe0`, `0x46a90`, `0x4d28c`, `0x4d61c`, `0x53698`-`0x53870`, `0x548b0`, `0x5a908`, and from slice 3 `0x03f58`, `0x3722c`, `0x39f0c`, `0x4791c`, `0x54888`, `0x54d54`, `0x54e84`) |
| `pk_q` | the memory pattern tests and their drivers (`0x0fed8`, `0x10234`, `0x103c0`, `0x1088c`, `0x10d78`, `0x2ba34`, `0x2be74`, `0x47668`) |
| `pk_main` | `0x58c3c`-`0x5a7a0`: the main routine, which spans `pk_m` and `pk_n` (see below) |

The ranges are the functions stock executes from reset to the end of the banner line (`pk_o` and `pk_p` hold what the later slices add). A function is
rebuilt whole, including paths that run never or only later.

## Status

208 of the 208 functions the stock run executes from reset to the first line of the banner are rebuilt
(`python3 -I tools/modmap.py`): the hybrid image makes the same 264,171 compared requests and the same
80 console bytes as stock on QEMU's `origin200` with one processor, and
the same RAM stores apart from those through sp (a function's own frame) and the pointer stores `divergences.d/` declares.
Slice 2 (to the end of the copy) has 258 executed functions, all rebuilt (the last eight, the memory pattern tests and the routines that drive them, are `pk_q`).
Hand assembly stands where the timed waits need SGI's instruction count: `0x2826c`, `0x28290`, `0x2b948` and `0x5a908`.
The reader at `0x3a980` is hand assembly, because Rust's frame was 16 bytes over. `ip27prom.code.json` (the sgi-prom code file,
`promkit code`) and `modules.json` (`tools/modmap.py --json`) describe the functions and packages.

The main routine at `0x58c3c` is the exception to the rules below. SGI's callees need its 1,184-byte frame at SGI's
address, and its Rust is larger than the function, so `src/pk_main.rs` makes the frame and saves registers in SGI's
order in assembly, and runs a body that has no frame of its own: it keeps its state in SGI's spill slots and reaches
SGI's code through inline assembly. `tools/check_frameless.py` fails the build if the compiler gives the body a frame,
a callee-saved register, or a value in `$at` across a call. It is larger than any one hole below the copy end, so it
is an overflow function in two pieces, `.text.ovf.fn_58c3c` and `.text.ovf.fn_58c3c.post` (the code from the copy on);
`ovf_layout.py` places each, and `overlay.py` writes the entry jump for the first only.

Rules a rebuilt function lives by, each learned from a divergence:

- `#[inline(never)]`, export name `rb_fn_<offset>`, section `.text.fn_<offset>` (`.text.k1.` before the
  PROM's TLB entry, `.text.ovf.` when Rust is bigger than SGI's function; `build.rs` checks the first two).
- SGI's frame size, padded if need be: SGI's callees read stack words nobody wrote.
- SGI's instruction count where code runs after the Hub counter starts and before a timed wait.
- Calls to other functions go through `extern` `fn_<offset>`, never by a Rust path across packages.
- Overflow code that can run after the PROM copies itself to RAM must sit below flash `0xdde00`, the end of the copy
  (`tools/ovf_layout.py` places it and fails the build when it cannot). `pre_copy.txt` lists the functions seen only
  before the copy, which may use the tail above it; `tools/precopy.py` regenerates it from a stock capture.
- The PROM sums its image after the copy and stops unless the sum is zero modulo 256, so `overlay.py` sets one byte
  of an unused cleared word. `COPY_CHECK=1 tools/trial.sh` also checks that the RAM copy equals the image.

Regenerating the code file: `promkit unpack` the image, then
`promkit code PROM.json --segment ip27prom --hand functions.txt --exact --executed executed.txt --out ip27prom.code.json`.
