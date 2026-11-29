# IP27 CPU PROM rebuild

SGI's Origin 200 and Origin 2000 CPU PROM (6.156, big-endian R10000), rebuilt in Rust a function at a
time and checked against the stock image by what it does to the machine on QEMU's `origin200`. The
method is [the PROM pipeline design](../../docs/designs/prom-rust-pipeline.md); the O2's rebuild is
[ip32/prom](../../ip32/prom/README.md). No SGI code or data is in this repository: images come from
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
| `unpack/` | the unpacker of the packed image (below) |
| `functions.txt` | flash offset, size and neutral name of every function |
| `targets/mips64-r10000-none.json` | big-endian MIPS IV, n64 |
| `build.sh` | builds `ip27prom.elf` in the toolchain image |
| `../../tools/pack/overlay.py` | lays the ELF's functions over the user's unpacked payload |
| `../../tools/compare` | captures a run on QEMU's `origin200` and compares two traces |

```sh
promkit unpack ip27prom.img --out UNPACK          # sgi-retools; 6.156 is sha256 0dbd5d5f...
ip27/prom/build.sh OUT                          # OUT/ip27prom.elf
python3 tools/pack/overlay.py UNPACK/segments/ip27prom.bin OUT/ip27prom.elf ip27/prom/functions.txt hybrid.bin
python3 tools/compare/scenario.py --origami LAUNCHER --qemu QEMU --machine origin200 --firmware hybrid.bin \
    --out CAPTURE --limit 4000000 --tb --ram --stop-text 'Nov 18, 2003'
python3 tools/compare/promtrace.py --machine origin200 diff STOCK_TRACE CAPTURE/trace.jsonl --ram --whole-run \
    --allow ip27/prom/divergences.txt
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
| `pk_r` | the cache clear, the alias jumps, the jump to a program, the node's heap and board entries (`0x03aac`, `0x059a0`, `0x05a1c`, `0x045f8`, `0x3e34c`-`0x3e8f4`, `0x41b8c`-`0x41efc`, `0x50fc0`, `0x511d4`, `0x51228`, and the node's heap tables and board lists `0x127dc`, `0x3f7cc`, `0x40264`, `0x402e8`, `0x40510`, `0x4629c`-`0x46494`, `0x474a8`, `0x475d0`) |
| `pk_s` | the flash layer's verify, program, poll and identify routines and the promlog's variable writer (`0x09c4c`, `0x09e64`, `0x0a164`, `0x0a888`, `0x1be24`, `0x2ad8c`, and `0x1257c`-`0x132e8`, `0x16194`, `0x16320`) |
| `pk_t` | the node's identity chip read, the letter-pattern check, the request block and the board entry builders (`0x3e07c`, `0x3e3d8`, `0x3e4d8`, `0x3e6c8`, `0x3ed94`, `0x3f1a8`, `0x3f4e4`, `0x41410`) |
| `pk_u` | hand assembly that stays SGI's instructions: the secondary cache test (`0x035f4`) |
| `pk_v` | the board record list, the memory ranges' set-up and the promlog's variable wrappers (`0x45884`, `0x458ec`, `0x51244`, `0x512d8`, `0x513b0`, `0x54f1c`, `0x55030`, `0x55104`) |
| `pk_w` | the KLCONFIG component builders and the PCI device probe: the Bridge, hub, memory and CPU records and the IOC3 serial DMA diagnostic (`0x3f900`, `0x40594`, `0x406bc`, `0x40e84`, `0x43274`, `0x456c4`, `0x459ec`, `0x45ad8`, `0x45d04`, `0x45f18`, `0x50ad4`, `0x50d6c`, `0x50ff8`) |
| `pk_x` | the NUMAlink link wait and discovery records and the Hub's link and block-transfer diagnostics (`0x2df18`, `0x23504`, `0x23664`, `0x23740`, `0x47174`, `0x47308`, `0x4fe4c`, `0x50320`, `0x50340`, `0x504f4`, `0x507f4`, `0x50910`) |
| `pk_y` | the start-up sequence after the memory copy, `0x514c4`-`0x53698` (one routine; the file used to list it as `0x514c4` and `0x5289c`) |
| `pk_z` | leaf routines of slice 5 (`0x045d4`, `0x05a98`, `0x1ff64`, `0x4efcc`, `0x4fd54`, `0x54d88`) |
| `pk_aa` | the memory-disable list and the routing lookup cache (`0x46790`, `0x46b84`) |
| `pk_ab` | the widget 0 probe and the neighbour probe, the global barrier and the master election (`0x46f64`, `0x470a0`, `0x4f118`, `0x4f414`) |
| `pk_ac` | the partition checks and the memory-bank settings (`0x4b438`, `0x4b5fc`, `0x4b70c`, `0x4b778`) |
| `pk_ad` | the partition variables and the NUMAlink port settings (`0x4c61c`, `0x4c980`, `0x4d320`, `0x4d3bc`, `0x4d6a4`) |
| `pk_ae` | the topology dump and the router sweep (`0x25b38`, `0x25bd0`, `0x4e888`, `0x4ebb8`) |
| `pk_af` | the routing tables (`0x4dd10`) |
| `pk_ag` | the memory bank tests (`0x4caec`) |
| `pk_ah` | leaf routines of slice 6 (`0x2ac04`, `0x326d0`, `0x326e8`, `0x3cdb4`, `0x44c94`, `0x46dc0`, `0x478d0`, `0x4b33c`) |
| `pk_ai` | the network interface's table set-up (`0x4d8a8`) |
| `pk_aj` | the NASID calculation (`0x4def0`, with its out-of-line tail `0x4e640`: one routine of 2,456 bytes) |
| `pk_ak` | small routines of slice 6 (`0x2a9a0`, `0x2aa0c`, `0x393cc`, `0x3bb24`, `0x3bb8c`, `0x3d124`, `0x3d138`, `0x3d2a8`) |
| `pk_al` | the decompressor's helpers, the program loader and small unit routines (`0x29ef4`, `0x2a0f4`, `0x2a144`, `0x2a614`, `0x2a674`, `0x2a718`, `0x39508`, `0x3952c`, `0x3a5ac`, `0x3a60c`) |
| `pk_am` | the board lookup and the link walk (`0x3a2d0`, `0x3b844`) |
| `pk_an` | the partition fences (`0x4afd0`) |
| `pk_ao` | the decompressor's block decoder, table builder, dynamic block, block header and entry (`0x28a48`, `0x28f78`, `0x298b4`, `0x29f70`, `0x2a220`) |
| `pk_ap` | the Hub's I2C write, the backplane frequency check, the EEPROM write and the board description (`0x3958c`, `0x3a3a4`, `0x3a64c`, `0x3a7dc`) |
| `pk_aq` | the BASEIO PROM load and the hub, frequency and CPU passes (`0x47c9c`, `0x482f0`, `0x484c0`, `0x48634`, `0x4899c`, `0x48b08`, `0x491e8`, `0x492d0`) |
| `pk_ar` | the module NIC, router and console passes (`0x4966c`-`0x4add4`, eleven routines) |
| `pk_as` | the node's configuration build (`0x4bccc`) |
| `pk_at` | 30 functions no slice runs: the reset-time diagnostic marks, the cache line readers and tag writers, the check-bit, bit-count and gcd helpers, and the stack, global-pointer, return-address and floating-point scratch accessors (`0x2174`, `0x3af0`-`0x40b0`) |
| `pk_au` | the floating-point register readers `0x40bc`-`0x4110` and the CP0 readers `0x414c`-`0x4204` that slice 6 does not run (thirty routines of two or three instructions, SGI's own in assembly) |
| `pk_av` | the coprocessor-0 move tables no slice runs: readers 25 to 29 and 31, writers 1 to 23 and the writer dispatcher (`0x420c`-`0x423c`, `0x4244`, `0x4274`-`0x4324`; 30 functions of two words each, bar the dispatcher) |
| `pk_aw` | the CP0 and FP register accessors slice 6 does not run: `dmtc0` of `$24` to `$31` (`0x432c`-`0x4364`), the `dmfc1` dispatcher (`0x436c`) and its table entries for `$f1` to `$f21` (`0x439c`-`0x443c`), SGI's instructions in assembly (30 routines) |
| `pk_ax` | the floating-point register accessors slice 6 does not run: `dmfc1` of `$f22` to `$f31` and `dmtc1` of `$f1` to `$f19`, and the dispatcher that jumps into the `dmtc1` table by index (`0x4444`-`0x4554`, twenty-nine routines of 8 bytes and one of 48), SGI's instructions in assembly because Rust leaves the move out of the delay slot and comes out 12 bytes |
| `pk_ay` | 30 functions slice 6 does not run: the FP-register setters, register spills and parks, reset-path steps and fill (`0x455c`-`0x45b4`, `0x45cc`, `0x45e0`, `0x46d4`-`0x4848`, `0x4cb0`, `0x4ed0`, `0x4fa4`, `0x50c8`-`0x513c`, `0x54d8`, `0x5598`, `0x5634`, `0x57ec`) |
| `pk_main` | `0x58c3c`-`0x5a7a0`: the main routine, which spans `pk_m` and `pk_n` (see below) |

The ranges are the functions stock executes from reset to the end of the banner line (`pk_o` and `pk_p` hold what the later slices add). A function is
rebuilt whole, including paths that run never or only later.

## Packed image

`../../tools/pack/ip27pack.py HYBRID.bin unpack/ip27unpack.elf pinned.txt PACKED.bin --map PACKED.map` turns the hybrid into an
image whose PROM unpacks itself: SGI's routine at `0x5668`, which copies flash to RAM at `Copying PROM code to memory`, becomes a
jump to `unpack/` (an LZMA decoder, `no_std` Rust, 5.2 KB, built by `unpack/build.sh OUT`). The unpacker rebuilds the same
`0xdde00` bytes in RAM from raw pieces (`0` to `0x5b000`, which runs before the copy, the base I/O PROM's gzip stream, `0xdd000` on)
and two LZMA streams for the rest. The streams are stored in the flash between `0x5b000` and `0xdd000` that the copy leaves idle,
around `pinned.txt`: the ranges the PROM reads as data or runs from there before the copy. Design and numbers:
[ip27-compressed-prom](../../docs/designs/ip27-compressed-prom.md). `tools/pack/test_ip27pack.py` runs the unpacker in Unicorn
(`IP27UNPACK_ELF`). Compare a packed run with the stock captures as above, with `--ours-image PACKED.bin` and `packed.d/` added to
the divergence list; `tools/copycheck.py TRACE HYBRID FLASH PACKED.map` checks the RAM copy against the hybrid.

## Status

208 of the 208 functions the stock run executes from reset to the first line of the banner are rebuilt
(`python3 -I tools/modmap.py`): the hybrid image makes the same 264,171 compared requests and the same
80 console bytes as stock on QEMU's `origin200` with one processor, and
the same RAM stores apart from those through sp (a function's own frame) and the pointer stores `divergences.d/` declares.
Slice 2 (to the end of the copy) has 258 executed functions, all rebuilt (the last eight, the memory pattern tests and the routines that drive them, are `pk_q`).
Hand assembly stands where the timed waits need SGI's instruction count: `0x2826c`, `0x28290`, `0x2b948` and `0x5a908`.
The reader at `0x3a980` is hand assembly, because Rust's frame was 16 bytes over. `ip27prom.code.json` (the sgi-prom code file,
`promkit code`) and `modules.json` (`tools/modmap.py --json`) describe the functions and packages.

Slice 3 (to `Discovering local IO`, 335 executed functions) and slice 4 (to the NUMAlink discovery, 347) are all rebuilt, and so is the start-up
sequence at `0x514c4` that runs through all of slice 5 (`pk_y`, 8,660 bytes: the file used to list it as two functions, `0x514c4` and `0x5289c`, but the second
is the middle of a loop in the first). Slice 5 (to `Checking partitioning information`, 376 executed functions) has 375 rebuilt and 1 left (`0x4bccc`). The start-up routine `0x4def0` and its out-of-line tail `0x4e640` are one function, as `0x514c4` and `0x5289c` were.
Slice 6 (to the CPU PROM's last line, `Loading BASEIO prom` and its `DONE`, 433 executed functions, [notes](slices.d/s6.txt)) has all 433 rebuilt (`python3 -I tools/modmap.py --unrebuilt s6` lists none); the last 30 (packages `an` to `as`) are SGI's instruction sequences in assembly that assemble to SGI's bytes, not Rust. Outside the slices, package `au` rebuilds thirty of the readers slice 6 never runs; the differential harness covers each ([spec](../../docs/research/specs/spec-ip27prom-au.md)). After that line the base I/O PROM,
Slice 6 (to the CPU PROM's last line, `Loading BASEIO prom` and its `DONE`, 433 executed functions, [notes](slices.d/s6.txt)) has all 433 rebuilt (`python3 -I tools/modmap.py --unrebuilt s6` lists none); the last 30 (packages `an` to `as`) are SGI's instruction sequences in assembly that assemble to SGI's bytes, not Rust. The 30 coprocessor-0 move-table functions at `0x420c`-`0x4324` (`pk_av`) are rebuilt too, as assembly equal to SGI's bytes, though no slice runs them: the differential harness drives each ([spec](../../docs/research/specs/spec-ip27prom-av.md)). After that line the base I/O PROM,
Slice 6 (to the CPU PROM's last line, `Loading BASEIO prom` and its `DONE`, 433 executed functions, [notes](slices.d/s6.txt)) has all 433 rebuilt (`python3 -I tools/modmap.py --unrebuilt s6` lists none); the last 30 (packages `an` to `as`) are SGI's instruction sequences in assembly that assemble to SGI's bytes, not Rust. Of the functions slice 6 does not run, 30 more are rebuilt (`pk_ay`, 2,128 bytes: 28 are SGI's instructions in assembly and equal SGI's bytes, 0x45e0 and 0x47a8 are Rust); none runs in a stock capture, so the harness alone checks them ([spec](../../docs/research/specs/spec-ip27prom-ay.md)). After that line the base I/O PROM,
a separate image the CPU PROM loads and runs, prints the menu; its rebuild is [ip27/baseio](../baseio/README.md).
`ovf_layout.py` and `pre_copy.txt` follow the longest capture: a function that a slice runs after the copy may not sit in the flash tail. The list follows slice 6.
Free flash is nearly spent. `ovf_layout.py` places 60,356 bytes of overflow after the copy in 70,728 free bytes below the copy's end, and the 9,764 left are in holes of 472 bytes at most.
A function too big for any hole goes in pieces: a main piece in its own range and helpers (`.text.ovf.fn_<offset>.<word>`) of at most 472 bytes. `0x4d8a8` is built that way, a main piece of 1,104 bytes and a helper of 168, and `0x4def0` has two helpers of 32 and 144 beside its 2,440-byte main piece
(its Rust inlined whole is 1,316 bytes against SGI's 1,128, and no hole that size is left once the other overflow functions are placed). A smaller opt-level does not help (`z` saves 1.1 percent of the overflow code and breaks the link).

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
