#!/bin/sh
# Runs inside the toolchain image like drivers/stopdesk/build.sh. Builds /w/out/audiotool.exe, a user-mode Win32 program for
# NT 4.0 MIPS (imports kernel32 and winmm only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always" ROOT=start
TARGET=mipsel-nt-user sh $S/tools/toolchain/driver-objs.sh drivers audiotool-app $OUT/audiotool-build
K32=CloseHandle,CreateFileA,ExitProcess,GetCommandLineA,GetTickCount,Sleep,VirtualAlloc,WriteFile
WM=mixerClose,mixerGetControlDetailsW,mixerGetDevCapsW,mixerGetLineControlsW,mixerGetLineInfoW,mixerGetNumDevs,mixerOpen,mixerSetControlDetails,waveInAddBuffer,waveInClose,waveInGetNumDevs,waveInOpen,waveInPrepareHeader,waveInReset,waveInStart,waveInStop,waveInUnprepareHeader,waveOutClose,waveOutGetNumDevs,waveOutGetVolume,waveOutOpen,waveOutPrepareHeader,waveOutReset,waveOutUnprepareHeader,waveOutWrite
sh $S/tools/toolchain/winimp.sh $OUT/impatool kernel32:$K32 winmm:$WM
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:audiotool.exe -machine:mips -subsystem:windows,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 audiotool-build/objs/*.obj impatool/kernel32.lib impatool/winmm.lib
python3 -I $S/tools/toolchain/check-videoport.py audiotool.exe --subsystem 2 --fixed --allow-fp --allow kernel32.dll:$K32 --allow winmm.dll:$WM \
  --require ExitProcess,CreateFileA,mixerOpen,mixerSetControlDetails
