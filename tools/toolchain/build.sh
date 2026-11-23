#!/bin/sh
# Runs inside the spike image with the scratch dir at /w (see ctr).
# Builds out/driver.sys and out/hal.dll: clang -> ELF -> elf2coff -> Microsoft LINK32 (x86, Wine).
set -eu
cd /w
K=/w/kits
# LINK32 2.42 finds import libs through LIB (a Windows-style path), not -libpath
export LIB=$(winepath -w $K/ddk40b2/DDK/LIB/MIPS/FREE)
LINKEXE=$K/win32sdk35/MSTOOLS/BIN/I386/LINK32.EXE
# the old linker treats "/" as a switch, so it runs from out/ with bare file names
LINK="wine $LINKEXE"
sh /w/spike/mkinc.sh
mkdir -p out
CF="-target mipsel-unknown-linux-gnu -mcpu=mips3 -O2 -ffreestanding -fno-pic -mno-abicalls -G0
  -fno-asynchronous-unwind-tables -fms-extensions -fms-compatibility -Wno-everything
  -D_MIPS_=1 -D_M_MRX000=4000 -DWIN32 -D_WIN32 -D__unaligned= -DSTRICT
  -D_InterlockedIncrement=ddk_II -D_InterlockedDecrement=ddk_ID -D_InterlockedExchange=ddk_IX
  -D_InterlockedExchangeAdd=ddk_IXA -D_InterlockedCompareExchange=ddk_ICX
  -I/w/inc-ddk -I/w/inc-crt"
for n in driver hal; do
  clang $CF -c spike/src/$n.c -o out/$n.elf.o
  python3 -I spike/elf2coff.py out/$n.elf.o out/$n.obj
done
cd out
# DDK TARGETTYPE=DRIVER/HAL switches, minus the ones 2.42 lacks (-driver, -osversion,
# -merge, -miscrdata). -align:0x20 is replaced by 0x1000: 2.42 keeps file alignment at 0x200,
# which is invalid with sub-page section alignment. hal.lib is rejected by 2.42 ("LIBRARY out of date"), so only ntoskrnl.lib.
$LINK -out:driver.sys -machine:mips -subsystem:native,4.00 -base:0x10000 -align:0x1000 \
  -entry:DriverEntry -version:4.00 -debug:none driver.obj ntoskrnl.lib
# exports come from an .exp made by the librarian, as in the DDK makefile (-export: is ignored)
cp ../spike/src/hal.def .
# LIB32 runs LINK32 by name, so the kit directory goes on the Wine PATH
export WINEPATH=$(winepath -w ${LINKEXE%/LINK32.EXE})
wine LIB32.EXE -out:hal.lib -machine:mips -def:hal.def hal.obj
$LINK -out:hal.dll -machine:mips -subsystem:native,4.00 -base:0x80010000 -align:0x1000 -dll \
  -entry:HalInitSystem -version:4.00 -debug:none hal.exp hal.obj ntoskrnl.lib
ls -l
