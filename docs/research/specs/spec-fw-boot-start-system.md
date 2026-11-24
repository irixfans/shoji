# O2 PROM `firmware` segment (4.18): Start System, boot, single, go and the boot variable text

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the nine routines at `0x81045a20` to `0x81045dd0`, `0x810474a0` to `0x81047db0` and `0x81048d30` to `0x81048e70`
do, in our words: the code that starts the operating system from the boot variables, the three monitor commands that
do the same by hand (`boot`, `single`, `go`), the explanation printed when a load fails, the text `ls` shows for the
boot partitions and the error report the device drivers print through. Written from the shipped 4.18 `firmware`
segment (flat image loaded at `0x81000000`, addresses are run-time addresses) and from running the stock text routines
under an emulator. Grades: **established** = read in the instructions and, where it says so, reproduced by running the
stock routine against the inputs listed; **inferred** = what a name, field or value means; **not run** = read in the
instructions, and neither the emulator recording nor a console dialogue reached it. The module's console behaviour was
played against the stock PROM on QEMU's `o2` only in a local combination with three modules that are not on this
branch (see "What was and was not compared").

Rebuilt in `windo2/prom/firmware/src/boot_start_system.rs` (the parts that need the console and the loader) and
`boot_start_system_parse.rs` (the text handling and decisions, which run on the host); its host tests replay
`tests/boot_start_system_stock.txt`, recorded by `tests/record/boot_start_system.py`.

## Who calls what (established, by call sites)

The autoboot step before the menu calls Start System (`0x81045a20`) with five seconds, the default message and, on a
text console, the "press Esc" notice. Menu item 1 calls it with no wait, the default
message and no notice. The monitor's command table names `boot`, `single` and `go` (`0x810474a0`,
`0x81047a00`, `0x810478c0`) and `ls` asks for the partition text (`0x81048d30`). The PCI scan and the CRIME i2c driver call the error report (`0x81045d80`)
with a level, a format and one argument.

Start System and `boot` call out to: the boot loader (`0x81014c6c`, which loads a program and starts it; a non-zero
answer is a failure code), its `-n` and `-a` variants (`0x81014858`, `0x81014928`, `0x81014db8`) and its run-at-address
entry (`0x8101499c`); the string table (`0x8103aa80` start a table, `0x8103acd4` add a word, `0x8103aefc` set a word by
position); the environment (`getenv`, `setenv`); the console (printf, the text-terminal controls, the console-mode
switch); the signal and `setjmp` routines; the GUI toolkit; the text yes/no prompt (`0x81042870`); the error-number
text routine (`0x810465b0`); the restart block routines (`0x81047e30`, `0x81047e80`, `0x81047f70`); and the memory
descriptor lookup (`0x8103f830`).

## State (established)

| Address | What |
|---|---|
| `0x810f3040` | 128-byte buffer holding the candidate path "partition/file" that `0x81047570` returns |
| `0x810f30c0`, `0x810f30c4` | the two list cursors: what is left of the partition list text and of the file list text (pointers into the environment's own storage; null when the variable was unset) |
| `0x810f30c8`, `0x810f3108` | two 64-byte buffers holding the last partition word and the last file word |
| `0x810f3150` | the entry address a load stored (what `go` with no address starts) |
| `0x810f3154` | the boot file word: the candidate or the `-f` operand of the last `boot` (null when there was none) |
| `0x810f3160` | the text `ls` shows for the partitions |
| `0x81054260` | the flag that is non-zero once the first start has set up the machine (read here to pick the variables) |
| `0x8105fa40`, `0x8105fc80` | pointers to the two start messages (below); nothing in the image stores to either |
| `0x810720d4` | the mirrored `VERBOSE` flag; `0x81072430` the environment table the loader receives; `0x81072f10` the saved context Start System's Ctrl-C handler returns to |

The two message pointers are read from words in data, but a scan of the image's instructions finds only the one load
of each and no store, so the rebuild uses the strings directly.

## The boot variable words (`0x81047740`; established, reproduced on 31 inputs)

Takes a cursor (a pointer to a pointer into a text) and an output buffer; returns the buffer, or nothing.

* A null cursor or a cursor at the end of the text: nothing taken, nothing written, cursor unchanged.
* Leading white space is skipped. If only white space was left, the cursor moves to the end of the text, the output is
  emptied (one zero byte) and nothing is returned.
* The word is copied until white space, the end of the text or a `;`. A `;` ends the word and is consumed.
* A `"` or `'` starts a quoted run, copied without the quotes up to the matching quote or the end of the text. Inside a
  run white space and `;` are ordinary. Another run can follow at once (`'a b'c` is the word `a bc`); a quote opened
  right after a closing one starts a new run.
* After the word, the white space that follows is skipped, the cursor is stored and the output ended with a zero.

"White space" is class bit 8 of the C library's character table (space, tab, newline, vertical tab, form feed, return).
Characters above 0x7f are ordinary.

## The candidate list (`0x81047570`; established, reproduced on 32 environments)

Returns the next path to try, in the 128-byte buffer, or null. When called with a non-zero argument it starts over:

1. If the flag at `0x81054260` is non-zero (the machine has just started for the first time) the lists are the values of
   `SystemPartition` and `OSLoader`; otherwise `OSLoadPartition` and `OSLoadFileName`. An unset variable gives a null
   cursor.
2. Both remembered words are emptied (first byte zeroed; the rest is left).

Every call then takes one word from each list. With neither list giving a word the answer is null. A list that gave no
word (used up or unset) leaves its remembered word, so the other list's words pair with the last one: partitions
`a;b;c` with file `f` give `a/f`, `b/f`, `c/f`; partition `a` with files `x;y;z` give `a/x`, `a/y`, `a/z`. The path is
the partition word, `/`, the file word. After a restart with the cursors used up, the remembered words were emptied, so
a list that is empty on both sides ends at once and a list that has one side gives `/file` or `partition/`.

## Start System (`0x81045a20`; established by reading; the failure lines reproduced, the window, prompt and a load that succeeds not run)

Arguments: seconds to wait for Esc (0 for none), the message (null for the default), a notice for text consoles. Result:
0 when the system started or the wait was interrupted, 16 when the table could not be built, 7 when every candidate
failed, 8 when there were none to try.

1. Remember whether the console is a display. Ask the console driver (control requests `0x740b` with 0, then `0x740a`
   with a two-byte list, Ctrl-C and Esc) to treat those two keys as break characters, keeping the old setting; install
   the interrupt-signal handler (signal 2) that returns to a saved context, keeping the old one. If that handler later
   returns to the saved context the answer is 0.
2. On a display: make a message window from the text (kind 1, flags 2), centre it a quarter of the way up the screen
   (three quarters of the screen height less half the window's), and when a wait was asked add a button
   `Stop for Maintenance` whose press raises the same return; show the window. On a text console: switch to centred
   text and print the message, then the notice if there is one (the notice is not shown on a display).
3. With a wait: ask the text prompt (`0x81042870`) for the wait, with Return/Newline as the first key list and Esc as the
   second. A non-zero answer goes on; zero returns 0. (Which key or timeout gives which answer is the prompt module's to
   say; not read here.)
4. Switch centred text off. For each candidate (the candidate list started with 1, later calls with 0):
   * with `VERBOSE` set print `Loading %s: `;
   * start a string table and add the candidate as its first word (failing: result 16);
   * when `OSLoadOptions` is unset, add the word `OSLoadOptions=auto` (failing: 16);
   * set `kernname` to the candidate;
   * call the boot loader with the candidate, the table's count, the table and the environment table. Zero: done, the
     result is 0. Otherwise print by the answer and go on to the next candidate:
     8 `\nBoot device not responding: %s.\n`; 14 `\nBoot file not found on device: %s.\n`; 20 `\nNo volume header on
     device: %s.\n` (each with the candidate); any other answer: the error-number routine with the answer and
     `Unable to load bootfile`.
5. After the loop: result 7 if candidates were tried, 8 if none was. Whatever the way out, put the console's break
   setting and the signal handler back and, if a window was made and the console is still a display, close it.

The failure lines match the stock routine's calls on the recorded loader answers 0, 1, 7, 8, 14, 20, 34 and 99.

## The single command (`0x810474a0`; established, call sequence reproduced for the four VERBOSE and menu settings)

Sets `initstate` to `s`. Then, when `VERBOSE` is unset and the graphical menu is enabled, puts the console in menu
mode (1, 0); otherwise it turns the terminal attribute on and hides the cursor. Calls Start System with no wait, the
single-user message (`\n\nStarting up the system in single user mode...\n\n`) and no notice, whatever it returns. Prints a
newline, switches the console mode to the interactive entry (arguments 1, 1), shows the cursor and prints
`Unable to boot; press any key to continue: `, waits for a key, prints a newline and enters the interactive loop (which
does not come back).

## The go command (`0x810478c0`; established, reproduced on 40 runs)

`go [address] [arguments]`. An argument count of zero or less returns 1. With only the command word the entry is the word at
`0x810f3150`. With one that parses completely as a number (the monitor's number parser, which returns where it stopped)
that number is the entry and arguments start at the next word; if it does not parse completely the entry is still the
stored one and arguments start at the first word. A table is started; the boot file word (`0x810f3154`) is added first
when it is non-null, then each argument. Any failure to add a word returns 0. The restart block is built and the
loader's run-at-address entry is called with the entry, zero, the table's count, the table and, as the fifth argument on
the stack, the environment table; its answer is the result.

## The boot command (`0x81047a00`; scan and loader choice established on 168 recorded runs)

`boot [-f file] [-a] [-n] [words]`. The boot file word is first set to the first candidate (null when there is none) and
a table started whose first word is the empty string (failing: 0). Words after the command, with the count taken from
the argument count minus one:

* a null entry is skipped; a word that does not start with `-` is added to the table;
* `--x` adds `-x` (the word without its first dash);
* `-a` sets "run what is loaded"; `-n` sets "do not start"; `-f` takes the next word as the boot file (and sets "file
  named"); with nothing after it the command returns 1;
* any other `-` word (`-x`, `-`) prints `unknown boot option: %s\n`, `precede option with extra '-' to\n` and
  `pass to booted program\n` and returns 1. Only the character after the dash is read: `-an` is `-a` and the `n` is
  ignored (`-an` is one of the recorded argument lists).

A word that cannot be added returns 0. The boot file word keeps the last `-f` operand even when the command then fails.
When the boot file word is null the command prints `No valid boot information found in environment.\n` and returns
0. Otherwise the boot file replaces the table's first word and the restart block's flags are set to 1; then, by the
two switches:

| `-a` | `-n` | Call |
|---|---|---|
| yes | yes | the loader's `0x81014928` with the program name and the address of the stored entry word |
| yes | no | the loader's `0x81014db8` with the program name, the table's count, the table and the environment table |
| no | yes | the memory descriptor lookup; none: the command returns 16. Otherwise the loader's `0x81014858` with the program name, the top of that memory (base plus size, in 4 KB pages, shifted up 12 and or-ed with `0x80000000`), the address of the stored entry word and the address of a word on the stack that the loader stores through |
| no | no | `kernname` set to the program name, then the loader's `0x81014c6c` with the program name, the count, the table and the environment table |

A non-zero loader answer is explained (below) with the table's first word as the program name; the command returns 0
either way.

## The load failure explanation (`0x81047cc0`; established, reproduced for answers 1, 7, 8, 14, 20, 34, 35, 99)

Tells the restart block routine `0x81047e30` the argument 1, prints `Unable to load %s: ` with the program name, then
by the loader's answer:

| Answer | Text |
|---|---|
| 7, `-f` was used | `` ``%s'' is not a valid file to boot.\n `` with the program name |
| 7, no `-f` | `invalid bootfile %s.\n` with the boot file word |
| 8 | `no such device.\n` |
| 20 | `no recognizable file system on device.\n` |
| 34 | `could not connect to remote server.\n` |
| any other (14 included) | the error-number routine with the answer and no text |

## The partition list text (`0x81048d30`; established, reproduced on 11 pairs)

The text `ls` shows. The buffer's first byte is zeroed. For `SystemPartition` and then `OSLoadPartition` (skipping an
unset one) the value is copied with each `;` replaced by `/ `, then `/ ` is added; the first variable's closing pair
advances the position by two, the second's by one, so the text after the second variable's `/` is a space that is not
counted. The text is never ended: the buffer keeps whatever an earlier, longer text left after the end. The answer is
the buffer when its first byte is non-zero, else 0 (that is, 0 only when both variables are unset; an empty value still
adds its `/ `, so two empty values give `/ / `).

## The error report (`0x81045d80`; established by reading)

`(level, format, argument)`. With a non-zero level it prints the format with the arguments through the buffered console
printf and returns what that returns. With level 0 it first formats the text into a stack buffer and panics
with `%s` and that text, which does not return.

## Differences from stock

* The two word buffers (64 bytes each in stock) and the path buffer (128 bytes) are 256, 256 and 514 bytes in the
  rebuild, and the partition list is 2 KB: stock overruns them on a word longer than 63 characters or a variable longer
  than the list text's room, overwriting the next static. This is a deliberate difference for text the stock firmware
  corrupts memory on; for shorter text the answers are the same (the recorded cases are all shorter).
* The two start messages are used from their strings rather than through the pointer words (see State).
* The table `boot` and Start System build lives in a stack array of the stock size (`0x11c` words) as in stock.
* The boot command's `-n` call passes the address of a stack word where stock passes a stack address that the loader
  writes through.

## What was and was not compared

**Under an emulator, against the stock routines** (`tests/record/boot_start_system.py`; the recording was repeated on
2026-11-24 from the stock 4.18 segment, sha256 `9cfc303d...`, in sgi-retools' container and equals the committed
`tests/boot_start_system_stock.txt` byte for byte, 2,261 lines), with the rest of the firmware replaced by stand-ins that
log their arguments: the word splitter
(31 texts and a null cursor), the candidate list (16 variable pairs for each of the two variable choices, seven calls
each, restarts included), the partition list text (11 pairs, the buffer pre-filled to show what is left behind), the load
failure explanation (eight answers, with and without `-f`), the boot command's option scan (24 argument lists, seven
setups: with and without a candidate, a word that cannot be added, loader answers 0, 7 and 8, memory known and
unknown; the words added, where the scan stopped, the three switches and the boot file word), the choice of loader entry
for each of those 168 runs, and the lines Start System prints for the loader's answers. The go command (eight argument
lists, each with the boot file word unset and set and a word refused at the first or second add: the entry chosen, the
words added in order, the restart block and the loader's arguments, the result) is replayed too. The single command was
run with every routine it calls replaced by a logging stand-in for the four settings of `VERBOSE` and the graphical-menu
check; the calls and their order are what the section above says. The Rust is compared with these recordings by host
tests (`windo2/toolchain/test.sh firmware`).

**On the model, as a console stream** (`tools/run/boot-dialogues.sh`; QEMU `sgi-origami` `bee53b3eb8f`, `o2` with the
R10000, console=d, stock image `11230c35...`, the same boot variables in both runs, icount shift 3 and a fixed clock): the
stock first stages with this module's firmware and with the stock firmware, seven serial dialogues, and the console
bytes compared. Run on this branch alone they stop: the ARCS program loader's first step is the memory descriptor lookup,
a stub here (the hardware inventory module), and the command monitor, the menu's password check and the path routines
behind `boot` are stubs too. Run in a local combination of this branch with the rebuilt hardware inventory
(`f9bb342`), command monitor (`724ea8d`, `73a18ee`) and password check (`4bba824`) from their own branches, with their
call sites moved to the real signatures and the link script's late-static area moved up by `0x2e0` bytes, which the
combination needs and the contract check would reject, the console bytes are identical to stock's in all seven:

| Dialogue | Steps | Bytes |
|---|---|---|
| `auto` | power-on autoboot with `AutoLoad=Yes` left alone: the five-second wait, the load failure, the key prompt | 326 |
| `auto-esc` | the same, stopped with Esc, then the monitor's `single` | 855 |
| `boot-opts` | `boot` with no boot file, `-x`, `-an`, a missing `-f` operand, `--x`, `-`, a file that is not there | 1005 |
| `boot-load` | `boot -f nosuch` with `-a`, `-n`, both, a device name, extra words, a repeated `-f`, `-n -f` | 1448 |
| `single` | `single` with no boot variables | 618 |
| `go` | `go`, `go zz`, `go 0 a b`, `go 80010000` | 609 |
| `cand` | two partitions and two files: menu item 1, `boot`, `boot -n`, `boot -f x -n arg`, `ls`, `single` | 1478 |

An earlier build of this module showed `boot-load` differing at the two `Unable to load` lines after a one-character
change to that text (not repeated on this base), so the comparison does see these lines. The stock run of `cand` needs
the script's 300-second timeout: with 100 seconds its console stopped after 445 bytes while ours went on.

**Not run.** The Start System window, button and Ctrl-C path, and the graphical `single`; a loader answer from a real
device (every load here ends at "no such device" or "no such file", and the failure lines for other answers are checked
by the recording only); the loader starting a program that loads; `boot -n`'s success, which stores the entry word; and
the error report (`0x81045d80`), which the PCI scan and the i2c driver call. Nothing here is checked against hardware.
