# IP27 base I/O PROM 6.156, work package e: the command monitor's first commands (slice 5)

Written from the nested copy of the monitor in the 6.156 CPU PROM (the 741,486-byte ELF at `0xc000000011c00000`) and the stock request trace of a run that enters the command monitor from the menu and types 26 commands. Offsets are from the load address; ratings are the six of QEMU's SGI manual pages as in [spec a](spec-io6prom-a.md). Nothing was read from a real machine or from IRIX source, and the names are ours.

The commands typed (`ip27/baseio/slices.d/b5.env`): `version`, `help`, `help hinv`, `opts`, `printenv`, `hinv`, `hinv -v`, `modnum`, `setenv`, `unsetenv`, `dump` in word and byte widths, `g` and `p` in word and byte widths, `enableall -list`, `setdomain -l`, `setcluster -l`, `flashio` and `flash` with a file that does not exist (they stop at the open), an unknown word and `printenv` of two names. None writes a disk or a flash. The slice ends at the console text `zzend=1`. Past the menu's 535 functions the monitor runs 106 more (46,972 bytes); in all 641 of 1,806 functions, 234,756 of 521,184 bytes of code. `ip27/baseio/tools/cmdtab.py` lists the command table (49 entries, 21 of them dot commands that `help` leaves out) and which handlers the capture reached; a table entry's handler may sit inside a larger function, so a command is run when the function holding its handler is.

## Rust routines (`pk_l`)

| Address | Behaviour | Grade |
|---|---|---|
| 0x21ed4 | no arguments: give 0 | inferred |
| 0x11308 | the last place a character occurs in a string, the end mark included when the character is 0; the character is compared as a whole register with the byte | inferred |
| 0xba10 | for a record, its doubleword at +32 when the word at +24 is `0x4b45565e`, else 0; for no record a doubleword of the monitor's globals | inferred |
| 0x627c4 | the byte at +5 of its argument split in two nibbles: 1 to 8 and 1 to 11 pick a doubleword of a table in the monitor's globals (eight doublewords to a high nibble), anything else gives a fixed address | inferred |

The other 102 functions are SGI's instruction sequences in `pk_k`, written by `tools/genpk.py`. Not in Rust: five leaf routines (`0x47d80`, a highest-bit count whose Rust is 8 bytes over its range; `0x48180`, the tail of another function; `0x42844`, a jump-table switch; `0x7e1d4`, cache operations; `0x316b0`, a table of addresses) and the 97 that call others.

## The console input

The monitor waits for a typed byte by reading a UART's line status register (`0x2954c`, bit 0 says a byte is ready) and then its data register (`0x29600`). How many times it reads the status before a byte arrives follows when the host typed, and each pass allocates and frees a block, so which block a later command gets follows it too: two stock captures typed by the console differ from the first command on. The plugin therefore answers the two loads from a text (`dev type`, the run tool's `tools/plugins/pc-trace.c`, in the private patch of [pc-trace-from.patch](../../notebooks/prom/io6/pc-trace-from.patch)): the status load reports a byte once it ran three times since the last line ended, and the data load gives the next one. The input is a function of what the guest does, not of the host's clock. Which instructions are the wait is read from the image, so a rebuilt monitor must keep SGI's wait at those two addresses until the wait itself is rebuilt.

Unverified: how the real UART's status bits behave while a byte arrives (the model's answer is replaced); that a typed line longer than the UART's FIFO is handled alike; the commands that write a flash, a disk or the NVRAM, which no capture runs.
