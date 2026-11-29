#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr),
# the kits unpacked in /w/kits by tools/toolchain/extract.sh, and this repository
# mounted at /src. Builds /w/out/bcm570x.sys and checks its shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT CARGO_TARGET_DIR=/w/target-nt
RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers bcm570x-drv $OUT/bcm570x-build

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ndis.lib -machine:mips -def:ndis.def
# the HAL's exports: ntoskrnl.exe has no such names
printf 'NAME hal.dll\nEXPORTS\nKeStallExecutionProcessor\nHalGetBusData\nHalGetBusDataByOffset\nHalSetBusDataByOffset\nHalDisplayString\n' > hal.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
# the status lines go through DbgPrint, so the screen stays the video driver's
printf 'NAME ntoskrnl.exe\nEXPORTS\nDbgPrint\n' > ntoskrnl.def
wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:ntoskrnl.def
wine $LINKDIR/LINK32.EXE -out:bcm570x.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none bcm570x-build/objs/*.obj ndis.lib hal.lib ntoskrnl.lib
python3 -I $S/tools/toolchain/check-ndis.py bcm570x.sys --allow ndis.sys:NdisMAllocateMapRegisters,NdisMFreeMapRegisters --allow ntoskrnl.exe:DbgPrint --allow hal.dll:HalDisplayString,HalGetBusData,HalGetBusDataByOffset,HalSetBusDataByOffset
