# rad4modes

`rad4modes.exe`, a Win32 program for the `origin200-rad4-modes` and `origin2000-rad4-modes` boot checks. It reads the display driver's modes with `EnumDisplaySettings`, asks for 1024 x 768 at
60 Hz (the RAD4's mode 9, which is not offered; NT 4.0 answers success and sets the listed 70 Hz mode), then sets each listed mode with `ChangeDisplaySettings`, the one NT booted in last. In each mode it reads the size,
depth and refresh back from the screen DC, draws a fixed pattern and holds it until the host has saved the screen and pressed Ctrl (at most 5 minutes). Each
result goes to `D:\RAD4MODE.TXT` as it happens.

The pattern is a grey screen, white 16-pixel columns and green 8-pixel rows every 64 pixels, and a 64 x 64 square in the top left corner whose colour names the step.
`tools/bootcheck/test_bootcheck.py` builds the same picture and holds the check file's hashes to it.

Built by `tools/bootcheck/stage-build`.
