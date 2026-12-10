#!/bin/sh
# usage: build-kbd.sh ioc3kbd|macekbd   Runs inside the toolchain image with the scratch dir at /w (see
# tools/toolchain/ctr), the kits unpacked in /w/kits by tools/toolchain/extract.sh, and this repository
# mounted at /src. Builds /w/out/NAME/NAME.sys, a keyboard and mouse port driver that stands in for
# i8042prt.sys, and checks its shape.
set -eu
name=$1 sdflag=
need=IoCreateDevice,KeSetTimerEx,HalGetBusData,MmMapIoSpace
if [ "$name" = macekbd ]; then
  sdflag=--allow-sd
  need=IoCreateDevice,KeSetTimerEx,MmMapIoSpace
fi
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/$name
DEF=/w/out/kbd-def
rm -rf "$OUT"
mkdir -p "$OUT" "$DEF"

sh $S/tools/toolchain/driver-objs.sh drivers $name $OUT/$name-build

# The kernel and HAL imports, by name: the DDK headers are not needed for these.
cat > $DEF/ntoskrnl.def <<'DEFS'
NAME ntoskrnl.exe
EXPORTS
IoCreateDevice
IoDeleteDevice
IofCompleteRequest
RtlInitUnicodeString
RtlWriteRegistryValue
KeInitializeDpc
KeInitializeTimerEx
KeSetTimerEx
KeInsertQueueDpc
KeSynchronizeExecution
IoConnectInterrupt
MmMapIoSpace
MmUnmapIoSpace
DEFS
cat > $DEF/hal.def <<'DEFS'
NAME hal.dll
EXPORTS
HalGetBusData
HalTranslateBusAddress
HalGetInterruptVector
HalDisplayString
KeStallExecutionProcessor
DEFS

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:$DEF/ntoskrnl.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:$DEF/hal.def
wine $LINKDIR/LINK32.EXE -out:$name.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none $name-build/objs/*.obj ntoskrnl.lib hal.lib
python3 -I $S/tools/toolchain/fixpe.py $name.sys
python3 -I $S/tools/toolchain/check-videoport.py $name.sys $sdflag \
  --allow ntoskrnl.exe:IoCreateDevice,IoDeleteDevice,IofCompleteRequest,RtlInitUnicodeString,RtlWriteRegistryValue,KeInitializeDpc,KeInitializeTimerEx,KeSetTimerEx,KeInsertQueueDpc,KeSynchronizeExecution,IoConnectInterrupt,MmMapIoSpace,MmUnmapIoSpace \
  --allow hal.dll:HalGetBusData,HalTranslateBusAddress,HalGetInterruptVector,HalDisplayString,KeStallExecutionProcessor \
  --require $need
