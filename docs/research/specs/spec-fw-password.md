# O2 PROM `firmware` segment (4.18): the password commands, the password prompt and the scrambled store

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, image sha256
`11230c35...`), from a Unicorn run of the stock scrambling and format routines against recorded inputs
(`windo2/prom/firmware/tests/password_stock.txt`, recorded by `tests/record/password.py`) and from serial-console
dialogues on QEMU's `o2` against the stock image and the rebuilt segment (below). Addresses are run-time
addresses. Grades: **established** = read in the instructions and reproduced by running the stock routine against
recorded inputs; **observed** = seen in a stock dialogue on the model, and the rebuilt segment printed the same
bytes; **inferred** = what a register, value or name means; **not run** = read in the instructions, never executed
in this work. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{password,password_scramble,password_regs}.rs`. The stock routines are
`0x810258a0` to `0x81026150`.

## What the module holds

The PROM keeps one environment variable, `passwd_key`. Its value is the scrambled form of the password (16
letters and a zero byte, 17 bytes), or empty for none. The PROM keeps a copy of it in RAM (`PASSWORD_KEY`, 20
bytes), made the first time the prompt check runs. The PROM never stores the typed text.

| Stock address | Routine | Grade |
|---|---|---|
| `0x810258a0` | `passwd` command | observed |
| `0x810259d0` | `resetpw` command | observed |
| `0x81025a4c` | stored-format check (`1` when the text is not a stored password) | established; nothing calls it |
| `0x81025b00` | the prompt check, called by the menu before a protected item | observed on the text console; display console not run |
| `0x81025cf8` | scrambling (`typed` to 17 bytes) | established, and observed through `passwd` and the prompt |
| `0x81025edc` | line reader for the prompt and the new-password prompts | observed on the text console; dialog field not run |
| `0x81026060` | driver of the null device | observed for close; read not shown |
| `0x810260a8` | `null(` device keyword | observed; allocation failure not run |

Nothing in the segment calls, jumps to or holds the address of the format check (the instructions and the data
were scanned for all three), so the rebuilt segment keeps it and no dialogue can reach it.

## Scrambling (established)

Only the first eight characters of the typed text count; a shorter text is padded with zero bytes. Each of the
eight is exclusive-or'ed with the fixed key `#!$%^&*@`. Each resulting byte then becomes two letters: the high
nibble is added to entry `2i` of the letter table `cafebabedeadbeef` and the low nibble to entry `2i+1`, each
byte in place (no carry into the next). The output is those 16 bytes and a zero byte. The recorded inputs
cover the empty and short texts, a text longer than eight characters, and the characters `0x01`, `0x7f`, `~`,
`!` and `q`. The scrambled form of `password` is `hdjeghgkfnemgmgj`; a dialogue below seeds that value and the
typed word is accepted (observed).

## Format check (established)

Returns `1` when the first 16 bytes are not all lower-case letters, or when the 17th byte is not zero; `0`
otherwise. The check looks at no byte past the 17th. The recorded inputs cover a valid text, an upper-case
letter, a `{` or `@` in place of a letter, a text with a letter `z` in place of the last letter (which is
still valid), a non-zero 17th byte, an empty string and a text of two copies of the stored form.

## Prompt check (`check_prom_password`; observed on the text console)

1. On the first call only, copy the `passwd_key` variable into `PASSWORD_KEY`. If its first byte is not a
   lower-case letter, clear the copy, so a stale or damaged value counts as no password. A seeded value starting
   with `A` sent the menu straight to the monitor, and `resetpw` then printed nothing (observed).
2. No password (first byte zero): return `1`.
3. Bypass jumper on (the console jumper bit in `gbe-display` reads zero): with a display console, show the
   notice "Warning: Password bypass jumper on.  Not enforcing PROM password." with one Continue button and
   return `1` (not run). With a text console, print a bell, the notice and two line feeds, and return `1`
   (observed).
4. Otherwise, with a display console, raise a dialog "Enter password:" with Accept and Cancel buttons and a
   text field 0xa0 wide (not run). With a text console, print "Enter password:" with no line feed (observed).
5. Read the typed text (below), scramble its first eight characters, close the dialog if one was raised, and
   return `1` when the scrambled text equals the copy, `0` otherwise. A wrong word sent the menu back to its
   list with no message; the right word, typed with a backspace and extra characters after the eighth, went on
   to the monitor (observed).

The check is the only place a typed password is compared, so the stored form is never printed.

## Reading a line (`read_password`; observed on the text console)

Input comes from the console. Backspace (`0x08`) removes the last character and, in a dialog, the shown
character. Line feed, carriage return and an unreadable console (`-1`) end the line. Any other character is
kept, up to 78 characters; past that it is dropped. A 100-character line ran in `sec-passwd-set`, but only its first eight characters can show in the console. In a dialog, each kept character shows as a space
in the field. Without a dialog, nothing is echoed and one line feed is printed at the end. The kept text is
copied into the caller's buffer, truncated to its size, and the byte after the buffer is zero.

With a dialog, the read also ends when a button is pressed. A press of the first button clears what was typed,
so the result is empty. The dialog branch is not run.

## The `passwd` command (observed)

1. With the bypass jumper on, print "Warning: Password bypass jumper on. Cannot set PROM password." and return
   `0`. Nothing is stored.
2. Ask "Enter new password: " and read a line. An empty line asks again.
3. Scramble it, ask "Confirm new password: " and scramble the second line. A mismatch goes back to step 2.
4. Set `passwd_key` to the scrambled text with the forcing setter. A failure prints "Failed to set password."
   and leaves the copy alone (not run). Success copies the new form into `PASSWORD_KEY`. Return `0`.

## The `resetpw` command (observed)

Set `passwd_key` to the empty string with the forcing setter. A failure prints "Unable to clear password." (not
run). A success prints "Password cleared." only when a password was held, then clears the copy's first byte, the
only byte the prompt check reads. The rest of the copy is left as it was. Return `0`. The word is printed after
a `passwd`, and not by a second `resetpw`; with the bypass jumper on, a seeded password still gets the word
(observed).

## The null device keyword (observed)

`null()` (the text after the keyword must be exactly `()`) makes a component record of 0x38 bytes with class
6, type 0x28, flags 0x60, version 1 and revision 10, whose driver is the null driver below, and returns it
through the caller's slot with status `0`. Any other text after the keyword gives error 7 (no such device);
a failed allocation gives error 0x10 (not run).

The null driver answers a read with zero bytes, frees the component on close and succeeds for every other
operation. Through the monitor, `ls null()` printed "null(): not a directory", `ls null(1)` "null(1): invalid
argument" and `ls null` "null: no such device", the same bytes in stock and rebuilt (observed).

## Dialogues

Each dialogue boots the same image twice on QEMU's `o2` (R10000 offering, console=d, AutoLoad=No, fixed emu id,
`--icount 3`, QEMU `bee53b3eb8f`), once with the stock segment and once with the rebuilt one, types the lines
below on the serial console and compares the console bytes. All eight were identical on the final build.
`password-clear-input` is the model's bypass-jumper input: `1` leaves the jumper off, `0` makes the PROM read it
as on. The seeded runs put `passwd_key` in the packed image's environment.

| Dialogue | Input, in order | Setting | Bytes |
|---|---|---|---|
| `sec-smoke` | `5`, `printenv passwd_key`, `resetpw`, `exit` | clear-input 0 | 533 |
| `sec-passwd` | `5`, `passwd` | clear-input 0 | 349 |
| `sec-passwd-set` | `5`; `passwd`, an empty line, `abc` then `abd`, 100 times `x` twice; `printenv passwd_key`; `passwd`, `ab` backspace backspace `xyz` twice; `printenv passwd_key`; `resetpw` | clear-input 1 | 532 |
| `sec-resetpw` | `5`, `passwd` with `abc` twice, `resetpw`, `resetpw`, `printenv passwd_key` | clear-input 1 | 396 |
| `sec-prompt` | `5`, `wrong`, `5`, `passworX` backspace `dQQ`, `resetpw`; `passwd_key` seeded to `hdjeghgkfnemgmgj` | clear-input 1 | 494 |
| `sec-bypass` | `5`, `resetpw`, `passwd`; seeded as above | clear-input 0 | 451 |
| `sec-damaged` | `5`, `resetpw`; `passwd_key` seeded to `ABCDEFGHIJKLMNOP` | clear-input 1 | 287 |
| `sec-null` | `5`, `ls null()`, `ls null(1)`, `ls null` | clear-input 1 | 388 |

Four more dialogues need only the menu, so they run on the rebuilt firmware without the other groups (observed;
the sources line of each Install screen differs, as stock lists the remote sources as `1)` and `2)` and the rebuild
prints `X)` while the Ethernet installer is not rebuilt, and the rest of the bytes are the same). They type a
line with Enter after `2`, and the install dialog's own prompt ends at `or <enter> to start: `, where Esc is sent.

| Dialogue | Input, in order | Setting | Result |
|---|---|---|---|
| `install-esc` | `2`, Esc; no password set | clear-input 0 | Install screen, back to the menu |
| `menu-pw-right` | `2`, `passworX` backspace `dQQ`, Esc; `passwd_key` seeded to `hdjeghgkfnemgmgj` | clear-input 1 | `Enter password:`, then the Install screen |
| `menu-pw-wrong` | `2`, `wrong`, `2`, an empty line; seeded as above | clear-input 1 | `Enter password:` and the menu again, both times, nothing printed |
| `menu-pw-bypass` | `2`, Esc; seeded as above | clear-input 0 | a bell, the bypass notice, then the Install screen |

`printenv passwd_key` printed nothing in either build, before and after a `passwd`; that is the environment
commands' behaviour, and a stored password shows only through the prompt and the word `resetpw` prints.

These runs used this branch joined with the command monitor, the environment commands and the flash writer
(each from its own branch), plus two local changes that were not committed: a stand-in for the menu's monitor
item (its banner and mode switch), and the `hinv` table entry pointed at `exit` so the joined read-only chunk
fits. The comparison does tell the builds apart: without the flash writer a `passwd` that stores stopped the
machine at an unrebuilt routine, and before the `null(` handler was wired `ls null()` did the same. A monitor
`exit` was not used after an environment write: on the stock PROM it raised a reserved-instruction exception
in the first-stage routine at `0xbfc015f4`, after `passwd` and after a plain `setenv` alike, so it is outside
this module.

## Not covered

- The dialog and notice paths of the display console, which need keyboard input on the graphical console that the
  serial dialogues do not give. The toolkit routines they call belong to `gui-toolkit`.
- A failing forcing setter or allocation, the dropping of characters past the 78th (not visible from the console), and a read of the null device.
- `passwd` and `resetpw` are reachable from the console only once the command monitor's table is on the branch, so this branch alone cannot play the dialogues above.
