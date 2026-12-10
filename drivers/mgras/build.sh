#!/bin/sh
# Runs inside the toolchain image like drivers/newport/build.sh. Builds /w/out/mgras.sys and checks its shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT CARGO_TARGET_DIR=/w/target-nt
# the chip crate's host tests
sh $S/tools/toolchain/test-host.sh . -p mgras

# one object per function, so let non-generic functions inline into the driver (else core's fmt comes along)
RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers mgras-drv $OUT/mgras-build

cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:videoprt.lib -machine:mips -def:videoport.def
# the Zw file calls are declared in the driver, not in the bindings subset
grep -q ZwCreateFile kernel.def || printf 'ZwCreateFile\nZwReadFile\nZwClose\n' >> kernel.def
wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:kernel.def
printf 'NAME hal.dll\nEXPORTS\nHalDisplayString\n' > hal.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
wine $LINKDIR/LINK32.EXE -out:mgras.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none mgras-build/objs/*.obj videoprt.lib ntoskrnl.lib hal.lib
python3 -I $S/tools/toolchain/check-videoport.py mgras.sys --allow-sd \
  --allow videoprt.sys:VideoPortInitialize,VideoPortGetDeviceData,VideoPortStallExecution,VideoPortVerifyAccessRanges,VideoPortGetDeviceBase,VideoPortGetCurrentIrql \
  --allow ntoskrnl.exe:ExAllocatePool,ExFreePool,ZwCreateFile,ZwReadFile,ZwClose \
  --allow hal.dll:HalDisplayString \
  --require VideoPortInitialize,VideoPortGetDeviceData
