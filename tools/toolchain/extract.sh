#!/bin/sh
# usage: [W=DIR] [KITS="name ..."] extract.sh   Inside the toolchain image: unpacks the kits from the
# mirror at /mirror into DIR/kits (and the NT 4.0 MIPS kernel and HALs into DIR/nt4); DIR is /w
# unless set. KITS names the ones to unpack (default all; nt4 is the media's MIPS directory).
# The MIPS builds need ddk40x vc40x win32sdk35 ddk40b2 msvcnt nt4. The x86 HAL checks (vixnt) need
# wdk71 ddk03 xpsp3 w2ksp4 xp64sp2: the WDK 7.1 and Server 2003 SP1 DDK import libraries, and the
# stock HAL and kernels from the XP SP3, Windows 2000 SP4 and XP x64 SP2 media. The IA-64 driver spike
# needs wdk71ia64: the WDK 7.1's IA-64 linker and import libraries.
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
# The x86 kits are soft: a missing source file leaves the kit unpacked, and the vixnt check skips.
have() { [ -f "$1" ] || { echo "extract: $2 not in the mirror" >&2; return 1; }; }
# NAME.lib from a kit cab whose members are named _NAME.lib_NNNNN, into DIR
cablib() { mkdir -p "$3"; cabextract -q -L -d "$3" -F "_$2_*" "$1"; mv "$3"/_$2_* "$3/$2"; }
# the named .DL_ and .EX_ members of a CD, expanded into DIR
media() {
  d=$1; iso=$2; shift 2
  have "$iso" "$d" || return 0
  mkdir -p "$d.t" "$d"; 7z e -y -o"$d.t" "$iso" "$@" >/dev/null
  for f in "$d".t/*; do cabextract -q -L -d "$d" "$f"; done
  rm -rf "$d.t"
}
if want wdk71; then
  iso=$M/archive.org/download/grmwdk-en-7600-1/GRMWDK_EN_7600_1.ISO
  if have "$iso" wdk71; then
    mkdir -p wdk71.t
    7z e -y -owdk71.t "$iso" WDK/wxplibs_x86fre_cab001.cab WDK/wnetlibs_x64fre_cab001.cab >/dev/null
    for l in hal.lib ntoskrnl.lib; do
      cablib wdk71.t/wxplibs_x86fre_cab001.cab $l wdk71/i386
      cablib wdk71.t/wnetlibs_x64fre_cab001.cab $l wdk71/amd64
    done
    rm -rf wdk71.t
  fi
fi
# the WDK 7.1's x86-hosted IA-64 compiler and linker (the buildtools cab's members 25 to 44)
if want wdk71ia64; then
  iso=$M/archive.org/download/grmwdk-en-7600-1/GRMWDK_EN_7600_1.ISO
  if have "$iso" wdk71ia64; then
    mkdir -p wdk71ia64.t/b wdk71ia64/1033
    7z e -y -owdk71ia64.t "$iso" WDK/buildtools_x86fre_cab001.cab WDK/wnetlibs_ia64fre_cab001.cab >/dev/null
    cabextract -q -d wdk71ia64.t/b wdk71ia64.t/buildtools_x86fre_cab001.cab 2>/dev/null || true
    for f in wdk71ia64.t/b/_*_000[234][0-9]; do
      n=${f##*/_}; k=${n##*_}; n=${n%_*}
      if [ "${k#000}" -ge 25 ] && [ "${k#000}" -le 44 ]; then cp "$f" "wdk71ia64/$n"; fi
    done
    mv wdk71ia64/clui.dll wdk71ia64/linkui.dll wdk71ia64/1033/
    cablib wdk71ia64.t/wnetlibs_ia64fre_cab001.cab ntoskrnl.lib wdk71ia64
    cablib wdk71ia64.t/wnetlibs_ia64fre_cab001.cab hal.lib wdk71ia64
    rm -rf wdk71ia64.t
  fi
fi
if want ddk03; then
  iso=$M/archive.org/download/en_ws2003_sp1_ddk/en_ws2003_sp1_ddk.iso
  if have "$iso" ddk03; then
    mkdir -p ddk03.t ddk03/w2k/i386
    7z e -y -oddk03.t "$iso" common/x86dlibc.cab >/dev/null
    cabextract -q -L -d ddk03/w2k/i386 -F hal.lib -F ntoskrnl.lib ddk03.t/x86dlibc.cab
    rm -rf ddk03.t
  fi
fi
want xpsp3 && media xpsp3 "$M/archive.org/download/windows-xp-professional-sp-3-x-86/Windows_XP_Professional_SP3_x86.iso" I386/HALACPI.DL_ I386/NTOSKRNL.EX_ I386/NTKRNLMP.EX_
want w2ksp4 && media w2ksp4 "$M/archive.org/download/windows_2000_sp4_pro_en-de-ru-tr_x86/en_windows_2000_sp4_pro_5.0.2195.6717_MSDN_ZRMPFPP_EN.iso" I386/HALACPI.DL_ I386/NTOSKRNL.EX_ I386/NTKRNLMP.EX_
want xp64sp2 && media xp64sp2 "$M/archive.org/download/en_win_xp_pro_x64_with_sp2_vl/en_win_xp_pro_x64_with_sp2_vl_x13-41611.iso" AMD64/HAL.DL_ AMD64/NTOSKRNL.EX_ AMD64/NTKRNLMP.EX_
exit 0
