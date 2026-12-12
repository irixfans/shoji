#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr),
# the kits unpacked in /w/kits by tools/toolchain/extract.sh, and this repository
# mounted at /src. Builds /w/out/seeq8003.sys and checks its shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT CARGO_TARGET_DIR=/w/target-nt
# one object per function, so let non-generic ip22hw functions inline into the driver (else core's fmt comes along)
RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers seeq8003-drv $OUT/seeq8003-build

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ndis.lib -machine:mips -def:ndis.def
# KeStallExecutionProcessor is the HAL's export: ntoskrnl.exe has no such name
printf 'NAME hal.dll\nEXPORTS\nKeStallExecutionProcessor\n' > hal.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
# the status lines go through DbgPrint, so the screen stays the video driver's; the node is read by IoQueryDeviceDescription
printf 'NAME ntoskrnl.exe\nEXPORTS\nDbgPrint\nIoQueryDeviceDescription\n' > dbgprint.def
wine LIB32.EXE -out:dbgprint.lib -machine:mips -def:dbgprint.def
wine $LINKDIR/LINK32.EXE -out:seeq8003.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none seeq8003-build/objs/*.obj ndis.lib hal.lib dbgprint.lib
python3 -I $S/tools/toolchain/check-ndis.py seeq8003.sys --allow ndis.sys:NdisMAllocateMapRegisters,NdisMFreeMapRegisters --allow ntoskrnl.exe:DbgPrint,IoQueryDeviceDescription
