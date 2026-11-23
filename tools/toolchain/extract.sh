#!/bin/sh
# Inside the spike image: unpack the kits the spike uses into /w/kits (scratch).
set -eu
M=/mirror
cd /w; mkdir -p kits nt4; cd kits
x() { 7z x -y -o"$1" "$2" >/dev/null; }
x ddk31      "$M/archive.org/download/3.10.404.1_DDK/ddk_404.zip"
x ddk351     "$M/archive.org/download/ntddk-351/NTDDK351.iso"
x ddk40b2    "$M/archive.org/download/msdn-disc4-premium-release-0496-partno-91088/WINNTDDK.iso"
x ddk40x0    "$M/archive.org/download/94396011997WindowsNTDDKForWinNT4.0WorkstationUS.iso.7z/94396_011997_Windows_NT_DDK_For_WinNT4.0_Workstation_US.iso.7z"
x ddk40x     ddk40x0/*.iso
x vc20x0     "$M/winworldpc.com/download/vc-2.0-mips/Microsoft Visual C++ 2.0 (2.0.0.4243) [MIPS].7z"
x vc20x      vc20x0/*/*.iso
x vc40x0     "$M/winworldpc.com/download/vc-4.0-risc-mips/Microsoft Visual C++ 4.0 RISC Edition for MIPS (ISO).7z"
x vc40x      vc40x0/*/*.iso
x vc40ax     "$M/archive.org/download/VisualCRISC4.0RISC/VisualC++4.0MIPS.iso"
x win32sdk35 "$M/ftp.zx.net.nz/Media/Microsoft/WIN32_SDK.iso"
x win32sdk40b "$M/archive.org/download/winnt4-beta-2-msdn-release-build-1314/win32sdk-disc3.iso"
x msdk       "$M/ftp.zx.net.nz/Media/Microsoft/MSDK.iso"
x msvcnt     "$M/ftp.zx.net.nz/Media/Microsoft/MSVCNT.iso"
7z x -y -o/w/nt4 "$M/ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso" MIPS/NTOSKRNL.EXE MIPS/NTKRNLMP.EXE "MIPS/HAL*.DLL" MIPS/OSLOADER.EX_ >/dev/null
