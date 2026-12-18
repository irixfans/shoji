#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr), the kits
# unpacked in /w/kits by tools/toolchain/extract.sh, and this repository mounted at /src.
# Builds /w/out/crime.sys (the ship build: it answers no IOCTL_SAY or IOCTL_PROBE) and /w/out/crime-bench.sys (with it, for the bench checks), and checks their shape.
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
  wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:kernel.def
  printf 'NAME hal.dll\nEXPORTS\nHalDisplayString\n' > hal.def
  wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
}
build() { # NAME FEATURES
  # one object per function, so let non-generic gbe functions inline into the driver (else core's fmt comes along)
  RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers crime-drv $OUT/$1-build "$2"
  libs
  wine $LINKDIR/LINK32.EXE -out:$1.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
    -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none $1-build/objs/*.obj videoprt.lib ntoskrnl.lib hal.lib
  # the engine's tile table and the tile list are doubleword stores
  python3 -I $S/tools/toolchain/check-videoport.py $1.sys --allow-sd \
    --allow videoprt.sys:VideoPortInitialize,VideoPortGetDeviceData,VideoPortVerifyAccessRanges,VideoPortGetDeviceBase,VideoPortStallExecution,VideoPortMapMemory,VideoPortUnmapMemory,VideoPortZeroDeviceMemory \
    --allow ntoskrnl.exe:MmAllocateContiguousMemory,MmGetPhysicalAddress,IoAllocateMdl,IoFreeMdl,MmBuildMdlForNonPagedPool,KeFlushIoBuffers,ExAllocatePool,KeInitializeSpinLock,KeInitializeTimerEx,KeInitializeDpc,KeSetTimerEx,KeCancelTimer,KeAcquireSpinLockRaiseToDpc,KeReleaseSpinLock,KeAcquireSpinLockAtDpcLevel,KeReleaseSpinLockFromDpcLevel \
    --allow hal.dll:HalDisplayString \
    --require VideoPortInitialize,VideoPortGetDeviceData,VideoPortGetDeviceBase,MmAllocateContiguousMemory
}
build crime ""
build crime-bench test-hooks
# the feature must change the image, or the bench checks would read a build that answers nothing
if cmp -s crime.sys crime-bench.sys; then echo "crime-bench.sys equals the ship build" >&2; exit 1; fi
