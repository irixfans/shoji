#!/bin/sh
# usage: [W=DIR] [KITS="name ..."] extract.sh   Inside the toolchain image: unpacks the kits from the
# mirror at /mirror into DIR/kits (and the NT 4.0 MIPS kernel and HALs into DIR/nt4); DIR is /w
# unless set. KITS names the ones to unpack (default all; nt4 is the media's MIPS directory).
# The builds need ddk40x vc40x win32sdk35 ddk40b2 msvcnt nt4.
set -eu
M=/mirror
W=${W:-/w}
KITS=${KITS:-all}
want() { case " $KITS " in *" all "* | *" $1 "*) return 0 ;; esac; return 1; }
mkdir -p "$W/kits" "$W/nt4"; cd "$W/kits"
x() { 7z x -y -o"$1" "$2" >/dev/null; }
want ddk31 && x ddk31      "$M/archive.org/download/3.10.404.1_DDK/ddk_404.zip"
want ddk351 && x ddk351     "$M/archive.org/download/ntddk-351/NTDDK351.iso"
want ddk40b2 && x ddk40b2    "$M/archive.org/download/msdn-disc4-premium-release-0496-partno-91088/WINNTDDK.iso"
if want ddk40x; then
  x ddk40x0    "$M/archive.org/download/94396011997WindowsNTDDKForWinNT4.0WorkstationUS.iso.7z/94396_011997_Windows_NT_DDK_For_WinNT4.0_Workstation_US.iso.7z"
  x ddk40x     ddk40x0/*.iso
  rm -rf ddk40x0
fi
if want vc20x; then
  x vc20x0     "$M/winworldpc.com/download/vc-2.0-mips/Microsoft Visual C++ 2.0 (2.0.0.4243) [MIPS].7z"
  x vc20x      vc20x0/*/*.iso
  rm -rf vc20x0
fi
if want vc40x; then
  x vc40x0     "$M/winworldpc.com/download/vc-4.0-risc-mips/Microsoft Visual C++ 4.0 RISC Edition for MIPS (ISO).7z"
  x vc40x      vc40x0/*/*.iso
  rm -rf vc40x0
fi
want vc40ax && x vc40ax     "$M/archive.org/download/VisualCRISC4.0RISC/VisualC++4.0MIPS.iso"
want win32sdk35 && x win32sdk35 "$M/ftp.zx.net.nz/Media/Microsoft/WIN32_SDK.iso"
want win32sdk40b && x win32sdk40b "$M/archive.org/download/winnt4-beta-2-msdn-release-build-1314/win32sdk-disc3.iso"
want msdk && x msdk       "$M/ftp.zx.net.nz/Media/Microsoft/MSDK.iso"
want msvcnt && x msvcnt     "$M/ftp.zx.net.nz/Media/Microsoft/MSVCNT.iso"
if want nt4; then
  7z x -y -o"$W/nt4" "$M/ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso" MIPS/NTOSKRNL.EXE MIPS/NTKRNLMP.EXE "MIPS/HAL*.DLL" MIPS/OSLOADER.EX_ >/dev/null
fi
exit 0
