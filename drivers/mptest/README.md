# mptest

`mptest.exe`, a Win32 console program for the multiprocessor checks (`octane-mp-desktop`). Ten seconds after logon it runs a fixed computation (`src/work.rs`) on a thread pinned to processor 0 for three seconds, then the same on processor 1, at the highest thread priority. Around each run it reads each processor's own accounting (`NtQuerySystemInformation`, `SystemProcessorPerformanceInformation`: user time and interrupt count), and afterwards computes the same number of blocks on an unpinned thread to compare sums.

It writes `D:\MPTEST.TXT`, one `MPTEST:` line a processor: whether the affinity call took, the blocks and sum, the processor's user time against the window it ran in (`share ok` when at least half), and both processors' interrupt counts over the window. `share ok` on processor 1 means its clock tick reached it and the kernel charged the pinned thread's time there. The last line is `MPTEST: done`.

Imports `kernel32` and `ntdll` only; no C runtime, no `.bss`. Logic (`work`, `perf`, `report`) is host-tested (`drivers/test.sh -p mptest-app`); the Win32 side is `src/app.rs`, built only for the NT target. Build and check: `build.sh` in the toolchain image, or `tools/build drivers`.
