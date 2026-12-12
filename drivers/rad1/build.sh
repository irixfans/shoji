#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr), the kits
# unpacked in /w/kits by tools/toolchain/extract.sh, and this repository mounted at /src. Builds
# /w/out/rad1/rad1.sys and checks its shape.
set -eu
name=rad1
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/$name
DEF=/w/out/$name-def
rm -rf "$OUT" "$DEF"
mkdir -p "$OUT" "$DEF"

sh $S/tools/toolchain/driver-objs.sh drivers $name-drv $OUT/$name-build

# The kernel and HAL imports, by name: the DDK headers are not needed for these.
NT=IoCreateDevice,IoCreateSymbolicLink,IofCompleteRequest,RtlInitUnicodeString,KeInitializeDpc,KeInitializeTimerEx,KeSetTimerEx,KeInitializeSpinLock,KeAcquireSpinLockRaiseToDpc,KeReleaseSpinLock,KeAcquireSpinLockAtDpcLevel,KeReleaseSpinLockFromDpcLevel,MmMapIoSpace,ExFreePool,DbgPrint
HAL=HalGetAdapter,HalAllocateCommonBuffer,HalGetBusData,HalAssignSlotResources,HalTranslateBusAddress,HalDisplayString,KeStallExecutionProcessor
{ printf 'NAME ntoskrnl.exe\nEXPORTS\n'; echo $NT | tr , '\n'; } > $DEF/ntoskrnl.def
{ printf 'NAME hal.dll\nEXPORTS\n'; echo $HAL | tr , '\n'; } > $DEF/hal.def

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:$DEF/ntoskrnl.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:$DEF/hal.def
wine $LINKDIR/LINK32.EXE -out:$name.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none $name-build/objs/*.obj ntoskrnl.lib hal.lib
python3 -I $S/tools/toolchain/fixpe.py $name.sys
python3 -I $S/tools/toolchain/check-videoport.py $name.sys --allow-sd \
  --allow ntoskrnl.exe:$NT --allow hal.dll:$HAL \
  --require IoCreateDevice,IoCreateSymbolicLink,KeSetTimerEx,HalAssignSlotResources,HalAllocateCommonBuffer,MmMapIoSpace,DbgPrint
