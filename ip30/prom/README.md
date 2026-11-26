# IP30 PROM rebuild

SGI's Octane and Octane2 PROM (4.17, from the IRIX 6.5.30 media, big-endian R10000 family), rebuilt in Rust a function at a time
and checked against the stock image by what it does to the machine on QEMU's `octane`. The method is the IP27 and IP35 rebuilds'
([origint/prom](../../origint/prom/README.md), [ip35/prom](../../ip35/prom/README.md), [the PROM pipeline
design](../../docs/designs/prom-rust-pipeline.md)); the first step of the ladder in [authentic
firmware](../../docs/designs/authentic-firmware.md). No SGI code or data is in this repository: images come from the user.

The image is one flat 879,312-byte segment (`promkit unpack` of `IP30prom.bin`, sha256 `ee4722ca...`) that runs from flash at
physical `0x1fc00000`: the reset block through the reset-vector alias (`0xffffffffbfc00000`), everything after it through the cached
alias (`0xffffffff9fc00000`). It holds two stages that each begin with a table of 8-byte `j` slots:

| Range | What |
|---|---|
| `0x00000`-`0x18758` | the boot stage: vector table (`0x0`-`0x3c0`), reset code, the register self-tests, 448 functions (100,188 bytes) |
| `0x18758`-`0x23efe` | the boot stage's data: strings, pointer tables, a 49,154-byte run of `0xff` from `0x23efe` |
| `0x30000`-`0x30100` | the main PROM's header (`PROM`, version, length `0xa69d0`, a word at `0x3000c` that is not a plain sum of the body) and its own vector table (`0x30100`-`0x304e8`) |
| `0x30100`-`0x921c0` | the main PROM's code: 1,318 functions (401,600 bytes) |
| `0x921c0`-`0xd6ad0` | the main PROM's data: strings, the variable table, tables of pointers |

| Path | What |
|---|---|
| `src/pk_*.rs` | one module per work package: a flash range each (below) |
| `functions.txt` | offset, size and neutral name of every function, from `tools/pack/funcmap.py --code ... --slots ...` with `hand.txt` |
| `hand.txt` | the starts set by hand: each vector table's slots where the target changes |
| `build.sh` | builds `ip30prom.elf` in the toolchain image; the target is the IP27 rebuild's |
| `../../tools/pack/overlay.py --profile ip30` | lays the ELF's functions over the user's unpacked segment |
| `../../tools/pack/modmap.py ip30/prom` | what a slice executes and how much of it is rebuilt |
| `../../tools/compare` | captures a run on QEMU's `octane` (`scenario.py --machine octane`) and compares two traces (`promtrace.py --machine octane`) |
| `../../tools/ip27prom-diff` | the Unicorn differential harness (`run.py --machine ip30`, `scenarios_ip30.py`) |

```sh
promkit unpack IP30prom.bin --out UNPACK           # sgi-retools; 4.17 is sha256 ee4722ca...
ip30/prom/build.sh OUT                             # OUT/ip30prom.elf
python3 tools/pack/overlay.py --profile ip30 UNPACK/segments/image.bin OUT/ip30prom.elf ip30/prom/functions.txt hybrid.bin
python3 tools/compare/scenario.py --origami LAUNCHER --qemu QEMU --machine octane --firmware hybrid.bin \
    --out CAPTURE --limit 20000000 --tb --ram --stop-text 'reinitializing.'
python3 tools/compare/promtrace.py --machine octane diff STOCK_TRACE CAPTURE/trace.jsonl --allow ip30/prom/divergences.d/*.txt
```

`scenario.py` needs the pc-trace plugin of Launcher's an earlier change plus `dev foldcache` and `dev timer`, the folds the IP35 capture
added ([patch](../../docs/notebooks/prom/ip35-slice1/pc-trace-ip35.patch)); both live in a private Launcher worktree until they are proposed.
The Octane launch takes any image through `--firmware`, so no launcher change is needed.

## Work packages

| Module | Flash range |
|---|---|
| `pk_a` | the reset vector (`0x0`), its Status test (`0x3c0`) and the three cache-size readers (`0x16ec0`, `0x16ee0`, `0x16f04`) |

## Rules a rebuilt function lives by

As in [IP27](../../origint/prom/README.md): `#[inline(never)]`, export name `rb_fn_<offset>`, section `.text.fn_<offset>` (`.text.k1.fn_<offset>`
for the reset alias), SGI's frame size, SGI's instruction count where a timed wait counts them, calls to other functions through `extern`
`fn_<offset>`. Boot-stage code runs with no stack and passes state in registers SGI's callers expect to survive (the walking-one tests keep
the return address in `k1`), so it is hand assembly with named constants, as IP27's reset code is. Not carried over: the byte-sum fix-up (no
sum of the image is known) and the flash-tail overflow functions (see below).

## Flash budget

The image takes 879,312 bytes of QEMU's 1 MiB flash (`0x100000`), leaving 169,264 after it and 49,154 inside it (the `0xff` run at `0x23efe`).
The owner's boot badge ([prom-boot-art](../../docs/designs/prom-boot-art.md)) is 0.75 to 2.8 KB of art data plus about 0.5 KB of code, and goes in
that tail behind the boot-art build switch, off in the comparison build. Nothing of it is drawn.

## Not known yet

- Whether the main PROM checks its own header's word at `0x3000c` or its body, and over which bytes: it is not the plain word or byte sum of
  the body, the segment or the whole image, so a rebuilt image may need the word recomputed. A rebuilt image that boots shows it unchecked.
- The flash that is free. QEMU's `octane` has 1 MiB (`0x100000`), leaving 169,264 bytes after the image; the fitted part is not identified
  (the Bridge supports up to 4 MiB). `build.rs` refuses overflow code until the free flash and the PROM's own reads of it are measured.
- Whether the PROM copies itself to RAM. Its first 2,000,000 instructions run from flash only (the early probe's blocks), and nothing later is captured yet.
