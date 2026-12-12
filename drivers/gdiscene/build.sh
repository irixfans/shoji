#!/bin/sh
# Runs inside the toolchain image like drivers/newport/build.sh. Builds /w/out/gdiscene.exe, a user-mode Win32
# program for NT 4.0 MIPS (subsystem windows, imports from kernel32, user32 and gdi32 only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always" ROOT=start
sh $S/tools/toolchain/driver-objs.sh drivers gdiscene-app $OUT/gdiscene-build
K32=ExitProcess,GetCommandLineA,Sleep,VirtualAlloc
U32=FindWindowA,GetAsyncKeyState,GetDC,PostMessageA,ReleaseDC,SetCursorPos
G32=BitBlt,CreateSolidBrush,DeleteObject,ExtEscape,GdiFlush,GetDeviceCaps,PatBlt,SelectObject,SetBkColor,SetBkMode,SetDIBitsToDevice,SetTextColor,TextOutA
sh $S/tools/toolchain/winimp.sh $OUT/imp kernel32:$K32 user32:$U32 gdi32:$G32
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:gdiscene.exe -machine:mips -subsystem:windows,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 gdiscene-build/objs/*.obj imp/kernel32.lib imp/user32.lib imp/gdi32.lib
python3 -I $S/tools/toolchain/check-videoport.py gdiscene.exe --subsystem 2 --fixed --allow kernel32.dll:$K32 --allow user32.dll:$U32 \
  --allow gdi32.dll:$G32 --require ExitProcess,GetDC,PatBlt,BitBlt,TextOutA
