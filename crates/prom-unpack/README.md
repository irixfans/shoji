# prom-unpack

Shared `no_std` PROM unpacker core for every MIPS SGI family in shoji: Indy (`ip24`), Indigo2 (`ip22`), O2 (`ip32`),
Octane (`ip30`), Origin 200 / Origin 2000 / Onyx2 (`ip27`), and Origin 300 / Fuel / Tezro / Onyx 350 (`ip35`), across
R4000, R5000, and R10000/R12000/R14000/R16000 in both big-endian and little-endian byte orders.

## What it provides

- `mips_asm::shjp_decode_mips` (2,840 B): hand-written endian-neutral MIPS III/IV assembly decoder supporting both
  plain LZMA1 (`lc=1, lp=2, pb=2`, mode byte `0x00`) and SHJP v1 (mode byte `0x01`: 256-byte MIPS opcode operand
  context table, optional 64-byte previous-opcode byte-0 table, relative far-distance slots 44..62, 1/16 or 1/32
  adaptation rate, preset dictionaries, power-of-two ring buffers, flash lane-XOR swizzling `0/3/7`, and a 4 KiB
  progress callback).
- `mips_asm::shjp_jbig_mips` (572 B, feature `jbig`): 10-pixel causal 2D-context 1-bit bitmap decoder sharing the same
  11-bit range coder.
- `mips_asm::shjp_chime_mips` (516 B, feature `chime`): sign-reflected 4-bit ADPCM dual-context audio decoder sharing
  the same 11-bit range coder.
- `decode_ref`, `jbig_decode_ref`, `chime_decode_ref`: host-testable `no_std` Rust reference decoders matching the MIPS
  assembly bit-for-bit.

The big-endian and little-endian MIPS assembly builds emit identical 32-bit instruction words (byte-swapped) with zero
`.rodata`, `.data`, or `.bss` sections. When `lane_xor` is non-zero (`3` or `7`), `in_ptr` and the mapped input buffer
must be `(lane_xor + 1)`-byte aligned and padded to a `(lane_xor + 1)`-byte multiple so `ptr ^ lane_xor` stays in bounds.

## Sources

Written from scratch for shoji against the MIPS III/IV ISA manuals and standard LZMA1/JBIG range-coder arithmetic.
Contains no third-party or SGI code.

## Build and test

Host unit tests and lint:

```sh
cargo test --locked -p prom-unpack
cargo clippy --locked -p prom-unpack --all-targets -- -D warnings
```

MIPS32 and MIPS64 cross-builds and Unicorn parity tests run inside the toolchain container (and in `build-all.sh`'s
`tooling` step) across `mips-r4000`, `mipsel-r4000`, `mips64-r10000`, and `mips64el-r10000`:

```sh
sh tools/pack/build-prom-unpack-harness.sh OUT
PROM_UNPACK_DIR=OUT SHOJI_PACK_BIN=SHJP python3 -m unittest -v tools/pack/test_prom_unpack.py
```
