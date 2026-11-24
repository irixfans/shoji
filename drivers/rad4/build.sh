#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr), the kits unpacked in
# /w/kits by tools/toolchain/extract.sh, and this repository mounted at /src. Builds /w/out/rad4.sys and checks
# its shape with the shared VideoPort image check.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/rad4
DEF=/w/out/rad4-def
rm -rf "$OUT" /w/farm
mkdir -p "$OUT" "$DEF"
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$DEF CARGO_TARGET_DIR=/w/target-nt-rad4
sh $S/tools/toolchain/driver-objs.sh drivers rad4-drv $OUT/rad4-build

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:videoprt.lib -machine:mips -def:$DEF/videoport.def
wine $LINKDIR/LINK32.EXE -out:rad4.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none rad4-build/objs/*.obj videoprt.lib
python3 -I $S/tools/toolchain/fixpe.py rad4.sys
python3 -I $S/tools/toolchain/check-videoport.py rad4.sys \
  --allow videoprt.sys:VideoPortInitialize,VideoPortGetBusData,VideoPortGetAccessRanges,VideoPortGetDeviceBase,VideoPortMapMemory,VideoPortUnmapMemory,VideoPortReadRegisterUlong,VideoPortWriteRegisterUlong
