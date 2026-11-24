# O2 PROM `firmware` segment (4.18): the date command and the clock

Not yet independently reviewed.

Emulator results are model behaviour, not hardware. The clock is modelled as a set of byte registers with a
scripted update-in-progress flag; no run here reads a real DS1687 or an O2's clock.

What the date and clock routines do, in our words: the `date` command and its text parser, the reset-to-epoch
path, reading the clock into an ARC time structure (`GetTime`), setting it from a time structure, and the
arithmetic that turns a time into a count of seconds and a day of the week. Written from the shipped 4.18
`firmware` segment (the bytes of the segment in `ip32prom.image`, loaded at `0x81000000`, addresses are run-time
addresses) and from running the stock routines under Unicorn with a scripted clock and a stand-in `printf`.

Grades: **established** = read in the instructions and reproduced by running the stock routine on the fixture's
inputs; **inferred** = what a name, field or value is for; **not run** = read in the instructions, no input reached
it. The Rust in `windo2/prom/firmware/src/date_time.rs` replays `tests/date_time_stock.txt`, recorded by
`tests/record/date_time_stock.py`, line for line: the clock accesses, console text, return values and the time
structure or clock registers afterwards.

## Who calls what (established, by call sites in the segment)

- `GetTime` (the ARCS entry in `arcs_io`, `0x8100f2fc`) is called by the parser (twice), the date command, the epoch
  routine and `time_to_seconds`. **Established** from the call sites.
- The clock read, `rtc_get_time` (`0x8102627c`), is called by `GetTime` and by the scratch read (`0x81026800`).
- The date command (`0x8100e784`) and the epoch routine (`0x8100e888`) have no direct caller in the segment. Their
  only path is the monitor's command table, which is not rebuilt yet (see the monitor module). **Not run** through
  the monitor.
- The text parser (`0x8100e430`) is called by the date command, by the epoch routine, and from a call site at
  `0x81032c84` in another routine.
- The weekday routine (`0x8102650c`) has no direct call in the segment. It is reached, if at all, through a pointer.
  **Not run.**

## The clock

The clock sits on the ISA window (physical `0x1f3a0007`, seen as `0xbf3a0007` through the uncached alias), one byte
per register, a register's index times `0x100` past it.
The registers this module uses, by index: `0x00` seconds, `0x02` minutes, `0x04` hours, `0x06` day of week, `0x07`
day, `0x08` month, `0x09` year within the century, `0x0a` register A, `0x0b` register B, `0x48` century. **Established**
from the stock accesses to `0xbf3a0a07` and the other addresses above.

Register A holds the divider field (bits 6 to 5; `01`, the value `0x20`, means running), the bank select (bit 4) and
the update-in-progress flag (bit 7). Register B holds, among others, the 24-hour bit (`0x02`), the binary-mode bit
(`0x04`) and the freeze bit (`0x80`). The model keeps bit 7 of register A clear on a write, because a stock write-back
of a value read mid-update would otherwise leave it set. What the chip does with that bit on a write is **unknown**.

### Reading the clock: `rtc_read_all` (`0x81026670`)

1. If register A's divider field is not `0x20`, return 1. The clock is stopped or not configured.
2. Read register A. If its bank bit is set, read it again as the value to test. Otherwise read it once more, write it
   back with the bank bit set, and read it again as the value to test.
3. If the value under test has the update flag set, poll register A until the flag clears, returning 1 after a
   million reads in all, the test read included. **Established** from the fixture's update-never-ends scenario.
4. Otherwise read, or write, the eight clock registers in this order: `0x00`, `0x02`, `0x04`, `0x07`, `0x08`, `0x09`,
   `0x48`, `0x06` (seconds, minutes, hours, day, month, year, century, day of week), into or from eight bytes in
   memory. Return 0.

### Resetting the clock: `rtc_init_clock` (`0x81026784`)

Read register B, set the 24-hour and freeze bits (`0x82`), clear the binary-mode bit (`0x04`) and write it back. Set
bit 5 and clear bit 6 in register A, which makes the divider field `01`. Clear the freeze bit in register B. Write the
epoch's eight register values through `rtc_read_all` in write mode: seconds `0`, minutes `0`, hours `0`, day `1`,
month `1`, year `0x96`, century `0x19`, day of week `2`. Then print `\nInitialized tod clock.\n`. **Established** from
the fixture: the register sequence for the reset, and the value written to the year register is `0x96` (1996 in the
clock's own BCD).

The reset is the only place the clock is written with the epoch. It is also the only place the initialisation message
is printed.

### The clock read into a time structure: `rtc_get_time` (`0x8102627c`)

A time structure is seven halfwords at the address `GetTime` returns: year, month, day, hour, minute, second, and
milliseconds (always 0). The year is four digits.

1. Read the clock with `rtc_read_all`. If that returns 1, count a bad read (below). If the count allows it, reset the
   clock and read again; otherwise return with the structure untouched.
2. Convert each register byte from BCD. The year is the century times 100 plus the two-digit year.
3. Write the milliseconds as 0, then seconds, minutes, hours, day, month and year.
4. Check the fields: seconds and minutes below 60, hours below 24, day from 1 to 31, month from 1 to 12. If any fails,
   count a bad time (below); if the count allows it, print `Warning: time invalid, resetting clock to epoch.\n`
   and reset the clock. The structure keeps the fields as read. **Established** from the fixture (the invalid-month
   and invalid-hour scenarios).

**Bad-clock count.** One counter, starting at zero, in the segment's data at `0x8105b590`. Each bad read or bad time
adds one, whether or not it acts. It acts (reset, and for a bad time the warning) while the count before it is under
6. So the clock is reset at most six times for the life of the firmware, and a clock that keeps reading badly after
that gives the caller the structure as last written. **Established** from the counter's code and from the fixture's
repeated-warning counts.

## Setting the clock: `set_clock` (`0x81026150`)

Takes a time structure. Each field is converted to BCD and written to a buffer of eight bytes, in the same order as the
clock registers. The first seven bytes are seconds, minutes, hours, day, month, the two-digit year and the century.
The eighth is the day-of-week register, and it is not a day of the week: it is the BCD of the seconds since the epoch
for this time, computed by the arithmetic in the next section, clamped to `0x99` for a value of 100 and over. The buffer
then goes to the clock through `rtc_read_all` in write mode.

The fixture shows the byte written to the day-of-week register is the BCD of that count, so a time just after the
epoch writes a small number there, and a 2026 date writes `0x99`. **Established** from the fixture. What the clock
does with that byte is **unknown**; this code only writes it.

Fields are written without range checks, so a bad field is converted and stored as it is (the bad-fields scenario
writes `0x13` for month 13 and `0x40` for day 40, both as BCD). **Established.**

## Seconds and the day of the week

### Seconds since the epoch: `seconds_since_epoch` (`0x810263d8`)

Given seconds of the day, a year and a month, adds the days of each month before the given one (the common-year
table at `0x8105f410`, 31, 28, 31 and so on), one day when the year is divisible by four and the month is March or
later, and a year's seconds (31,536,000) for each year from 1970 up to the year before, with a day added for each
year divisible by four. Arithmetic is 32-bit and wraps. Month 13 takes the twelve month lengths and then one table
word past them, which reads as zero and is zero in the Rust too. **Established** for months 0 to 13 from the fixture.
Beyond 13, **not run**.

### Time to seconds: `time_to_seconds` (`0x8103a868`)

Reads the clock through `GetTime`, then adds the time of day, the day (minus one day), the months before the
month, and the year times 31,536,000. Two call sites in the segment (`0x81016a78`, which is service init, and `0x8102ba8c`). **Established** for the
fixture's inputs.

### Day of the week: `weekday` (`0x8102650c`)

Counts whole days from 1970, year by year, with leap years taking 366 days. Days 0 to 3 (1 to 4 January 1970, Thursday
to Sunday) return 5, 6, 7 and 8. From 5 January 1970 (a Monday) on, the result is 1 for Sunday through 7 for Saturday.
So the first Sunday after the epoch returns 8 and the next Sunday returns 1: the stock's own quirk, kept. **Established** from
the fixture's table of values. **Not run** through any caller.

## The date text: `parse_date` (`0x8100e430`)

Parses `MMDDhhmm[[CC]YY][.SS]` into a time structure, writing each field as it is read. The year starts as the
clock's current year, and the seconds start as 0.

- The text must be at least eight bytes. Otherwise return -1, with the year and seconds already written.
- Month, day, hour and minute are two digits each. A non-digit returns -1 with the earlier fields written.
- After eight digits, an optional two digits give the year. A year of 70 or more is 1900 plus the two digits;
  below 70 it is 2000 plus them. A further two digits after that make a four-digit year, taking the two-digit year
  as the century.
- An optional `.` then two digits give seconds. A dot with less than two characters after it returns -1.
- Anything after that which is not the end returns -1. Return 0 otherwise.

Fields are not range checked, so `0315123059` sets a valid March, and `1300000090` sets month 13 without a
complaint. The fixture shows the year-from-clock default, the two-digit and four-digit years, and the bad text
cases. **Established** for the fixture's texts.

The parser's digit test uses the libc ctype table, which the Rust takes through `libc_string_mem::ctype_flags`.

## The `date` command: `date_command` (`0x8100e784`)

Arguments are the argument count and the argument vector.

- One argument (`date`): print the time as `Month D YYYY, hh:mm:ss GMT`, return 0.
- Two arguments with the second `-d`: print the fields as `Decimal date: MM DD YYYY hh mm ss ms.` (month, day, year,
  hour, minute, second, millisecond), return 0. The clock is not set.
- Two arguments, otherwise: parse the second argument. If the parse fails, return 1 with the clock unchanged. If
  it succeeds, set the clock from the parsed structure, print the time, return 0.
- Any other count: return 1.

**Established** from the fixture's show, decimal, set, bad-text and too-many-arguments scenarios. **Not run** through
the monitor, so the argument vector here is built by the recorder, as the monitor would build it.

The month name comes from a table of thirteen names, index 0 empty, indexed by the month field. A month beyond 12
indexes past the table, which the stock reads and the Rust does not reproduce (it prints a null name). **Not run.**

## The epoch text: `date_time_fn_00e888`

Parses the epoch text `0101000090` into a structure, sets the clock, and prints the time. The text gives January 1,
1990 through the parser's two-digit-year rule. No direct caller exists in the segment. **Established** for the
fixture's run.

## Not reproduced

- The stock reads past its month-name table for a month above 12. The Rust returns a null name. Not run.
- `printf` is the recorder's stand-in. It handles the directives the date code uses. The fixture checks the text those
  produce, not the real formatter in `libc_stdio`.
- The clock's own update timing is modelled as a read counter. A real clock's update window is not timed.

## What was run and how

- Unicorn runs the stock segment's routines with a scripted clock on the ISA window and a stand-in `printf`
  that records its format text and arguments. The recorder writes each clock access, console line, return value
  and memory dump in order. 30 scenarios cover the byte conversions, the clock read (normal, busy, stopped, never
  ending), the write-back, the reset, `GetTime` with bad fields, the setter, the seconds and weekday arithmetic,
  `time_to_seconds`, the parser's texts and the date command's arguments.
- The Rust replays each scenario from the recording and must match every line. The mutation check changed the
  epoch year's byte in the Rust (`0x96` to `0x95`); the test failed at the first line that wrote it, and the
  file was restored.
- **Not run**: the same routines inside QEMU's `o2` with a stock-versus-ours request stream, and a console dialogue
  with `date` typed at the menu. The monitor that reaches the date command is not rebuilt, so the dialogue cannot
  reach the Rust yet.
- **Not re-run**: the recorder against the 4.18 image. The image is not on the build host, so the fixture is the
  earlier recording, and the Rust's replay of it is the only check of another run.
