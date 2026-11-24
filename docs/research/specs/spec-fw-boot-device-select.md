# O2 PROM `firmware` segment (4.18): install device selection

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the two routines at `0x81046658` and `0x81046740` do, in our words: building the ARCS path of a tape drive, CD-ROM
drive or network adapter found in the configuration tree, and asking which of several such drives to install from.
Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, addresses are run-time addresses;
data sits 8 bytes (read-only chunk) and 0x10 bytes (data chunk) later in the file than at run time, see the load map)
and from running both stock routines under an emulator on scripted trees, environment and answers. Grades:
**established** = read in the instructions and reproduced by running the stock routine, compared with the Rust line by
line; **inferred** = what a value or a neighbouring routine means; **not run** = read in the instructions, no input
reached it.

Rebuilt in `windo2/prom/firmware/src/boot_device_select.rs` (numbers in `boot_device_select_regs.rs`); its host test
replays `tests/boot_device_select_stock.txt`, recorded by `tests/record/boot_device_select.py`.

## Who calls what (established, by call sites)

`0x81046658` (the module map calls it `partition`; here `drive_path`) takes one argument, a node of the configuration
tree, and returns the address of a string. It has three callers: two in the menu code at `0x81013d4c` and `0x810140f4`
(not rebuilt) and the chooser below. `0x81046740` (the map's `warning`; here `choose_install_drive`) takes nothing and
returns a path or 0. No direct call to it (`jal`) was found in the 4.18 firmware text; neither routine is reached by the stock boot to
the first `Option? ` prompt, so a stock console run does not cover either.

They call: the hardware inventory's path builder (`0x810456e4`), `getenv` (`0x81040850`), `strcat` (`0x81046be0`), the
zeroing `memset` (`0x81040d28`), the console `printf` (`0x810442dc`), the tree accessors `GetChild` (`0x8100bfc0`) and
`GetParent` (`0x8100bfdc`), the class search (`0x810469bc`) and two text-input routines (`0x81047090`, `0x810471f8`).

`0x8100bfdc` is the ARCS `GetParent`: two instructions, `jr ra` with a load of the word at offset `0x24` of the node
in its delay slot, and `0x24` is the parent link of the node layout the tree module uses. Running the chooser on trees
whose controller type decides the printed label shows it (established). The map's note that the routine was "not run
in the stock boot" is true of the boot, not of these callers.

## The node fields used (established)

A node's type is the word at offset 4 and its class the word at offset 0. Type `0x11` marks a CD-ROM and type `0x14`
a network adapter; nothing else about types is asked here. The names of the other types are not needed and not
guessed.

## The path of a drive (`0x81046658`; established)

1. Ask the inventory's path builder for the text of the node's place in the tree. It builds that in its own fixed
   buffer and returns that buffer's address (0 if the text is empty, which this routine does not check; a null result
   would be written through).
2. The node is a CD-ROM when its own type is `0x11`, or, when it is not, when its parent's type is. The result is stored
   in a word (`0x81072f70`) whose value is rewritten at every call and that nothing in the firmware text reads.
3. For a CD-ROM, append `partition(8)` to the buffer.
4. If the node's own type is `0x14`, append `bootp()`; then look up the variable `netinsthost`. When it exists (an empty
   value counts) append its value, then look up `netinstfile`, and when that exists append `:` and its value. The file
   is looked up only if the host was found, so a file without a host adds nothing.
5. Return the buffer address.

Steps 3 and 4 are independent: a network adapter under a CD-ROM controller gets both suffixes, `partition(8)` first.
The buffer keeps its text until the next call to the path builder.

## Choosing a drive (`0x81046740`; established)

1. Clear the count and the 16-word result table of the class search, then run the class search from the first node of
   the tree (`GetChild` of nothing is the root's first child).
2. If the count is 16 or more, print the two lines `warning: too many tape/CD drives present.` and `warning: only 16
   supported.` (the second takes the number 16 from the code).
3. One drive: return its drive path with no question. Fewer than two (none): return 0.
4. Otherwise ask, in a loop:
   - Print `Select device for installation: ` and a newline, then one line per drive, numbered from 1: `N - KIND PATH`,
     where KIND is `CD-ROM` when the drive's **parent** has type `0x11` and `tape` otherwise, and PATH is the inventory's
     path text of the drive (the CD-ROM suffix is not added in this list).
   - Print `which? `, read one console line, print a newline.
   - Split the line into white-space-separated words. If there is not exactly one word, or the word has a second
     character, ask again from the top (no message).
   - The word's only character decides: an empty word or a newline counts as 0, a digit as its value (`0` to `9`).
     A value of 1 up to the count returns the drive path of that table entry. Any other value prints `N is not a valid
     selection` and then the range line. A character that is not a digit prints the range line alone.
   - The range line is `Please enter a number between 1 and COUNT.` After it the loop starts over.

Only the numbers 1 to 9 can be chosen: a second character is rejected before the digit is read. Stock contains a loop
that accumulates several digits; with a one-character word it runs once, so the Rust has no loop (read from the
instructions; the second character is checked first at `0x810468b4`).

The line buffer is 128 bytes and the word buffer the 128 bytes after it, both on the routine's stack and not cleared
between questions. The splitter writes the word buffer only when the line has a word, so a stand-in that returns a
count of 1 with an empty word leaves the previous question's second byte in place; the real splitter always writes a
non-empty word when it returns 1 (inferred from its instructions).

## Strings (established)

Exact text, with the run-time address of each message's first byte. The file offsets of the read-only chunk are 8 bytes
later than the run-time addresses.

| Address | Text |
|---|---|
| `0x81053b88` | `partition(8)` |
| `0x81053b98` | `bootp()` |
| `0x81053ba0` | `netinsthost` |
| `0x81053bac` | `netinstfile` |
| `0x81053bb8` | `:` |
| `0x81053bbc` | `warning: too many tape/CD drives present.\nwarning: only %d supported.\n` |
| `0x81053c04` | `Select device for installation: \n` |
| `0x81053c28` | `%d - %s %s\n` |
| `0x81053c34` | `CD-ROM` |
| `0x81053c3c` | `tape` |
| `0x81053c44` | `which? ` |
| `0x81053c4c` | `\n` |
| `0x81053c50` | `%d is not a valid selection\n` |
| `0x81053c70` | `Please enter a number between 1 and %d.\n` |

## The text-input routines it calls (inferred, read only)

These belong to the text-prompt module and were replaced by scripted stand-ins in the recording, not run. Read from
their instructions only:

- `0x81047090(buffer)` reads console characters until a carriage return or newline, stores each and echoes it, and
  ends the buffer with a zero; a newline is echoed. Backspace (8) and delete (`0x7f`) erase the last character with
  backspace, space, backspace; `0x15` erases the whole line the same way; `0x04` and `0x1b` call a routine at
  `0x810464fc` with 1, not followed. It stops after 127 characters. It returns 0 and the chooser ignores that.
- `0x810471f8(line, word)` walks the line, skipping characters of the white-space class of the character table, copies
  the first word to `word` with its terminator and returns the number of words in the line.

## What was run

`tests/record/boot_device_select.py` runs the stock `0x81046658` and `0x81046740` under Unicorn on 31 scripted
scenarios (34 calls, 487 logged calls): CD-ROM, a node under a CD-ROM, tapes, a type neither, the flag following the
last node; a network adapter with no variables, with a host, with host and file, with a file only, under a CD-ROM, and
with empty values; the chooser on trees with no controller, controllers of the wrong type or class, a controller with
no children, one drive, two, nested controllers, two drives of one controller, 9, 10, 15 and 16 drives; and answers
that are missing, have two words, an empty word, a newline, two characters, `0`, a number past the count, a letter and
the characters on either side of the digits. The stand-ins for the path builder, `getenv`, `printf`, the line reader
and the splitter log each call; the class search, `GetChild`, `GetParent`, `strcat` and `memset` run as they are in
the segment. After each call the recording dumps the return value, the flag, the class-search count and table and the
text in the path buffer. The Rust replays each scenario on a model of the same stand-ins and compares them; all agree.
Mutating the Rust in six places (a bound, a parent test, the second-character check, the host test, the newline print and
the empty-answer case) each fails the replay.

## Differences kept, and what was not run

- More than 16 drives. The stock class search keeps appending past its 16-word table (the next word is the count, and
  those after it other statics) and the chooser then lists `count` entries by reading past the table. The Rust search
  drops the extras and the chooser lists the 16 kept. Not run: the stock result is memory beyond the table.
- A node whose path text is empty gives a null path pointer; stock appends to address 0. Neither is run.
- A node with no parent: `GetParent` returns 0 and stock reads the word at offset 4 of address 0. The Rust does the same
  read. Not run.
- The line reader and splitter are inferred (above), not run, until the text-prompt module is rebuilt and checked.
- Nothing reaches the chooser in a stock boot; whether the menu code calls it is inferred from there being no call site.
