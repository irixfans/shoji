#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr),
# the kits unpacked in /w/kits by tools/toolchain/extract.sh, and this repository
# mounted at /src. Builds /w/out/macenet.sys and checks its shape, and macenet-bench.sys, which ignores the PROM's eaddr.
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
  RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers macenet-drv $OUT/$1-build "$2"
}
build macenet ""
build macenet-bench test-hooks

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ndis.lib -machine:mips -def:ndis.def
# the HAL's exports: ntoskrnl.exe has no such names
printf 'NAME hal.dll\nEXPORTS\nKeStallExecutionProcessor\nHalGetEnvironmentVariable\n' > hal.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
# the status lines go through DbgPrint, so the screen stays the video driver's; Mm*IoSpace read the CRIME ID; the Zw calls read the
# network controller's hardware-description node
printf 'NAME ntoskrnl.exe\nEXPORTS\nDbgPrint\nMmMapIoSpace\nMmUnmapIoSpace\nZwOpenKey\nZwQueryValueKey\nZwClose\nRtlInitUnicodeString\n' > dbgprint.def
wine LIB32.EXE -out:dbgprint.lib -machine:mips -def:dbgprint.def
for n in macenet macenet-bench; do
  wine $LINKDIR/LINK32.EXE -out:$n.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
    -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none $n-build/objs/*.obj ndis.lib hal.lib dbgprint.lib
  python3 -I $S/tools/toolchain/check-ndis.py $n.sys --allow ndis.sys:NdisMAllocateMapRegisters,NdisMFreeMapRegisters --allow ntoskrnl.exe:DbgPrint,MmMapIoSpace,MmUnmapIoSpace,ZwOpenKey,ZwQueryValueKey,ZwClose,RtlInitUnicodeString --allow hal.dll:HalGetEnvironmentVariable
done
# the feature must change the image, or the bench run would read the ship build's address path
if cmp -s macenet.sys macenet-bench.sys; then echo "macenet-bench.sys equals the ship build" >&2; exit 1; fi
