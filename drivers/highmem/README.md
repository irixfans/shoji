# highmem

`highmem.exe`, a Win32 program for `tools/bootcheck/boot o2-highmem`: the proof that a bus master reaches RAM above 256 MiB on the O2. Ten seconds after logon it commits 640 MiB, reads the 32 MiB pattern file `boot` put at `D:\highmem.bin` uncached into each 32 MiB of the buffer in turn and compares every word. With 1 GiB fitted at least 384 MiB of the buffer sits above the 256 MiB that KSEG0 reaches, so the disk controller's transfers go there. It writes `D:\highmem.txt` (lines starting `HIGHMEM:`) and draws `proftest.exe`'s white bar for the host to wait for.

Imports `kernel32`, `user32` and `gdi32`; no C runtime, no `.bss`. Build and check: `build.sh` in the toolchain image, or `tools/build drivers`.
Sources: the Win32 API as NT 4.0 exports it.
