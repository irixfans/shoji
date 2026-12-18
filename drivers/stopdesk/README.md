# stopdesk

`stopdesk.exe`, a Win32 program that takes the desktop to a kernel STOP screen, for `tools/bootcheck/boot indy-stop`. After logon it parks the pointer at (200, 700), draws a white bar above the
taskbar and waits for the host to save the desktop and press Ctrl (`ack` on its command line; without it, a fixed minute). It then enables the shutdown privilege and calls `NtRaiseHardError` with status
`0xC000021A` and the shutdown option, which makes the kernel bug-check (STOP `c000021a`, "{Fatal System Error}", observed on NT 4.0 build 1381 service pack 1). The kernel then calls the HAL's `HalDisplayString`, which hands the screen from `newport.dll`
and the miniport's reset routine back to the HAL's console: the check saves that screen and requires blue where the desktop, the taskbar, the bar and the pointer were.

With `busy` on the command line (`STOP_BUSY=1 tools/bootcheck/boot indy-stop`) a second thread pushes 1280 by 64 images and fills blocks on the screen DC from 600 ms before the hard error, so the bug check lands while `newport.dll` is drawing.

With `cut` on the command line the program first sends the display driver `ESC_CUT` (`ExtEscape` 0x1F04), which `odsy-cut.dll` answers by storing a colour command's header with no operands into the board's command FIFO (`mgras-cut.dll`: the header of a register write with no value), and then raises the hard error: the STOP screen must still draw (`octane2-vpro-stop-cut`, `fuel-vpro-stop-cut`, `octane-impact-stop-cut`, `origin2000-impact-stop-cut`). Any other display driver ignores the escape.

Imports `kernel32`, `user32`, `gdi32` (`ExtEscape` too) and `ntdll` (`NtRaiseHardError`, `RtlAdjustPrivilege`); no C runtime, no `.bss`. Product: any head whose HAL console takes the screen back (run on the Indy's Newport only).
Build and check: `build.sh` in the toolchain image, or `tools/build drivers`. Sources: the NT 4.0 native API as `ntdll.dll` exports it; the status and its text are the kernel's own, read off the screen.
