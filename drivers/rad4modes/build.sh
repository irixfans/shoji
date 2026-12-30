#!/bin/sh
# Runs inside the toolchain image like drivers/gdiscene/build.sh. Builds /w/out/rad4modes.exe, a user-mode Win32
# program for NT 4.0 MIPS (subsystem windows, imports from kernel32, user32 and gdi32 only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always" ROOT=start
sh $S/tools/toolchain/driver-objs.sh drivers rad4modes-app $OUT/rad4modes-build
K32=CloseHandle,CreateFileA,ExitProcess,FlushFileBuffers,Sleep,VirtualAlloc,WriteFile
U32=ChangeDisplaySettingsA,EnumDisplaySettingsA,GetAsyncKeyState,GetDC,ReleaseDC,SetCursorPos
G32=CreateSolidBrush,DeleteObject,GdiFlush,GetDeviceCaps,PatBlt,SelectObject
sh $S/tools/toolchain/winimp.sh $OUT/impmodes kernel32:$K32 user32:$U32 gdi32:$G32
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:rad4modes.exe -machine:mips -subsystem:windows,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 rad4modes-build/objs/*.obj impmodes/kernel32.lib impmodes/user32.lib impmodes/gdi32.lib
python3 -I $S/tools/toolchain/check-videoport.py rad4modes.exe --subsystem 2 --fixed --allow kernel32.dll:$K32 --allow user32.dll:$U32 \
  --allow gdi32.dll:$G32 --require ExitProcess,EnumDisplaySettingsA,ChangeDisplaySettingsA,PatBlt
