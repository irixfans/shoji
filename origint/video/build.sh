#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr), the kits
# unpacked in /w/kits by tools/toolchain/extract.sh, and this repository mounted at /src. Builds
# /w/out/video/originfb.sys and checks its shape. It reuses windy's memory routines and image check.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/video
# the import definitions come from nt-bindings' build script, which cargo skips on a rebuild: keep them
DEF=/w/out/video-def
rm -rf "$OUT" /w/farm
mkdir -p "$OUT" "$DEF"
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$DEF CARGO_TARGET_DIR=/w/target-nt-origint
cd $S/origint
cargo rustc -p origint-video --release --target $S/tools/toolchain/rust-driver/mipsel-nt-coff.json \
  -Zbuild-std=core -Zjson-target-spec -- --emit obj
cp "$(find /w/target-nt-origint -name "origint_video-*.o" -printf "%T@ %p\n" | sort -n | tail -1 | cut -d" " -f2)" $OUT/originfb.obj

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:videoprt.lib -machine:mips -def:$DEF/videoport.def
wine $LINKDIR/LINK32.EXE -out:originfb.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none originfb.obj videoprt.lib
python3 -I $S/tools/toolchain/fixpe.py originfb.sys
python3 -I $S/windy/video/check-image.py originfb.sys \
  --allow videoprt.sys:VideoPortInitialize,VideoPortGetBusData,VideoPortGetAccessRanges,VideoPortGetDeviceBase,VideoPortMapMemory,VideoPortUnmapMemory,VideoPortReadRegisterUshort,VideoPortWriteRegisterUshort,VideoPortReadRegisterUchar,VideoPortWriteRegisterUchar,VideoPortReadRegisterUlong,VideoPortWriteRegisterUlong
