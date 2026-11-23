#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see ctr).
# Builds out/rustdrv.sys: rustc emits Microsoft MIPS COFF itself, LINK32 links it.
set -eu
cd /w
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
export CARGO_TARGET_DIR=/w/target-rust
rm -rf "$CARGO_TARGET_DIR"
(cd rust-driver && cargo rustc --release --target mipsel-nt-coff.json \
  -Zbuild-std=core -Zjson-target-spec -- --emit obj)
mkdir -p out
cp "$(find "$CARGO_TARGET_DIR" -name 'ntdrv*.o' | head -1)" out/rustdrv.obj
cp spike/src/ntoskrnl.def out/
cd out
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
# Our own import library: LINK32 2.42 lays out the DDK's ntoskrnl.lib import
# members 16 bytes apart, so the loader would stop after the first import.
wine LIB32.EXE -out:ntimports.lib -machine:mips -def:ntoskrnl.def
wine $LINKDIR/LINK32.EXE -out:rustdrv.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none rustdrv.obj ntimports.lib
python3 -I /w/spike/peinfo.py rustdrv.sys
python3 -I /w/spike/check-image.py rustdrv.sys
