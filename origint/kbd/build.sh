#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr), the kits
# unpacked in /w/kits by tools/toolchain/extract.sh, and this repository mounted at /src. Builds
# /w/out/kbd/originkbd.sys, which stands in for i8042prt.sys, and checks its shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out/kbd
DEF=/w/out/kbd-def
rm -rf "$OUT"
mkdir -p "$OUT" "$DEF"

export CARGO_TARGET_DIR=/w/target-nt-origint-kbd
cd $S/origint
cargo rustc -p origint-kbd --release --target $S/tools/toolchain/rust-driver/mipsel-nt-coff.json \
  -Zbuild-std=core -Zjson-target-spec -- --emit obj
cp "$(find /w/target-nt-origint-kbd -name "origint_kbd-*.o" -printf "%T@ %p\n" | sort -n | tail -1 | cut -d" " -f2)" $OUT/originkbd.obj

# The kernel and HAL imports, by name: the DDK headers are not needed for these.
cat > $DEF/ntoskrnl.def <<'DEFS'
NAME ntoskrnl.exe
EXPORTS
IoCreateDevice
IofCompleteRequest
RtlInitUnicodeString
RtlWriteRegistryValue
KeInitializeDpc
KeInitializeTimerEx
KeSetTimerEx
MmMapIoSpace
DEFS
cat > $DEF/hal.def <<'DEFS'
NAME hal.dll
EXPORTS
HalGetBusData
HalTranslateBusAddress
HalDisplayString
KeStallExecutionProcessor
DEFS

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:$DEF/ntoskrnl.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:$DEF/hal.def
wine $LINKDIR/LINK32.EXE -out:originkbd.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none originkbd.obj ntoskrnl.lib hal.lib
python3 -I $S/tools/toolchain/fixpe.py originkbd.sys
python3 -I $S/windy/video/check-image.py originkbd.sys \
  --allow ntoskrnl.exe:IoCreateDevice,IofCompleteRequest,RtlInitUnicodeString,RtlWriteRegistryValue,KeInitializeDpc,KeInitializeTimerEx,KeSetTimerEx,MmMapIoSpace \
  --allow hal.dll:HalGetBusData,HalTranslateBusAddress,HalDisplayString,KeStallExecutionProcessor \
  --require IoCreateDevice,KeSetTimerEx,HalGetBusData,MmMapIoSpace
