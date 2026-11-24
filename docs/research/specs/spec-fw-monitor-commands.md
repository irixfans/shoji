# O2 PROM `firmware` segment (4.18): the command monitor

Covers the module `monitor-commands` of the segment loaded at `0x81000000`: the `>` prompt loop, the line parser (quotes,
`$name` expansion, words), the command table and the small command bodies `help`, `version`, `init`, `exit`, `reboot`,
`auto` and `ls`, plus the number-suffix, range and memory-range helpers that the memory commands and the program loaders
share. Addresses are run-time addresses of the segment. Written from the shipped 4.18 segment, from stock routines run
under Unicorn (MIPS IV, big-endian) with their callees patched to answer, and from serial-console dialogues played against
the stock PROM and ours on QEMU's `o2`. 4.8 was not compared.

The Unicorn recording is `windo2/prom/firmware/tests/monitor_stock.txt`, written by
`windo2/prom/firmware/tests/record/monitor_stock.py`; a fresh recording from the stock segment reproduced the earlier lines
byte for byte before the table and range-status records were added. Grades follow the project's six: **established** =
read in the instructions and reproduced by a stock run; **observed** = seen in a stock run (Unicorn or QEMU); **inferred** =
read from the instructions with no run behind it; **not run** = read, never run.

## Code and data

| Item | Address | Notes |
|---|---|---|
| `version` and `init` handlers | `0x810002fc`, `0x8100033c` | |
| Memory-range check, `reboot` handler | `0x81039980`, `0x81039a80` | |
| Prompt loop | `0x8103dec0` | |
| Word splitter, next word, command lookup, usage printer, `help`, range parser | `0x8103e0d4` to `0x8103e5f8` | |
| Variable expansion, variable name, quoted text, parse-failure exit | `0x8103f350` to `0x8103f830` | |
| `auto`, `exit` handlers | `0x81045510`, `0x81045dd0` | |
| Number-suffix parsers | `0x81046e00`, `0x81046e98`, `0x81046eb8` | |
| `ls` handler | `0x81048400` | one `0x600`-byte frame |
| Command names and usage text | `0x81048e70` to `0x81049234` | read-only data |
| Command table | `0x81054100` to `0x81054250`, plus a closing entry | data chunk |

## Command table (observed)

The table is 28 entries of three words, command name, handler and usage text, in the order below, followed by a closing
entry at `0x81054250`: a null name, a null handler, and a usage pointer that points at an empty string (`0x81049230`). The
walkers stop at the null name; the usage word of the closing entry is never printed. A leading dot in a name hides the
command from `help`, and lookup ignores that dot, so `dump` finds `.dump` while `.dump` finds nothing.

`auto`, `boot`, `.checksum`, `date`, `.dump`, `exit`, `.fill`, `get`, `put`, `.g`, `.p`, `.go`, `help`, `.?`, `init`,
`hinv`, `ls`, `passwd`, `.play`, `off`, `printenv`, `.reboot`, `resetenv`, `resetpw`, `setenv`, `single`, `unsetenv`,
`version`. `get` and `.g` share a handler, as do `put` and `.p`, and `help` and `.?` (the usage text of the second of
each pair is its own, except `get`/`.g` and `put`/`.p`, whose text is identical). Each entry's name, usage text and stock
handler address are in the recording (`cmd` lines). The build check `monitor` in `windo2/prom/tools/check_firmware.py`
compares the built table with them: the names, the usage text, and for each handler that the item the address map puts
at the stock handler address is the item the table points at.

The handlers of `boot`, `.go` and `single` (boot and start system), `date`, the memory commands, `hinv`, `passwd` and
`resetpw`, `printenv` and the other environment commands belong to modules that are separate rebuilds. Until each lands
it is a stub that stops the machine when called.

## The prompt loop (`0x8103dec0`)

Arguments: the command table, the prompt text, a flag that lets an unknown name run as a program, and an optional second
table. The `menu` module calls it with the prompt `> `, programs allowed and no second table.

Each pass: save the stack position for the parse-failure exit; send the console a prompt-flag ioctl (`0x740b`, value 1);
print the prompt; read a line. End of input returns 0 to the caller. Then:

- A line equal to `!!` (the first three bytes compared, so exactly `!!`) when a previous line is saved runs the saved line
  again: it is expanded and split, then printed back with a newline. With nothing saved, `!!` is an ordinary word.
- Any other line is expanded and split. A line with no words ends the pass and is not saved. Otherwise it is saved raw,
  before expansion, as the line `!!` repeats. A line that fails to parse prints its message and ends the pass without
  being saved.
- The first word is looked up in the table, then in the second table when one was given. The handler is called with the
  word count, the word vector, the environment table and the first table. A nonzero return prints the command's usage
  line (`Usage: ` and the usage text).
- With no match and programs allowed, the loop sets the variable `kernname` to the word and asks the ARCS loader (the
  routine that executes a program by name, `0x81014c6c`) to run it with the word vector and the environment table. If the
  loader returns 14 (no such file), the loop prints `Unable to execute <name>: <error text>`; any other result prints
  nothing more (the loader prints its own lines). With programs not allowed it prints `<name>: Command not found.`

Observed (QEMU, dialogues a to g below): the prompt, `!!` with and without a saved line, empty lines, blanks around words,
and the usage and `Not a command` replies. Not run: the second table (nothing passes one), the program path (stock's own
run is observed: for an unknown name the loader prints `Cannot load <name>.` and `No default device and path in
environment.` before the loop prints `Unable to execute <name>:  invalid argument`, but that needs the boot module, which
is a stub here), and a handler that returns nonzero.

## Line parser

Observed in the Unicorn recording: 222 expansions, 28 word splits, 43 number suffixes (20 32-bit, 23 64-bit), 100 ranges
and 66 command lookups.

- **Expansion** (`0x8103f350`). `$name` and `${name}` become the variable's value, and `\` keeps itself and the next
  character. Single-quoted text is copied with its quotes; a double-quoted part is expanded inside its quotes and kept with
  them. An undefined variable fails with `$variable not defined`; a quote with no end fails with `quote syntax`; an
  expansion that fills the 127-character buffer fails with `Line too long`. Inside double quotes a `$` after a backslash
  still expands.
- **Quoted text** (`0x8103f734`) and **variable name** (`0x8103f644`). The first runs from a quote to its match, keeping
  a backslash and the character after it; the second is the braced text, or the letters and digits
  after the `$`. Stock reads one byte past the end of the line when it ends in a backslash inside a quote
  (inferred from the instructions); ours stops at the terminator.
- **Next word** (`0x8103e160`). Skips white space, then takes characters up to white space; quoted parts join the word
  without their quotes, and an unclosed quote runs to the end of the line. A word that fills the 127-character buffer
  fails with `Line too long`; an empty word gives null and the splitter returns 0 for the whole line.
- **Split** (`0x8103e0d4`). Clears a word table and appends each word. The count sits at byte 1132 of the 1136-byte table.
- **Failure exit** (`0x8103f7f8`). Prints the message and jumps back to the top of the prompt loop. Calls into it from
  other modules (the loaders expand and split path lists) reach the monitor's prompt the same way.

## Commands

- **help** (`0x8103e3bc`). With no words prints `Commands:` and, for each entry without a leading dot, a tab and its usage
  text. With words prints each word's usage line, or `Not a command: <name>`. Observed (dialogues a, b, c, e).
- **version** (`0x810002fc`). Prints two blank lines, `PROM Monitor (BE)` and the text the version-segment finder returns.
  Observed (dialogues a, d, g).
- **init** (`0x8100033c`). Calls the first-stage entry at `0xbfc00100` with reason 7 and 0. The PROM restarts, runs its
  diagnostics banner and returns to the menu. Observed (dialogue g).
- **exit** (`0x81045dd0`). Calls the ARCS interactive-mode stub, which returns to the menu. Observed (dialogue d).
- **reboot** (`0x81039a80`). Calls the hard-reset helper at `0x81002e24` and, if it returns, prints `Software reset not
  available on this CPU.`. On QEMU's `o2` the reset ends the virtual machine, for stock and for ours alike, so the console
  shows only the echoed command (dialogue h); the message is read from the instructions only.
- **auto** (`0x81045510`). With the environment variable `VERBOSE` at zero and the graphical menu enabled, switches the
  console to menu mode; otherwise turns terminal attributes on and hides the cursor. Starts the system (with nothing named),
  then a newline, the console mode switch to the interactive stub, cursor shown, `Unable to boot; press any key to
  continue: `, one key, a newline, and returns to the menu through the stub. Read from the instructions only; the start-system
  path is another module's.
- **ls** (`0x81048400`). Lists each directory named; with no words it takes the list from a routine of the boot module that
  builds the default path variable and splits it (printing `No path information in environment.` or `Invalid path
  information in environment.` and returning 1 when the list is missing or empty). For each name it opens the directory (mode
  7). Error 18 (not a directory) opens the name with a slash appended and, if that fails, reports the original error;
  error 20 (no media) is silent; any other error is reported with the name through the error-text routine. A directory
  prints `<name>:` and its entries four at a time, as `<name>` separated by two spaces and wrapped before a name that would
  pass column 78; the listing ends with a newline if anything was printed. An entry whose name is longer than 32 characters
  ends the listing at once, without that newline or the status check. A read error other than 18 is reported, and the
  directory is closed, a close error being reported too. Observed in dialogue f: a name that is not a device, a serial
  device (not a directory) and a disk path with no disk. The listing itself, the 18 retry and the long-name stop are read from
  the instructions only: QEMU's `o2` has no disk in these runs. The slash retry copies the name into a 148-byte buffer with
  no length check; stock does the same, and ours keeps the buffer size.

## Number suffixes (`0x81046e00`, `0x81046e98`, `0x81046eb8`)

Observed: 20 and 23 recorded texts for the 32-bit and 64-bit forms. The number is read with the library parser. A following
`K` or `k` multiplies it by 1024, `M` or `m` by 2^20, `P` or `p` by 4096, and the suffix character is passed over; any other
character leaves the value as parsed. The 32-bit form shifts, so it wraps; the 64-bit form multiplies the two-word value
(high word first). `0x81046e98` is the 32-bit form again.

## Range (`0x8103e4c8`)

Observed: 100 recorded ranges (the forms `START`, `START#COUNT` and `START:END` at unit sizes 1, 2, 4, 8 and 4096). The start
is rounded down to a multiple of the unit size. A count is a number with an optional suffix; the `:` form gives
`((end rounded down) - start) / unit` with a signed divide. A count of 0 becomes 1. The result is start, count and unit size
in three words, and the return is 1; trailing text, or a character that is not `#` or `:`, returns 0. A zero unit size, or the
lowest span over a unit of minus one, stops the CPU at the divide in stock (no recorded run has a zero unit; **inferred**);
ours stops through the named unreached marker on MIPS.

## Memory-range check (`0x81039980`)

Takes an address and a length. Addresses outside `0x80000000` to `0xbfffffff` return 0. Otherwise the physical address
(`address & 0x1fffffff`) is looked for in the memory descriptors, taking the first whose page range starts at or below it
and whose end is at or above `physical + length` (both sums wrap, as in stock); no such descriptor returns all ones. A
descriptor of type 3 returns 0; any other type returns 1. The loaders call it to refuse a range that is not in free
memory. **Observed**: 714 recorded calls over six scripted descriptor lists (empty, one node, a type-3 node before a
type-1 one, two disjoint nodes, a node at the top of the window, a node of zero pages), eleven or more addresses and seven
lengths each, with the routine that walks descriptors replaced by one that hands out the scripted list.

## Dialogues against the stock PROM

`windo2/prom/tools/run/mon-dialogues.sh` plays serial dialogues through `dlg.sh`: menu item 5 enters the monitor, each line
is sent and the `> ` prompt awaited. The console bytes of our firmware segment, packed with our first stages
(`console=d`, `AutoLoad=No`), are compared with the stock image's on QEMU's `o2` (R10000 offering, `--icount 3`,
`--rtc vm`). The password check is a stub on this branch's base and stops the run at `Option? 5`; the runs below used a
local build whose check returned "passed", and that build is not committed. All results are one run each, byte for byte.

| Dialogue | Covers | Result |
|---|---|---|
| a | `?`, `help` with no, one, several and unknown words, `help ?`, blanks around words, `!!`, an empty line, `version` | identical, 1598 bytes |
| b | single and double quotes, backslashes, `$name`, `${name}`, quotes inside a word | identical, 1041 bytes |
| c | undefined variables, a lone `$`, `$$`, an expansion past the limit, a 124-character word, `!!` twice after a failure | identical, 1107 bytes |
| d | `version`, `exit` back to the menu, entering again, `help exit`, `!!` | identical, 770 bytes |
| e | `help` for the dot-hidden commands, and `.dump` with its dot | identical, 1382 bytes |
| f | `ls` on a bad name, a serial device, a disk path with no disk, and a bad name before a serial device | identical, 521 bytes |
| g | `init`, the restart banner, the menu, entering the monitor again | identical, 730 bytes |
| h | `reboot` (typed by hand, not in the script) | identical, 284 bytes: the echo, then nothing |

## Not settled

- Handlers of other modules, the program path of the loop, `auto`, and the `ls` listing, which no run reaches.
- 4.8's monitor.
