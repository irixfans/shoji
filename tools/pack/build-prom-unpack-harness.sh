#!/bin/sh
# Build a minimal no_std MIPS harness linking crates/prom-unpack across O32 and N64 (BE and LE)
# into OUTDIR ({mips,mipsel}-r4000.{bin,syms} and {mips64,mips64el}-r10000.{bin,syms}).
set -eu
out=$(mkdir -p "$1" && cd "$1" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
mkdir -p "$out/h/src"
cat > "$out/h/Cargo.toml" <<EOF
[package]
name = "prom-unpack-harness"
version = "0.0.0"
edition = "2024"
[dependencies]
prom-unpack = { path = "$root/crates/prom-unpack" }
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
EOF
cat > "$out/h/src/main.rs" <<'EOF'
#![no_std]
#![no_main]
use prom_unpack::{ChimeArgs, DecodeArgs, JbigArgs, mips_asm};
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.entry")]
pub unsafe extern "C" fn entry_decode(a: *const DecodeArgs) -> i32 { unsafe { mips_asm::shjp_decode_mips(a) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn entry_jbig(a: *const JbigArgs) -> i32 { unsafe { mips_asm::shjp_jbig_mips(a) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn entry_chime(a: *const ChimeArgs) -> i32 { unsafe { mips_asm::shjp_chime_mips(a) } }
EOF
cat > "$out/h/link.ld" <<'EOF'
ENTRY(entry_decode)
SECTIONS {
  .text 0x80010000 : { KEEP(*(.text.entry)) *(.text .text.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.MIPS.options) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
EOF
sysroot=$(rustc --print sysroot)
objcopy="$sysroot/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-objcopy"
nm="$sysroot/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-nm"
for spec in \
  "mips-r4000:$root/ip22/prom/targets/mips-r4000-none.json" \
  "mipsel-r4000:$root/ip22/prom/targets/mipsel-r4000-none.json" \
  "mips64-r10000:$root/ip27/prom/targets/mips64-r10000-none.json" \
  "mips64el-r10000:$root/ip27/prom/targets/mips64el-r10000-none.json"; do
  name=${spec%%:*}
  tjson=${spec#*:}
  RUSTFLAGS="-D warnings -C link-arg=-T$out/h/link.ld -C link-arg=--gc-sections" \
    CARGO_TARGET_DIR="$out/target-$name" cargo build --manifest-path "$out/h/Cargo.toml" \
    --release --target "$tjson" -Zbuild-std=core -Zjson-target-spec
  elf="$out/target-$name/$(basename "$tjson" .json)/release/prom-unpack-harness"
  "$objcopy" -O binary "$elf" "$out/$name.bin"
  "$nm" -S --numeric-sort "$elf" | grep -E "shjp_|entry_" > "$out/$name.syms"
done
