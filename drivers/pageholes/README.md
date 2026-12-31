# pageholes

`pageholes.exe`, a Win32 program for the `*-ntfs-dump` checks of `tools/bootcheck/boot`: it makes NT write a crash dump to a pagefile whose pieces end inside a page.

`pageholes N` runs on an NTFS volume `D:` with 512-byte clusters. It makes enough files of 8 MiB, 64 KiB and 512 bytes for N + 16 MiB, gives another (`D:\FILL.DAT`) the rest of the volume, and cuts each of the first ones to 64 KiB. Free space is then gaps of 16385 clusters. It sets the pagefile to `D:\page2.sys`, N MiB, and restarts NT, which makes the new pagefile in those gaps at the next start. Without a number it only restarts, which `convert D: /fs:ntfs` needs to do its work.

Imports `kernel32`, `user32`, `advapi32` and `ntdll`; no C runtime, no `.bss`. Build and check: `build.sh` in the toolchain image, or `tools/build drivers`.
Sources: the Win32 API as NT 4.0 exports it.
