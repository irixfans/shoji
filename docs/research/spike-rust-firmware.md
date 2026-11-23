# Spike: no_std Rust firmware for a little-endian O2

Status: throwaway spike, not reviewed. It answers one question for shoji's Rust
rebuild of the O2 PROM: can we build bare-metal Rust for a little-endian R5000
in MIPS IV with the 32-bit o32 ABI, link it at the reset vector, and run it on
QEMU's O2 model from the [little-endian spike](spike-o2-little-endian-qemu.md)?
It says nothing about real hardware.

Ratings: **observed** means a command in this spike produced it; **inferred**
follows from observations or from reading code or specs; **unknown** is open.

## Result

Yes. A 1816-byte raw flash image built with a custom Rust target boots at
`0xbfc00000` on the `o2` machine as a little-endian R5000 (and R10000),
reads the CRIME ID with a doubleword load, and prints this on the MACE UART
(**observed**):

```
shoji hello CRIME=00000000000000b1\r\n
```

Config0 was stored to RAM and read back as `0x355166f2` on the R5000 (matches
the earlier spike's R5000 value) and `0x6c192603` on the R10000 (**observed**).
The CRIME ID is `0xb1`, the same as in the earlier spike (**observed**).

Code is in the shoji repository, branch `spike/rust-fw-hello`, head
`7eff4743d11a140c4b4b8ac1fc654603e075b165`, under `windo2/rust-hello/`. No pull
request. Two commits, 301 lines of source and tooling plus a 26-line
Containerfile; `src/main.rs` is 127 lines.

## Target choice

The stock `mipsel-unknown-none` target is MIPS32r2, not MIPS IV (**observed**:
its printed spec says `cpu: mips32r2`, features `+mips32r2,+soft-float,
+noabicalls`, data layout `e-m:m-p:32:32-i8:8:32-i16:16:32-i64:64-n32-S64`).
A small probe crate built for it emitted `mul`, `seb`, `rotrv` and `clz`
(**observed**), which are MIPS32 instructions and not in an R5000
(**inferred** from the instruction set; I did not look up a manual page to cite). So the stock target is unusable for the real CPU.

QEMU does not catch this (**observed**): a stock-target build of the hello
image, with an extra runtime multiply that compiles to `mul`, ran on QEMU's
R5000 model and printed the same product (`dd482d52`) as the MIPS IV build. The
QEMU model's instruction flags say MIPS IV (`insn_flags = CPU_MIPS4` in
`target/mips/cpu-defs.c.inc`), yet it accepted `mul`. Conclusion
(**inferred**): QEMU cannot be the check that generated code stays inside MIPS
IV. That has to be a static check of the emitted mnemonics.

Custom target `windo2/rust-hello/mipsel-r5000-none.json`:

| Field | Value | Why |
|---|---|---|
| `llvm-target` | `mipsel-unknown-none` | little-endian |
| `cpu` | `mips4` | R5000 is MIPS IV; LLVM then emits `movz`/`movn` for selects (**observed** in the probe; the `mips3` build branches instead) |
| `features` | `+mips4,-gp64,+soft-float,+noabicalls` | see below |
| `llvm-abiname` | `o32` | 32-bit o32 ABI |
| `panic-strategy` | `abort`, `relocation-model: static` | firmware, no unwinding or PIC |

`-gp64` matters. With `+mips4` alone LLVM turns on 64-bit general registers
and, in o32 mode, uses them for `i64`: it emitted `daddu`, `dmult` and `ld`/`sd`
for plain `u64` code and passed a `u64` argument in one register
(`sd $5, 0($1)` for a `u64` in `$5`) (**observed**). The o32 convention puts a
`u64` in an even/odd register pair (`$6`/`$7`), so that code only works if every
caller was compiled by the same LLVM, and it would not interoperate with C or
an NT loader (**inferred**). With `-gp64` the same probe produces the standard
pair (`sw $7,4($4)` / `sw $6,0($4)`, `lw`/`lw` for a volatile `u64` load)
(**observed**), still keeps `movz`/`movn` (**observed**), and leaves the 64-bit
accesses to inline assembly. I chose that.

Side effect (**observed**): with `-gp64` the ELF header says
`EF_MIPS_ARCH_2`, not `ARCH_4`, and `llvm-objdump` shows the doubleword
instructions as `<unknown>` unless given `--mcpu=mips4 --mattr=+mips4,+gp64`.
Nothing reads that flag for a raw flash image.

### MIPS IV code generation, little-endian o32

Works, with one caveat on what was proved.

- **observed:** the probe built for `mips4` (gp32) emits `movz` and `movn` and
  none of `mul`, `clz`, `seb`, `rotrv`; the `mips3` build emits neither
  `movz`/`movn` nor the MIPS32 set. The probe covered selects, 32x32 and 64x64
  multiplies, rotates, sign extension, soft float and `fetch_add` atomics
  (`ll`/`sc`/`sync`).
- **observed:** every mnemonic in the final firmware is MIPS I to III: `addiu`,
  `lui`, `lbu`, `sb`, `sw`, `andi`, `ori`, `or`, `addu`, `sll`, `srlv`, `sltiu`,
  `beqz`, `bne`, `j`, `nop`, `mfc0`, `mtc0`, plus `ld`, `sd`, `dsll32`, `dsrl32`,
  `dsra32` from the inline assembly. The hello program contains no `movz` or
  `movn`, so the running image does not itself exercise a MIPS IV-only
  instruction.
- **unknown:** that `movz`/`movn` run correctly on QEMU's R5000. The probe was
  assembled and inspected, not executed.
- **unknown:** MIPS IV extras (`prefetch`, indexed floating-point loads, `madd`
  style fused ops). The target is soft-float, so none were generated.

## Container

`windo2/rust-hello/Containerfile`, tagged `localhost/shoji-rust-fw`. It pins the
nightly `nightly-2026-10-27` (rustc 1.101.0-nightly, `16d1ffac1`, 2026-10-26)
and rustup 1.29.2 with the same checksum as Launcher's Iris image
(`tools/build-env/Containerfile.iris`), on the same forge `debian:bookworm-slim`
base, and adds the `rust-src` and `llvm-tools` components.

What I looked at before writing it, and why a new file:

- Launcher's `localhost/origami-iris-build` image has that exact compiler but
  minimal-profile components only (cargo, clippy, rustfmt, `rust-std` for x86-64
  Linux). **observed** with `rustup component list --installed`. No `rust-src`
  (needed to build `core` for a target with no prebuilt standard library) and
  no `llvm-objcopy`. It is also 2.3 GB of GUI and audio libraries this does not
  need. Reusing it would mean installing components at run time into a
  throwaway container layer, so I made a small image with the same pin instead.
- `rust-irix` on the forge ports `std` to IRIX (N32, MIPS IV,
  big-endian) and ships a JSON target for `-Z build-std`. **observed** from its
  README and tree: it has no `no_std` or little-endian work and no container
  file. The one thing it shows is the same pattern, a JSON target plus
  `-Z build-std` on a pinned nightly, which this spike also uses.

Run through `tools/container-engine`, `--memory 8g`. Nothing is installed on the
host.

## Commands

Build the QEMU tree (done once, 3 min 55 s, produced `build-fast`):

```
tools/launcher worktree new rust-fw-hello
git -C <qemu worktree> reset --hard ce31f398f2a      # sgi-origami-o2-le-spike head
tools/launcher build qemu --src <qemu worktree>
```

Build the firmware (builds the image if needed, runs cargo in it, writes
`flash.elf` and `flash.bin` to OUT):

```
CONTAINER_ENGINE=<origami>/tools/container-engine \
  windo2/rust-hello/build.sh OUT
```

That is `cargo build --release` with `build-std = ["core", "compiler_builtins"]`
and `json-target-spec = true` (in `.cargo/config.toml`), a build script adding
`-Tlink.ld`, then `llvm-objcopy -O binary`. The first build downloads 13 crates
from crates.io, because cargo resolves the whole standard-library workspace
even though only `core` and `compiler_builtins` are built (**observed**).

Run, as a little-endian R5000 and then an R10000:

```
windo2/rust-hello/run-qemu.py <qemu worktree>/build-fast/qemu-system-mips64 OUT/flash.bin R5000
windo2/rust-hello/run-qemu.py <qemu worktree>/build-fast/qemu-system-mips64 OUT/flash.bin R10000
```

which starts QEMU with the earlier spike's options and then reads RAM over the
qtest protocol:

```
-M o2,register-test-profile=on,password-clear-input=0,rom-image=OUT/flash.bin,
   rom-size=524288,rom-offset=0,rom-pad-byte=238,x-little-endian=on
-cpu R5000,r5000-ec=3,r5000-ep=5 | -cpu R10000   -m 64M -nodefaults -serial file:...
```

Output (**observed**):

```
cpu=R5000 Config0=0x355166f2 ram[0x3008]=0x00000000000000b1
serial: b'shoji hello CRIME=00000000000000b1\r\n'
cpu=R10000 Config0=0x6c192603 ram[0x3008]=0x00000000000000b1
serial: b'shoji hello CRIME=00000000000000b1\r\n'
```

`ram[0x3008]` is the CRIME ID the firmware stored back with `sd`, so the
doubleword store is exercised as well as the load. I ran the built binary
directly on the host, not through `tools/launcher run`: the register-test
profile refuses to start without qtest (`register-test-profile requires
QTest`). I did not try `tools/launcher run prom`; it is driven by the machine
catalogue and I did not check whether it can pass these options.

## Image

- `flash.bin`: **1816 bytes**, raw, from `0xbfc00000` (sha256
  `df0af547...2146f`). Sections: reset code 24, exception vector 12, text 708,
  rodata 63, an 8-byte unused `.got`; zero fill up to the vector at `0x380`.
- The first word is `00 68 80 40` (little-endian `mtc0 $zero, $13`), and the
  ELF entry is `0xbfc00000` (**observed**). QEMU pads the image to the 512 KiB
  part with `rom-pad-byte`; I did not pad it myself.
- The image is little-endian byte for byte, as the earlier spike found the CPU
  expects.
- `link.ld` asserts no `.data` or `.bss`, so nothing in RAM needs initialising
  (**observed**: the link passes).

## Inline assembly needed

Rust `asm!` for MIPS is nightly-only (`#![feature(asm_experimental_arch)]`).
Needed, all in `src/main.rs`:

- `ld64`: `ld` into a temporary, then `dsra32` for the high word and `sll` for
  the low word, returned as two `u32`s. Used for the CRIME ID.
- `sd64`: `dsll32`, `dsll32`+`dsrl32`, `or`, then `sd`. Used to clear MACE's
  ring base and to store the ID to RAM.
- `mfc0 $16` for Config0 (also `$13`, `$14` in the exception stub).
- `global_asm!` for the reset stub (clear Cause, Status = BEV with ERL clear,
  `$sp = 0xa0400000`, jump to Rust) and a stub at `0xbfc00380`, the BEV general
  exception vector.

Each doubleword block is wrapped in `.set push` / `.set noat` / `.set mips3` /
`.set pop`; the assembler needs the ISA raised because the target runs with
32-bit registers. It also assembles under the stock MIPS32r2 target
(**observed**, the stock-target build above).

A plain `read_volatile::<u64>` is not enough: with `-gp64` it becomes two
32-bit loads (**observed**), which a CRIME register would not accept
(**inferred** from the earlier spike's finding that CRIME takes aligned
doubleword accesses only).

## Things that cost time, and what blocks a full firmware

1. **MACE holds the UARTs in reset.** The first run hung in the UART status poll
   (`pc` stuck in the loop; status reads 0). The model returns 0 and drops writes
   while MACE ring-base bit 0 is set, which is its state at reset. The firmware
   must write 0 to `0xbf310000` with `sd` first (**observed**; the earlier
   spike's probe list does the same). That this is what real hardware does is
   **inferred** from the model, not checked.
2. **`qtest` `readl`/`readq` return values in the host QEMU binary's byte order**
   (big-endian for `qemu-system-mips64`). The first run showed Config0 as
   `0xf2665135`. `run-qemu.py` uses `read ADDR LEN` and decodes little-endian
   (**observed**).
3. **No RAM set-up.** QEMU hands the firmware working RAM at reset. Real
   hardware needs the memory controller, caches and any scrub done first, and
   the stack and result writes here assume that has happened. Unknown for the
   real O2; this is the largest gap between the spike and a PROM.
4. **The stack is set up but unused.** `sp` is `0xa0400000` (**observed** in a
   register dump during the first run), but the optimised `fw_main` is a leaf and
   never touches the stack (**observed** in the disassembly), so stack use is
   unproven.
5. **The exception stub is untested.** It prints Cause and EPC and spins, but
   nothing in the run raised an exception.
6. **ABI at the C boundary.** NT's loaders will call firmware through ARC
   function pointers using o32 with 32-bit arguments; the `-gp64` choice keeps
   64-bit arguments in pairs, which is what that needs (**inferred**). Not
   tested against any C caller.
7. **Floating point.** The target is soft-float. The R5000 has an FPU; whether
   firmware needs it is open.
8. **Product profile.** Everything here ran in the register-test profile. The
   earlier spike could not get its big-endian reference to run in the product
   profile and did not diagnose it, so the full-profile behaviour is
   **unknown**.
9. **Build needs network and a nightly.** `-Z build-std` and the JSON-target
   switch are unstable, so the compiler is pinned, and the first cargo run
   fetches crates from crates.io. For a reproducible, offline build we would
   vendor the standard-library lock file's crates or cache them in the image
   (not done).
10. **QEMU cannot police the ISA** (above), so a MIPS IV conformance check would
    need to be a static scan of mnemonics, not a test run.

None of these is a blocker for building firmware in Rust: the toolchain, target,
reset-vector link, doubleword access and UART output all work. The real blockers
are hardware set-up (item 3) and the unproven bits (4, 5, 6, 8).

## What I reused and what was missing

- Reused: Iris image's compiler pin and rustup checksum (extended, not reused as
  is, see Container); the earlier spike's machine options, flash geometry and
  UART register layout (`0xbf390000`, registers 256 bytes apart, status at
  `+0x500`, bit 5 means transmitter empty); `tools/container-engine`; the
  worktree, build and scratch tools.
- Looked at and not needed: Launcher's `tools/promgen-unpack` and
  `tools/prom-banner`, and `iris-prom` in the Iris repository. They unpack and
  inspect SGI's PROM container format; our image is a raw binary at the flash
  base with no container, so there was nothing to pack or decode. I only listed
  their files and read the head of `promgen-unpack`, not their code, so I did not
  check whether they have anything for building a flash image. They would matter
  if shoji later wants to compare against the stock PROM's segments.
- Toolchest's `docs/kernel/research/arcs-net-spike/link.ld`: a short big-endian
  standalone link at `0x80002000` with `ENTRY`, `.text`/`.rodata`/`.data`/`.bss`.
  I used the same plain shape and added a `MEMORY` flash region, fixed vector
  addresses and the no-RAM-data assertion.
- Missing: no existing little-endian MIPS IV Rust target, no `no_std` MIPS
  container, and no way to run a flash image on the `o2` register-test profile
  outside a C qtest; `run-qemu.py` fills that last gap and speaks the qtest
  protocol directly, so no QEMU change was made. The QEMU worktree holds only the
  earlier spike's commit and its build output.
