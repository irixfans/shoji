# gdiscene

`gdiscene.exe`, a Win32 program that draws a fixed scene on the screen DC: one full-screen 8-bit image, 1,000 solid 64x64 `PatBlt`s, 1,000 64x64 screen-to-screen `BitBlt`s and
500 lines of `TextOut` in the system font, all from a fixed generator, so two display drivers' screens can be compared by hash ([graphics design, 8](../../docs/designs/graphics.md#8-order-of-work-and-proofs)).
It parks the pointer under the taskbar, reads the driver's counters after each part (`ExtEscape` 0x1F01), draws a white bar above the taskbar when done, then moves the pointer to (400, 300) and (1000, 700), each time drawing a red or green bar once the pointer has settled so the host can save the
screen, and a minute later sends the counts (and the pointer counters: images taken, moves, images declined, board revision) to the serial line (0x1F03; the HAL takes the screen to print them, so the host saves the screen first). A driver without the escapes just draws.

With `ack` on its command line (the Indy check passes it) the program holds the white bar and each pointer bar until the host has saved that screen and pressed Ctrl (`GetAsyncKeyState`), so a slow host cannot see a later step; without it the waits are fixed sleeps, as the O2 checks run it.

After the logon wait it looks for the first-logon Welcome box (a window titled `Welcome`, up to 60 s) and closes it before drawing: the box opens at a time the Run value does not fix, and one that opened after the scene would cover part of the scene area and change the screen hash. Its wait-and-close logic is `src/welcome.rs`, host-tested (`drivers/test.sh -p gdiscene-app`); the rest is `src/app.rs`, built only for the NT target.

Started by the bench INF's Run value (`D:\BENCH.BAT`) in the checks that run it. Imports only `kernel32`, `user32` and `gdi32`; no C runtime, no `.bss`.
Build and check: `build.sh` in the toolchain image, or `tools/build drivers`. The Indy, Indigo2, O2 and Origin checks run it.
