#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr), the kits
# unpacked in /w/kits by tools/toolchain/extract.sh, and this repository mounted at /src.
# Builds /w/out/odsy.sys and checks its shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT
RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers odsy-drv $OUT/odsy-build

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:videoprt.lib -machine:mips -def:videoport.def
printf 'NAME hal.dll\nEXPORTS\nHalDisplayString\n' > hal.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
wine $LINKDIR/LINK32.EXE -out:odsy.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none odsy-build/objs/*.obj videoprt.lib hal.lib
# the display FIFO port takes doubleword stores
python3 -I $S/tools/toolchain/check-videoport.py odsy.sys --allow-sd \
  --allow videoprt.sys:VideoPortInitialize,VideoPortGetDeviceBase,VideoPortGetDeviceData,VideoPortGetRegistryParameters,VideoPortVerifyAccessRanges,VideoPortStallExecution \
  --allow hal.dll:HalDisplayString \
  --require VideoPortInitialize,VideoPortGetDeviceBase
