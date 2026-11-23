# O2 PROM `firmware` segment (4.18): console stdio and the print lock

Proposed text for `platforms/ip32/prom-firmware-libc-stdio.md`. Written from the shipped 4.18 `firmware`
segment (run-time addresses, load `0x81000000`), from a request/serial capture of the stock boot to the
first `Option? ` on QEMU's `o2` (R10000 offering, console=d, AutoLoad=No), and from running the stock
routines under an instruction-level emulator (Unicorn, MIPS IV). Grades: **established** = read in the
instructions and reproduced in an emulator run against a rebuild; **observed** = seen in the capture;
**inferred** = what a name or a value means. Addresses are run-time addresses. 4.8 was not read.

Module: `libc-stdio` (`0x81043560` to `0x81045508`, `0x81045730` to `0x81045a20`, `0x81046f90` to `0x8104708c`)
and `print-lock` (`0x81029c40` to `0x81029ca0`, `0x8103e600` to `0x8103e618`). The module map's names are
misleading in three places, kept here because the rebuild uses them: `putchar_console` is the *unbuffered*
character writer; `console_flush_line` is the *buffered* character writer (it adds one character to the line
buffer); `console_write_buffered` is the *flush* of that buffer.

## What is written to the console, and how (established; observed in the capture)

Two writers, with different line endings. The serial bytes of the first menu in the capture show both:

- The buffered writer (everything printed with `printf_console`, `puts_console`, and so on) turns a newline into
  **LF then CR** (`0x0a 0x0d`). In the capture the bytes before and just after `Running power-on diagnostics...`
  are LF CR pairs; the menu title and items end in CR LF because the menu is drawn with
  `printf_with_newline_handling`, which ends each line with the unbuffered writer.
- The unbuffered writer (`putchar_console`) turns a newline into **CR then LF** (`0x0d 0x0a`). It is what the
  line editor echoes with, what ends each line of `printf_with_newline_handling`, and what the spinner uses.

Which route a byte takes after that: with `FIRST_START` (the word at `0x81054260`, set to 1 by the start
stub when the firmware runs from RAM) non-zero and the "descriptors open" word (`0x81072df0`) zero, every byte
goes out through the raw console routine (`putc_raw_console`); otherwise through the ARCS write on descriptor 1.
`open_console` sets the descriptors-open word to 1 once the console is open; `init_firmware_services` clears
it first. If the ARCS write returns non-zero or writes fewer bytes than asked, the bytes go out through the raw
routine instead and the writer reports failure (see below).

## State owned by the module

### Per-CPU stdio state (128 bytes per CPU, established)

An array of 128-byte records, one per CPU, addressed through the pointer word at `0x8105fae0`. Before
`libsc_init_cpu_state` allocates the array the pointer is set to a static one-record array (`0x81072fc0`).
Every routine picks its record by a CPU number that is 0 when the descriptors-open word is 0 and otherwise
the value of `current_cpu_number` (which returns 0 in this firmware).

| offset | meaning |
|---|---|
| `+0x00` | line buffer write pointer |
| `+0x04` | line buffer start (the first byte not yet written to the console) |
| `+0x08` | line buffer size; 0x80 whenever a printf-family call has set it up |
| `+0x0c` | bytes written to the console by the current printf-family call (its result) |
| `+0x10` | cursor column of the buffered writer and of the unbuffered writer (one counter, signed) |
| `+0x14` | sprintf write pointer |
| `+0x18` to `+0x7f` | unused |

The line buffer of every printf-family call is a 128-byte array on the caller's stack, pointed at by `+0x00`
and `+0x04` for the length of the call.

### Words and tables outside the record (established)

| address | meaning |
|---|---|
| `0x81054260` | `FIRST_START`, owned by the start stub |
| `0x81072df0` | descriptors-open word, owned here (written by `init_firmware_services`, `open_console`; read by `console_is_serial_query`) |
| `0x81072df4` | the saved result of `call_with_lock` (print lock, below) |
| `0x81072df8` | the character sink installed by `set_print_state_word`, 0 for none |
| `0x81072de0`, `0x81072de4`, `0x81072de8` | spinner: calls per step, step count, calls since the last step |
| `0x81072f00`, `0x81072f04` | centring flag (1 = centre) and left margin of `print_padded_line` |
| `0x81072f10` | the jump context `jump_to_saved_context` returns to; saved by its owner (13 words) |
| `0x81072da0`, `0x81072dd4` | the jump context and resume address that `console_mode_switch` installs (13 words; one word) |
| `0x8105fa30` | long-is-64 flag read by the `I` conversion |
| `0x8105fa34` | the print lock handle (below) |
| `0x8105fa20` | the four spinner characters `|`, `/`, `-`, `\` |
| `0x8105f200` | the shared character-class table, one byte per character from `0x8105f201` (index c+1) |

Character classes used here: bit `0x57` marks a printable character (the table has it for `0x20` to `0x7e` and
`0xa0` to `0xff`); bit `0x04` marks a decimal digit (only `0` to `9`). Nothing else of the table is read.

## Character output (established)

### `putchar_console(c)` (`0x810439d4`, the unbuffered writer)

Takes the low byte `b` of `c`. Returns `b` on success and -1 on failure.

1. `b` = tab (9): writes a space through itself, once, and repeats while the column word is not a multiple of 8
   after the space was counted; a failing space returns -1. Returns 9.
2. `b` = newline (10): writes CR (13) through itself; if that does not return 13, returns -1; then sets the
   column to 0 and goes on to write the newline itself.
3. Any other byte: if it is printable the column is incremented. Then the byte is written: through the ARCS
   write (descriptor 1, one byte) when the route allows it (above); if the write returns non-zero or does
   not write exactly 1 byte, the byte goes out through `putc_raw_console` and the function returns -1. On the raw route
   the byte goes to `putc_raw_console` and the function returns the byte.

### `console_flush_line(c)` (`0x81043e80`, the buffered writer; a callback of the formatter)

When the route is the raw one (above) it calls `putchar_console(c)` and stops. Otherwise it adds to the line buffer:

- tab (9): writes a space, then increments the column; repeats until a space is written while the column
  *before* the increment was a multiple of 8. So a tab ends one column past the next stop: from column 0 it
  writes one space, from column 3 six spaces (to column 9). This differs from `putchar_console`.
- newline (10): writes LF then CR, sets the column to 0, and asks for a flush.
- other: counts a printable character in the column; stores the byte.

Then, if a flush was asked, or the write pointer is at or past the start plus the size minus 10, it runs the
flush (`console_write_buffered`). A single character adds at most 8 bytes, so a 128-byte buffer never overflows.

### `console_write_buffered()` (`0x81043b3c`, the flush)

If the write pointer equals the start, returns 0 and changes nothing. Else asks the ARCS write on
descriptor 1 for `pointer - start` bytes. If it returns 0 and writes all of them, adds the count to `+0x0c`
and returns 0. Otherwise returns -1 after sending each byte of the buffer through `putc_raw_console` in order.
In both cases the write pointer is set back to the start.

### The printf family (established)

All of these set the size word to 0x80, point the write pointer and the start at a 128-byte stack buffer,
run the formatter with `console_flush_line` as its sink, run the flush, and compare:

- `printf_console(fmt, ...)` (`0x810442dc`): also zeroes `+0x0c` first. The argument pointer is the address of
  the *second* argument's slot (the first variable argument). Returns the bytes written (`+0x0c`), or -1 if the
  flush returned -1.
- `printf_console_buffered(fmt, ap)` (`0x81044454`, not run): the same with the argument pointer given.
- `printf_console_buffered_b(fmt, ...)` (`0x810446c4`, not run, nothing calls it): the same, with the sink
  taken from the word at `0x81072df8` when that is non-zero.
- `puts_console(s)` (`0x8104417c`): same set-up, but sends the string through `putstring_callback` and does not
  touch `+0x0c`; returns 0 or -1.
- `putstring_callback(sink, s)` (`0x81044274`): a null `s` is read as `<NULL>` (`0x81053638`); passes each byte
  (unsigned) to the sink.

`set_print_state_word(w)` (`0x810446b8`) stores `w` at `0x81072df8`.

### sprintf (established)

- `sprintf_putc(c)` (`0x810445c4`): stores the low byte at the write pointer (`+0x14`) and increments it.
- `sprintf(dest, fmt, ...)` (`0x81044634`): sets `+0x14` to `dest`, runs the formatter with `sprintf_putc` and the argument
  pointer at the *third* slot, stores a NUL, returns the string length of `dest`. No bound on the output.
- `vsprintf_like(dest, fmt, ap)` (`0x810453d0`): the same with the argument pointer given. **Quirk:** it returns
  the length of the string at the write pointer *after* the NUL it stored (so the length of whatever bytes
  follow the result), not the length of the result. Reproduced in the rebuild. Callers: `printf_with_newline_handling`
  and `boot_start_system_fn_045d80`.

## The formatter, `format_engine(sink, fmt, ap)` (`0x81044850`, established)

Argument fetching walks a pointer through the caller's stack words: a 32-bit argument rounds the pointer up
to 4 and advances 4; a 64-bit argument rounds up to 8 and advances 8 (the high word first in memory). So
after the format string in an o32 call a 64-bit argument skips the `a1` slot.

Per directive the engine first (when the print lock handle is non-zero) calls `call_with_lock` and saves the result
at `0x81072df4`; and on the NUL (when the handle is non-zero) calls `unlock_stub` with that saved result. The handle is never set in this
firmware, so neither runs.

Plain bytes go to the sink. After a `%`, in this order (every step reads the next format byte):

1. `#` (optional): alternate form.
2. `-` (optional): left-justify. A `#` after the `-` is not a flag: the `#` becomes the conversion character,
   which is unknown, so the following text prints literally (`%-#8x` prints `8x`).
3. Width: a run of digits (a leading `0` makes `0` the pad character; the number is read as decimal), or `*`, which
   takes a 32-bit argument. With `-` the width is negated afterwards, also for a width from `*`.
4. Precision: `.` then a run of digits (none means 0) or `*` (a 32-bit argument).
5. Size: `l` (`ll` makes the argument 64-bit; a single `l` changes nothing), `L` (64-bit), `I` (64-bit when
   the word at `0x8105fa30` is non-zero, else 32-bit), `w32` (consumed, changes nothing). A `w` not followed by
   `32` is left as the conversion character.
6. Conversion: `%`, `X`, `R`, `b`, `c`, `d`, `o`, `p`, `r`, `s`, `u`, `x` below. Any other character is
   consumed, prints nothing and uses no argument (the text after it prints literally: `%+d` prints `d`).

| conversion | does |
|---|---|
| `%` | emits `%` as a string (so width and `0` pad apply: `%05%` prints `0000%`) |
| `d` | signed decimal (32-bit, or 64-bit with `ll`/`L`/`I`) |
| `u` | unsigned decimal |
| `x`, `X`, `p` | lower-case hex (all three the same). With `#`, `0x` is written to the sink first, *before* the padding, so the width counts only the digits |
| `o` | octal; with `#`, a `0` first, likewise |
| `c` | one byte (the low byte of a 32-bit argument), padded like a string |
| `s` | string; null prints `<NULL>` (`0x81053670`) |
| `b` | bit string, below |
| `r`, `R` | register fields, below |

Everything numeric is turned into text with `number_to_string` and then sent through `pad_and_emit_string`
with the width, precision and pad character (so a precision cuts the *digit string* to that length).

### `number_to_string(buf, value, base)` (`0x8104512c`) and the 64-bit form `number_to_string_64` (`0x81045028`, not run)

A negative `base` means signed: the base is negated; if the value is negative a `-` is written and the value
negated. The digits come from the table `0123456789abcdef` (`0x8105365c`; the 64-bit form uses a second copy at
`0x81053648`), least significant first, then are reversed into the buffer, and a NUL ends it. Zero prints `0`.
Bases above 16 read past the table (nothing in the firmware asks for one). The 64-bit form takes the value
as a register pair in the third and fourth argument registers and the base on the stack.

### `pad_and_emit_string(sink, s, width, precision, pad)` (`0x810451ac`)

A null `s` is read as `<NULL>`. The length is the string length, or when `precision > 0` the number of bytes up
to `precision` or the NUL. A positive `width` first sends `width - length` copies of `pad`; then the bytes; a
negative width then sends `-width - length` copies of `pad` (so `%-05d` of 42 prints `42000`). A negative
number with a `0` pad gets its zeros *before* the minus: `%05d` of -42 prints `00-42`.

### `%b` (established, run only in emulation)

Arguments: a value and a pointer to a descriptor: a first byte giving the base (8, 10 or 16), then groups of
a bit number (1 to 32, a byte below 33) followed by the bit's name (bytes above 32), ended by a zero byte.
Prints the value in the base (no prefix). If the value is non-zero then `<`, the name of each set bit (bit n
is `1 << (n - 1)`) separated by `,`, then `>`. For zero only the digits are printed.

### `%r` and `%R` (established, run only in emulation)

Arguments: a value (the low word of a 64-bit argument when `ll`) and a pointer to a table of 5-word entries
{mask, shift, name, sub-format, value-names}, ended by an entry with mask 0. `R` first prints `0x` and the value
in hex; `R` prints the fields only when the value is non-zero, `r` always. Fields go in `<` `>`. For each entry,
`field = value & mask`, shifted left by `shift` when `shift > 0`, else right by `-shift` (logical;
the shift count's low five bits). Then, with `detail` meaning sub-format or value-names is present and `comma`
meaning something was already printed:

1. if `comma` and (`detail` or (a name exists and `field` is non-zero)): `,`.
2. if a name exists: the name when `detail` or `field` is non-zero (sets `comma`); then `=` when `detail`.
3. sub-format present: runs the formatter on it with an argument list holding `field` (sets `comma`), then `:` if
   value-names is present.
4. value-names present (pairs of value and name word, ended by a pair with a zero name): prints the name of the
   pair whose value equals `field`; none matches prints `???` (`0x81053644`).

## Terminal helpers and line printing (established)

All test descriptor 1 with `console_query_ioctl` (non-zero = terminal) and send their string through `puts_console`:

| routine | string (address) | also |
|---|---|---|
| `clear_text_screen` (`0x81045744`) | ESC `[2J` ESC `[H` (`0x810537f0`) | `set_output_column(0)` (always) |
| `terminal_hide_cursor` (`0x8104577c`) | ESC `[25l` (`0x810537f8`) | |
| `terminal_show_cursor` (`0x810457ac`) | ESC `[25h` (`0x81053800`) | |
| `terminal_attribute_on` (`0x810457dc`) | ESC `[33h` (`0x81053808`) | `set_output_column(0)` (always) |
| `terminal_attribute_off` (`0x81045814`) | ESC `[32h` (`0x81053810`) | `set_output_column(0)` (always) |

`set_output_column(n)` (`0x81045730`): left margin := `n`, centring flag := 0. `set_center_mode_on`/`off`
(`0x810458f0`, `0x81045900`) set and clear the centring flag.

`print_padded_line(s)` (`0x8104590c`): nothing for an empty string. With the flag at 1, `(80 - length) / 2`
(truncating) spaces through `putchar_console`, if positive; otherwise `margin` spaces, if positive. Then `puts_console(s)`. No newline.

`printf_with_newline_handling(fmt, ...)` (`0x8104584c`): formats with `vsprintf_like` into a 128-byte
stack buffer (no bound check). For each `\n` in the result the text before it is printed with `print_padded_line`
followed by `putchar_console('\n')`; the text after the last `\n` is printed only when non-empty, with no newline.

## Input and editing (established; not run in the stock boot to the prompt)

- `getchar_console()` (`0x81043720`) and `getc_from_descriptor(fd)` (`0x81043768`): ARCS read of one byte from descriptor 0
  or `fd`; the byte, or -1 when the call fails or does not read exactly 1.
- `line_editor(buf, size, fd)` (`0x810437ac`) and `gets_console(buf)` (`0x810439b0`; size 128, descriptor 0): reads
  characters until a line is complete; returns `buf`. Limit: `buf + size - 3`. By character read:

| read | does |
|---|---|
| -1 or 4 (^D) | with nothing typed: `buf[0]` := 0 and keeps reading; otherwise as newline |
| 10, 13 | `putchar_console('\n')`, terminate, return |
| 8 (^H), 127 | if non-empty: if the last character is a tab, remove it and reprint (as ^R); else remove it and send BS, space, BS |
| 18 (^R) | terminate, then `printf_console("^R\n%s%s", "? ", buf)` (`0x81053620`, `0x81053628`) |
| 21 (^U) | if non-empty: `printf_console("^U\n%s", "? ")` (`0x8105362c`, `0x81053634`) and empty the line |
| 22 (^V) | reads one more character; below the limit stores it and shows it with `putc_control_chars`; at the limit rings the bell |
| 9 (tab) | stored and echoed without a limit check |
| other | a printable character below the limit is stored and echoed; anything else (and the limit) rings the bell (`putchar_console(7)`) |

- `putc_control_chars(c)` (`0x810452c4`): a printable byte as itself through `putchar_console`; 8, 9, 10, 12, 13 as
  the two-character texts `\b`, `\t`, `\n`, `\f`, `\r` (`0x81053678` to `0x81053688`) through `puts_console`; any other byte as `\` and its three
  octal digits.

## Progress spinner (established, not run)

`progress_spinner_start(n)` (`0x81043620`): step := 0, interval := `n`, calls := 0, prints three spaces (`0x81053610`).
`progress_spinner_tick()` (`0x8104365c`): increments calls; when it equals the interval, sends BS and the next
character of `|/-\` through `putchar_console`, advances the step and zeroes calls. `progress_spinner_clear()` (`0x810436ec`):
three BS, step := 0.

## Processor count and the per-CPU array (established; run)

- `count_cpu_nodes(node)` (`0x81046f90`): 1 if the component's class word (at `+0`) is 1 and its type word (at `+4`) is 1, plus
  the same for every descendant (children by `GetChild`, siblings by `GetPeer`).
- `count_cpus_in_tree()` (`0x8104700c`): `count_cpu_nodes(GetChild(0))`.
- `libsc_init_cpu_state()` (`0x81047034`; called once by `init_firmware_services`): with two or more CPUs allocates
  `count << 7` bytes with `malloc` (not cleared) and stores the pointer at `0x8105fae0`; then if the pointer is still
  null calls `panic` with `libsc private area neither init'd nor malloc'd.` (`0x81053ca0`).
- `min_signed(a, b)` (`0x81045484`), `max_signed(a, b)` (`0x810454a0`): signed compare.
- `0x810454bc` to `0x81045508`: two routines nothing calls: set the long-is-64 flag to (argument == 8), and return 8 or 4 by that flag.
- `jump_to_saved_context(a, b)` (`0x810459f0`, not run): `longjmp` to the context at `0x81072f10` with value 1.
- `console_mode_switch(resume, mode, quiet)` (`0x81043560`, not run): when descriptor 1 is a terminal it installs a
  jump context whose landing address is code in `text-prompts` (`0x810472c0`: jump to the word at `0x81072dd4`, which is the
  first argument), asks the console driver for mode `mode` (ioctl `0x6702` with a pointer picked from a three-entry table at `0x8105fa10`:
  `Done`, `Continue`, `Return`), hands it the context (ioctl `0x6701`), and writes `ESC [39h` (third argument 0) or `ESC [40h` (5 bytes) to
  descriptor 1. **The rebuild covers only the not-a-terminal return**; the terminal path calls `unreached`.

## Print lock (module `print-lock`; established)

A single-CPU build never takes the lock: the handle word `0x8105fa34` is read by the formatter and the raw console
writer and written by no one. Everything here is empty:

| address | does |
|---|---|
| `0x81029c40` `scsi_layer_init_stub` | returns. **Observed:** the stock stub stores its argument to the caller's argument slot (a stack word) first. Run once at start with the SCSI table's address. Not reproduced |
| `0x81029c48`, `0x81029c54` | return (they store their arguments to the caller's slots first) |
| `0x81029c5c` `call_with_lock(lock, f)` | calls `f(lock)` and returns its result |
| `0x81029c7c` `unlock_stub(lock, saved)` | calls the empty release with `saved` |
| `0x8103e600` | returns (nothing set in the result register) |
| `0x8103e608`, `0x8103e610` | return 1, return 0 |

## Strings (verbatim, with run-time addresses)

`<NULL>` (`0x81053638`, `0x81053670`); `0x` (`0x81053640`); `???` (`0x81053644`); `0123456789abcdef` (`0x81053648`, `0x8105365c`);
three spaces (`0x81053610`); `^R\n%s%s` (`0x81053620`); `? ` (`0x81053628`, `0x81053634`); `^U\n%s` (`0x8105362c`);
ESC `[40h` (`0x810535fc`); ESC `[39h` (`0x81053604`); `\b` `\f` `\n` `\r` `\t` (`0x81053678`, `0x8105367c`, `0x81053680`, `0x81053684`, `0x81053688`);
ESC `[2J` ESC `[H` (`0x810537f0`); ESC `[25l` (`0x810537f8`); ESC `[25h` (`0x81053800`); ESC `[33h` (`0x81053808`); ESC `[32h` (`0x81053810`);
`libsc private area neither init'd nor malloc'd.` (`0x81053ca0`).

## Who calls (observed from the instructions)

`printf_console` has about 600 call sites in every module; `sprintf` 34; `format_engine` only the routines of this module;
`number_to_string` also `exception_report`; `min_signed` five callers, `max_signed` one (`timeout_arm`);
the lock stubs are called from the SCSI disk, command and tape code, the tune player, `puts_raw_console` and the formatter.

## What ran in the stock boot to the prompt (observed)

Executed: the unbuffered and buffered writers and the flush, `puts_console`, `putstring_callback`, `printf_console`,
`sprintf_putc`, `sprintf`, `format_engine`, `number_to_string`, `pad_and_emit_string`, `vsprintf_like`, `min_signed`,
`set_output_column`, `clear_text_screen`, `printf_with_newline_handling`, `print_padded_line`, the three CPU-count routines, and
`scsi_layer_init_stub`. Never entered: the line editor and its readers, the spinner, `putc_control_chars`, the 64-bit number routine,
`printf_console_buffered`, `printf_console_buffered_b`, `set_print_state_word`, the other terminal helpers, `console_mode_switch`,
`max_signed`, `jump_to_saved_context`, the two routines at `0x810454bc`, and every print-lock stub but the first.

## Verification of the rebuild

- The formatter (`libc_stdio::format`) runs on the host. `windo2/prom/firmware/tests/libc_stdio.rs` checks it against 49
  answers recorded from the stock `vsprintf_like` under Unicorn (flags, width, precision, `*`, `ll`, `L`, `I`, `w32`,
  `%b`, `%r`, `%R`, null strings, unknown conversions), each at both parities of the first argument slot.
- The console code was run on the stock image and on the rebuilt firmware (a MIPS IV build with the neighbouring modules stubbed)
  through the same operations on the same fake console: printf with tabs, newlines, 100 to 127-byte results, `puts`, single characters, the
  paragraph printer in margin and centre modes, terminal helpers with the descriptor a terminal and not, the spinner, every control
  character, 20 line-editor inputs, `sprintf`/`vsprintf_like` (returns too), the buffered variants with and without a sink, and a write that
  fails and one that falls short (raw route), the text cases under all four settings of the two route words, and the CPU count and per-CPU allocation on four
  component trees with and without a successful `malloc`. Every ARCS call, raw character and return value matched.
- **Unverified:** `console_mode_switch` beyond the not-a-terminal return, `jump_to_saved_context`, the `I` conversion with the flag set, bases above 16 in `number_to_string`,
  the 64-bit number routine against stock (the stock one needs the 64-bit divide helpers; the rebuild uses the compiler's), and any 4.8 difference.
