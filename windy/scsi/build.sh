#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr),
# the kits unpacked in /w/kits by tools/toolchain/extract.sh, and this repository
# checked out at /w/shoji. Builds /w/out/wdhpc3.sys and checks its shape.
set -eu
S=/w/shoji
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT CARGO_TARGET_DIR=/w/target-nt
cd $S/windy
cargo rustc -p windy-scsi --release --target $S/tools/toolchain/rust-driver/mipsel-nt-coff.json \
  -Zbuild-std=core -Zjson-target-spec -- --emit obj
cp "$(find /w/target-nt -name "windy_scsi-*.o" -printf "%T@ %p\n" | sort -n | tail -1 | cut -d" " -f2)" $OUT/wdhpc3.obj

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:scsiport.lib -machine:mips -def:scsiport.def
wine $LINKDIR/LINK32.EXE -out:wdhpc3.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none wdhpc3.obj scsiport.lib
python3 -I $S/windy/scsi/check-image.py wdhpc3.sys
