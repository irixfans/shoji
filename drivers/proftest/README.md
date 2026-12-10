# proftest

`proftest.exe`, a Win32 program that profiles itself, for `tools/bootcheck/boot origin200-profile`. Ten seconds after logon it creates a profile on its own process over the two code pages around its busy loop (`NtCreateProfile`,
`ProfileTime`, 16-byte buckets), starts it, spins for two seconds in that loop, stops it and writes the sum of the buckets to `D:\proftest.txt`. It then spins a tenth of a second more and says whether any hits arrived after the stop, and draws a white bar above the taskbar (100 by 10, as `stopdesk.exe`'s) for the host to wait for. Lines start `PROFTEST:`; the status of each call is in hex.

Imports `kernel32`, `user32`, `gdi32` and `ntdll`; no C runtime, no `.bss`. Build and check: `build.sh` in the toolchain image, or `tools/build drivers`.
Sources: the NT 4.0 native API as `ntdll.dll` exports it.
