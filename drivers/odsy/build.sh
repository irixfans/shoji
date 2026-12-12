#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr), the kits
# unpacked in /w/kits by tools/toolchain/extract.sh, and this repository mounted at /src.
# Builds /w/out/odsy.sys (the ship build: it answers no IOCTL_SAY) and /w/out/odsy-bench.sys (with it, for the bench checks), and checks their shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT
cd $OUT
libs() {
  # LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
  export WINEPATH=$(winepath -w $LINKDIR)
  wine LIB32.EXE -out:videoprt.lib -machine:mips -def:videoport.def
  # the Zw file calls are declared in the driver, not in the bindings subset
  grep -q ZwCreateFile kernel.def || printf 'ZwCreateFile\nZwReadFile\nZwClose\n' >> kernel.def
  wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:kernel.def
  printf 'NAME hal.dll\nEXPORTS\nHalDisplayString\nHalSetDisplayMicrocode\n' > hal.def
  wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
}
build() { # NAME FEATURES
  RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers odsy-drv $OUT/$1-build "$2"
  libs
  wine $LINKDIR/LINK32.EXE -out:$1.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
    -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none $1-build/objs/*.obj videoprt.lib ntoskrnl.lib hal.lib
  # the display FIFO port takes doubleword stores
  python3 -I $S/tools/toolchain/check-videoport.py $1.sys --allow-sd \
    --allow videoprt.sys:VideoPortInitialize,VideoPortGetDeviceBase,VideoPortGetDeviceData,VideoPortGetRegistryParameters,VideoPortVerifyAccessRanges,VideoPortStallExecution,VideoPortGetCurrentIrql,VideoPortMapMemory,VideoPortUnmapMemory,VideoPortZeroDeviceMemory \
    --allow ntoskrnl.exe:ExAllocatePool,ExFreePool,ZwCreateFile,ZwReadFile,ZwClose,KeInitializeSpinLock,KeInitializeTimerEx,KeInitializeDpc,KeSetTimerEx,KeCancelTimer,KeAcquireSpinLockRaiseToDpc,KeReleaseSpinLock,KeAcquireSpinLockAtDpcLevel,KeReleaseSpinLockFromDpcLevel,KeInsertQueueDpc \
    --allow hal.dll:HalDisplayString,HalSetDisplayMicrocode \
    --require VideoPortInitialize,VideoPortGetDeviceBase
}
build odsy ""
build odsy-bench test-hooks
# the feature must change the image, or the bench checks would read a build that answers nothing
if cmp -s odsy.sys odsy-bench.sys; then echo "odsy-bench.sys equals the ship build" >&2; exit 1; fi
