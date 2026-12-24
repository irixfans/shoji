#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see tools/toolchain/ctr),
# the kits unpacked in /w/kits by tools/toolchain/extract.sh, and this repository
# mounted at /src. Builds /w/out/newport.sys, the ship driver (no IOCTL_SAY), and /w/out/newport-bench.sys, the same with it
# (`test-hooks`), and checks their shape.
set -eu
S=/src
K=/w/kits
LINKDIR=$K/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
rm -rf /w/farm
sh $S/crates/nt-bindings/farm.sh $K/ddk40x/ddk /w/farm $K/vc40x/MSDEV/INCLUDE

export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=$OUT CARGO_TARGET_DIR=/w/target-nt
# the mode answers and IOCTL_SAY line against the pre-port-core driver, which needs the farm's bindings on the host
sh $S/tools/toolchain/test-host.sh . -p port-core --features nt

objs() { # NAME FEATURES
  # one object per function, so let non-generic ip22hw functions inline into the driver (else core's fmt comes along)
  RUSTFLAGS="-Zcross-crate-inline-threshold=always" sh $S/tools/toolchain/driver-objs.sh drivers newport-drv $OUT/$1-build "$2"
}
objs newport ""
# the definitions the libraries below are made from are written while the crates build
cd $OUT
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:videoprt.lib -machine:mips -def:videoport.def
wine LIB32.EXE -out:ntoskrnl.lib -machine:mips -def:kernel.def
printf 'NAME hal.dll\nEXPORTS\nHalDisplayString\n' > hal.def
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def
link() { # NAME
  wine $LINKDIR/LINK32.EXE -out:$1.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
    -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none $1-build/objs/*.obj videoprt.lib ntoskrnl.lib hal.lib
  python3 -I $S/tools/toolchain/check-videoport.py $1.sys \
    --allow videoprt.sys:VideoPortInitialize,VideoPortGetDeviceData,VideoPortVerifyAccessRanges,VideoPortGetDeviceBase,VideoPortMapMemory,VideoPortUnmapMemory,VideoPortStallExecution,VideoPortZeroDeviceMemory \
    --allow ntoskrnl.exe:ExAllocatePool,KeInitializeSpinLock,KeInitializeTimerEx,KeInitializeDpc,KeSetTimerEx,KeCancelTimer,KeAcquireSpinLockRaiseToDpc,KeReleaseSpinLock,KeAcquireSpinLockAtDpcLevel,KeReleaseSpinLockFromDpcLevel \
    --allow hal.dll:HalDisplayString \
    --require VideoPortInitialize,VideoPortGetDeviceData,VideoPortGetDeviceBase
}
link newport
objs newport-bench test-hooks
link newport-bench
# the feature must change the image, or the bench checks would read a driver that answers nothing
if cmp -s newport.sys newport-bench.sys; then echo "newport-bench.sys equals the ship build" >&2; exit 1; fi
