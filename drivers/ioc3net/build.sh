#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr),
# the kits unpacked in /w/kits by tools/toolchain/extract.sh, and this repository
# mounted at /src. Builds /w/out/ioc3net.sys and checks its shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT CARGO_TARGET_DIR=/w/target-nt
build() { # NAME FEATURES
  RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers ioc3net-drv $OUT/$1-build "$2"
}
build ioc3net ""
build ioc3net-probe resource-probe

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ndis.lib -machine:mips -def:ndis.def
# the HAL's exports: ntoskrnl.exe has no such names
printf 'NAME hal.dll\nEXPORTS\nKeStallExecutionProcessor\nHalGetBusData\nHalSetBusDataByOffset\nHalGetEnvironmentVariable\n' > hal.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
# the status lines go through DbgPrint, so the screen stays the video driver's
printf 'NAME ntoskrnl.exe\nEXPORTS\nDbgPrint\n' > dbgprint.def
wine LIB32.EXE -out:dbgprint.lib -machine:mips -def:dbgprint.def
for n in ioc3net ioc3net-probe; do
  extra=""; [ $n = ioc3net ] || extra=,NdisWriteConfiguration
  wine $LINKDIR/LINK32.EXE -out:$n.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
    -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none $n-build/objs/*.obj ndis.lib hal.lib dbgprint.lib
  python3 -I $S/tools/toolchain/check-ndis.py $n.sys --allow ndis.sys:NdisMAllocateMapRegisters,NdisMFreeMapRegisters,NdisReadConfiguration$extra --allow ntoskrnl.exe:DbgPrint --allow hal.dll:HalGetBusData,HalSetBusDataByOffset,HalGetEnvironmentVariable
done
