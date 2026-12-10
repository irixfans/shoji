#!/bin/sh
# Runs inside the toolchain image like drivers/gdiscene/build.sh. Builds /w/out/glscene.exe, a user-mode Win32 program for
# NT 4.0 MIPS (hard-float; imports kernel32, user32, gdi32, advapi32 and opengl32 only), and checks its shape.
set -eu
S=/src
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
OUT=/w/out
mkdir -p $OUT
export CARGO_TARGET_DIR=/w/target-nt RUSTFLAGS="-Zcross-crate-inline-threshold=always" ROOT=start
TARGET=mipsel-nt-user BUILD_STD=core,alloc sh $S/tools/toolchain/driver-objs.sh drivers glscene-app $OUT/glscene-build
K32=ExitProcess,GetCommandLineA,QueryPerformanceCounter,QueryPerformanceFrequency,Sleep,VirtualAlloc
U32=CreateWindowExA,DestroyWindow,GetDC,ReleaseDC,SetCursorPos
G32=CreateSolidBrush,DescribePixelFormat,ExtEscape,GdiFlush,GetDeviceCaps,PatBlt,SelectObject,SetPixelFormat,SwapBuffers
A32=RegCloseKey,RegCreateKeyExA,RegSetValueExA
GL=wglCreateContext,wglDeleteContext,wglGetProcAddress,wglMakeCurrent,glBegin,glClear,glClearColor,glColor3f,glColorMaterial,glCullFace,glDepthFunc,glDisable,glEnable,glEnd,glFinish,glFrustum,glGenTextures,glGetError,glGetFloatv,glGetString,glLightfv,glLoadIdentity,glMaterialf,glMaterialfv,glMatrixMode,glNormal3f,glOrtho,glReadPixels,glRotatef,glShadeModel,glTexCoord2f,glTexEnvi,glTexImage2D,glTexParameteri,glTranslatef,glVertex2f,glVertex3f,glViewport,glBindTexture
sh $S/tools/toolchain/winimp.sh $OUT/impgls kernel32:$K32 user32:$U32 gdi32:$G32 advapi32:$A32 opengl32:$GL
cd $OUT
export WINEPATH=$(winepath -w $LINKDIR)
wine $LINKDIR/LINK32.EXE -out:glscene.exe -machine:mips -subsystem:windows,4.00 -base:0x400000 -align:0x1000 \
  -entry:start -version:4.00 -debug:none -fixed:no -stack:0x100000,0x100000 glscene-build/objs/*.obj impgls/kernel32.lib impgls/user32.lib impgls/gdi32.lib impgls/advapi32.lib impgls/opengl32.lib
python3 -I $S/tools/toolchain/check-videoport.py glscene.exe --subsystem 2 --fixed --allow-fp --allow kernel32.dll:$K32 --allow user32.dll:$U32 \
  --allow gdi32.dll:$G32 --allow advapi32.dll:$A32 --allow opengl32.dll:$GL --require ExitProcess,GetDC,wglCreateContext,glBegin
