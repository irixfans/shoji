# shoji-pack

Unified host PROM packer, optimal MIPS-aware SHJP/LZMA1 encoder, asset codec, and KKP-style bit-attribution profiler
for all SGI PROM families (`ip22`, `ip24`, `ip27`, `io6`, `ip30`, `ip32`, `ip35`). Zero external crate dependencies:
depends only on `crates/prom-unpack` and verifies every encoded stream round-trip against `prom-unpack`'s reference
decoder.

## Commands

```sh
shoji-pack machines
shoji-pack encode IN OUT [--preset DICT] [--fast|--elite] [--no-prev-op]
shoji-pack decode IN OUT --len N [--preset DICT]
shoji-pack profile IN [--elf FILE --base HEX] [--preset DICT] [--fast|--elite] [--top N]
shoji-pack pair-bench BE LE [--fast|--elite]
shoji-pack jbig IN OUT WIDTH HEIGHT ROW_BYTES
shoji-pack chime IN OUT [--base FILE]
```

- `encode` competes plain LZMA1 (`0x00`) against SHJP v1 (`0x01`) across operand classes, 2/4/8-class previous-opcode
  byte-0 tables, 1/16 and 1/32 adaptation rates, and far-delta distance thresholds using an exact suffix-tree + hash
  chain match finder, 16-wide beam parser, and backward probability gradients.
- `profile` attributes exact range-coder bits to each byte, word lane, ELF section, and ELF symbol.
- `pair-bench` measures cross-endian BE-to-LE sharing (`dict=BE`, `swap32`, `j/jal` target redirects, and `lui`+`lo16`
  address redirects).
- `jbig` and `chime` encode 1-bit bitmaps and 4-bit ADPCM waveforms for `prom-unpack`'s shared range coder.

## Build and test

```sh
cd tools/shoji-pack
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```
