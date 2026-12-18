# os-type-nt

`os_type.exe`, a Win32 console program that sets the machine's `os_type` byte through the HAL and restarts, so the PROM boots IRIX or NT next. It replaces `osmode.exe`, the native program that stood in for `autochk.exe`: no stock Microsoft file is replaced, and the program carries its own name.

```
os_type                 show os_type
os_type nt|irix         ask, set it, read it back, restart
os_type irix /y         the same without asking (restart forced)
os_type irix /y /stage  also set OSMODE, the Origin 300 stage's page that its way back to IRIX reads
os_type var NAME        show another firmware variable (COUNTDOWN, say)
os_type var NAME VALUE  set it and read it back; with /y, restart
```

It enables the privilege that guards firmware variables, calls `NtSetSystemEnvironmentValue` and `NtQuerySystemEnvironmentValue` (imported from `ntdll.dll`, which reach `HalSetEnvironmentVariable` and `HalGetEnvironmentVariable`; `SetFirmwareEnvironmentVariable` does not exist before Windows Server 2003) and restarts with `ExitWindowsEx`. Imports: kernel32, user32 and ntdll only. It prints each step on its console, so a check starts it with the output appended to a file on `D:` and reads that file off the disk after the run.

If a later step fails after `os_type` is written (`OSMODE` not set, `ExitWindowsEx` refused or vetoed), the new `os_type` value stays in place and the tool exits 1 without restarting.

The Origin 300 checks `origin300-return` and `origin300-os-type` start it from the SOFTWARE hive's Run key through `OSTYPE.BAT` (see `tools/bootcheck/boot`). A real install would ship it in `$OEM$\$$\SYSTEM32` ([the design](../../docs/designs/oem-driver-install.md#39-the-os_type-tool-and-the-bench-programs)).

Build: `build.sh` in the toolchain image, or `tools/bootcheck/stage-build`, which leaves `os_type.exe` in `BUILD/tests`. Host tests (the command line and whether to restart): `cargo test` in this directory.
