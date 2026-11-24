# O2 PROM `firmware` segment (4.18): halt, power-off, restart and unable-to-boot handlers

Written from the shipped 4.18 `firmware` segment (flat image at run-time addresses, load `0x81000000`). The stock
routines were run under Unicorn (MIPS IV, big-endian) with their callees patched to log and answer. The recording is
`windo2/prom/firmware/tests/halt_restart_stock.txt`, made by `windo2/prom/firmware/tests/record/halt_restart.py`. Grades
follow the project's six: **established** = read in the instructions and reproduced by the stock run; **observed** =
seen in a run; **inferred** = what a name means; **not run** = read, never run by the stock boot to the menu.
The stock boot to the menu never reaches these routines (manifest `halt-restart`, not executed).

## Dispatch (established)

The start-reason dispatch (`0x81000848`, see `start-main`) indexes an eight-word table at `0x8104938c` (run-time
address; the table words are read from the image at the rodata offset, see the caution below):

| Reason | Table entry | Path | Handler |
|---|---|---|---|
| 0, 1 | `0x81000870` | audio set-up, autoboot check, menu | (start-main) |
| 2 | `0x81000880` | menu only | (start-main) |
| 3 | `0x81000890` | audio set-up, then `reason_power_off_message` | `0x81000654` |
| 4 | `0x810008a8` | audio set-up, then `reason_power_off` | `0x810006d4` |
| 5 | `0x810008c0` | audio set-up, then `reason_restart_message` | `0x810006f4` |
| 6 | `0x810008d8` | `reason_unable_to_boot`, no audio set-up | `0x81000768` |
| 7 | `0x81000878` | autoboot check, menu (no audio set-up) | (start-main) |

The audio set-up is `av_volume_init(1)` (audio-chime). After a handler returns, every reason in the table reaches the same
tail: `assert_fail("IMPOSSIBLE", "finit.c", 593)`, which formats and panics. Reasons 8 and above return from the dispatch
without the tail (not rebuilt; start-main keeps its unreached stop there).

Strings (copied from the image, NUL-terminated): the power-off text (also the power-off dialog), the restart dialog text,
`Unable to boot; press any key to continue: ` (trailing space), the assert expression `IMPOSSIBLE`, and the file name
`finit.c`. The restart dialog's buttons are the two-word list `1, -1` (established by the words at `0x81054268`).

## Handlers

### `reason_power_off_message` (`0x81000654`)

If the current console is not a display: print the power-off text, wait for one key, print a newline. Otherwise, if the
graphical menu is enabled, switch the menu to graphical mode with flags 1, then show the power-off dialog with no buttons,
kind 0 and flags 3. In both cases the routine then calls the hard reset (`cpu_harreset`) and returns.

### `reason_power_off` (`0x810006d4`)

Calls `power_off` with the first argument register unchanged. Its value is what the audio set-up left in that register: on
the stock dispatch path with no audio codec it is `0x81050000` (established, from the stock run through `av_volume_init`).
The audio-chime rebuild must leave the same value when no codec is present, or the Rust names that value explicitly.

### `reason_restart_message` (`0x810006f4`)

If the graphical menu is enabled, switch it to graphical mode (flags 1). Show the restart dialog with the two-button list
and flags 3. If the graphical menu is enabled, switch back to text mode with flags 2. Then run the autoboot check and the
maintenance menu loop, which does not return.

### `reason_unable_to_boot` (`0x81000768`)

If VERBOSE (the word at `0x810720d4`, which the loader recorder names VERBOSE (inferred)) is zero and the graphical menu is enabled, switch
the menu to text mode (mode 1, flags 0); otherwise turn on the terminal attributes and hide the cursor. Then start the system
with three zero arguments. If that returns nonzero: print a newline, switch the console to cooked mode through the
enter-interactive routine (mode 1, quiet 1), show the cursor, print the unable-to-boot text, wait for one key, print a
newline. Finally call the enter-interactive routine (`0x81000578`, which calls the firmware vector).

### `reason_restart_first_stage` (`0x81000820`)

Jumps to the first stage at flash `0xbfc00000` with arguments 7 and 0. Not called by the dispatch; its callers are not
in the segment (vector use, inferred).

## Callees and what this module needs from them

| Callee | Address | Module |
|---|---|---|
| `console_is_display` | `0x81046494` | console-open |
| `graphical_menu_enabled`, `set_console_menu_mode` | `0x810463b0`, `0x81046414` | menu-loop |
| `printf_console`, `getchar_console`, `putchar_console` | `0x810442dc`, `0x81043720`, `0x810439d4` | libc-stdio |
| `printf_with_newline_handling`, `console_mode_switch`, `terminal_*` | `0x8104584c`, `0x81043560`, `0x810457dc`, `0x8104577c`, `0x810457ac` | libc-stdio |
| dialog | `0x8103bac8` | gui-toolkit |
| `autoboot_check`, `maintenance_menu_loop` | `0x81039ac0`, `0x810000e0` | autoboot-check, menu-loop |
| `start_system` | `0x81045a20` | boot-start-system (not rebuilt) |
| `cpu_harreset`, `power_off` | `0x81002e24`, `0x81002f60` | power-off-reset (not rebuilt) |
| `assert_fail` | `0x81003f5c` | assert-panic |

The two not-rebuilt callees are called through the stubs the firmware crate keeps for them; reaching one stops the
machine. The power-off and reset routines are not verified here: this module's contract ends at the call.

## Verification

`halt_restart_stock.txt` holds, per scenario, the calls in order with their arguments (string arguments by label),
for 11 handler scenarios and 4 dispatch scenarios (reasons 3 to 6 through the real audio set-up). The Rust host test
(`windo2/prom/firmware/src/halt_restart.rs`, `tests`) runs the same scenarios on the Rust routines with logged stand-ins for
their callees and compares line by line; it also compares the string bytes with the stock recording. A mutation of one
flag makes it fail.

## Cautions

- Ghidra's listing of the rodata chunk is 8 bytes early (the load map gives the rodata chunk an 8-byte file offset, and
  the listing does not apply it). The dispatch table and the strings above were read with the offset applied.
- The power-off routine's behaviour on real hardware, and what the RTC does on power-off, are not established here.
- Not run: the reasons 0 to 2 and 7 (start-main), and reason 8 and above.
