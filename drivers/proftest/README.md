# proftest

`proftest.exe`, a Win32 program that profiles itself, for `tools/bootcheck/boot origin200-profile`, `origin200-mp-profile`, `origin300-profile` and `origin350-profile`. Ten seconds after logon it creates a profile on its own process over the two code pages around its busy loop (`NtCreateProfile`,
`ProfileTime`, 16-byte buckets), starts it, spins for two seconds in that loop, stops it and writes the sum of the buckets to `D:\proftest.txt`. It then spins a tenth of a second more and says whether any hits arrived after the stop. The run is pinned to processor 0 and profiles that processor alone; when the system has a second processor, the same is repeated pinned to processor 1, with its lines starting `PROFTEST: cpu 1` (a single-processor system writes none of those). It draws a white bar above the taskbar (100 by 10, as `stopdesk.exe`'s) for the host to wait for. With `floor` on the command line (`tools/bootcheck/boot indy-profile-floor`) it first sets the profile interval to 100 us with `NtSetIntervalProfile` (the IP22 HAL's lowest) and reports that call's status in an `interval status` line. Lines start `PROFTEST:`; the status of each call is in hex.

Imports `kernel32`, `user32`, `gdi32` and `ntdll`; no C runtime, no `.bss`. Build and check: `build.sh` in the toolchain image, or `tools/build drivers`.
Sources: the NT 4.0 native API as `ntdll.dll` exports it.
