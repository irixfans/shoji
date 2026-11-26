#!/bin/sh
# usage: gen-bindings.sh OUT.rs   In the toolchain image, kits in /w/kits. Bindings for the DDK
# structures the HAL touches; neither the headers nor the output are committed.
set -eu
out=$1
inc=/w/kits/ddk40x/ddk/inc
crt=/w/kits/vc40x/MSDEV/INCLUDE
farm=/w/inc-w2
rm -rf "$farm"
mkdir -p "$farm/ddk" "$farm/crt"
# the kit trees are upper case; clang on Linux is case-sensitive
for d in ddk:$inc crt:$crt; do
  for f in "${d#*:}"/*; do
    [ -f "$f" ] && ln -sf "$(readlink -f "$f")" "$farm/${d%%:*}/$(basename "$f" | tr A-Z a-z)"
  done
done
printf '#include <ntddk.h>\n' > "$farm/wrap.h"
${BINDGEN:-bindgen} "$farm/wrap.h" --use-core --no-layout-tests --no-rustfmt-bindings \
  --ctypes-prefix core::ffi \
  --allowlist-type '_KPCR|_MDL|HAL_DISPATCH|_TIME_FIELDS|_DEVICE_DESCRIPTION|_INTERFACE_TYPE|_LARGE_INTEGER|_EXCEPTION_RECORD|_CM_RESOURCE_LIST|_ADAPTER_OBJECT|_BUS_DATA_TYPE|_CONFIGURATION_TYPE|_IO_RESOURCE_REQUIREMENTS_LIST|_DRIVE_LAYOUT_INFORMATION|_LOADER_PARAMETER_BLOCK|_CONFIGURATION_COMPONENT_DATA|_CONFIGURATION_COMPONENT|_KINTERRUPT|_PCI_COMMON_CONFIG|_KTRAP_FRAME|_KEXCEPTION_FRAME|_KINTERRUPT_MODE|_KPRCB|_WAIT_CONTEXT_BLOCK' \
  --allowlist-function 'Hal(AcquireDisplayOwnership|AllocateAdapterChannel|AllocateCommonBuffer|AllocateCrashDumpRegisters|AssignSlotResources|FreeCommonBuffer|GetAdapter|GetBusData|GetBusDataByOffset|GetDmaAlignmentRequirement|GetInterruptVector|ReadDmaCounter|SetBusData|SetBusDataByOffset|TranslateBusAddress)|Io(FlushAdapterBuffers|FreeAdapterChannel|FreeMapRegisters|GetConfigurationInformation|MapTransfer)|KeFlushWriteBuffer|KeQueryPerformanceCounter|KeStallExecutionProcessor|KeBugCheckEx|KeSetTimeIncrement|KeFindConfigurationEntry|KeSetCacheErrorRoutine|KeUpdateSystemTime|MmMapIoSpace|MmAllocateNonCachedMemory|MmFreeNonCachedMemory|KeRegisterBugCheckCallback' \
  --allowlist-var 'HalDispatchTable|KeNumberProcessors|KeNumberTbEntries|KeNumberProcessIds' \
  -o "$out" -- --target=mipsel-unknown-linux-gnu -ffreestanding -fms-extensions -fms-compatibility \
  -D_MIPS_=1 -D_M_MRX000=4000 -DWIN32 -D_WIN32 -D__unaligned= -DSTRICT -w \
  -D_InterlockedIncrement=ddk_II -D_InterlockedDecrement=ddk_ID -D_InterlockedExchange=ddk_IX \
  -D_InterlockedExchangeAdd=ddk_IXA -D_InterlockedCompareExchange=ddk_ICX \
  -I"$farm/ddk" -I"$farm/crt"
