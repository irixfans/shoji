# O2 PROM `firmware` segment (4.18): hard reset, soft reset, power-off and the `off` command

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`) and from the stock routines run under
Unicorn. Addresses are run-time addresses. Grades: **established** = read in the instructions and reproduced by running the
stock routine under an emulator against recorded inputs; **inferred** = what a register, bit or name means, taken from the
Maxim DS1685/DS1687 datasheet (cached copy, extended register tables) or the CRIME notes in the chips repository; **not run** =
never executed by the stock boot (the module map marks all four routines `executed: false`). 4.8's `firmware` segment was
not checked.

Rebuilt in `windo2/prom/firmware/src/{power_off_reset,power_off_reset_regs}.rs`; the replay is `power_off_reset_tests.rs` over
`tests/power_off_reset_stock.txt`, recorded by `tests/record/power_off_reset_stock.py`.

## What the module is

The module map lists eight routines under this name. Four are the work described here: the two reset requests
(`0x81002e24`, `0x81002e50`), power-off (`0x81002f60` to `0x81003130`) and the `off` command (`0x81032c40` to `0x81032df4`).
The other four, `0x81032c00` to `0x81032c34`, are twelve-byte accessors of the graphics terminal (the row count, two
setters and the display record's private-vector entry); they were filed here by address and are rebuilt in
`gfx_terminal.rs`. See `spec-fw-gfx-terminal.md`.

## Who calls what (established, by call sites)

- Hard reset: the power-off message routine at `0x81000654` (call site `0x810006bc`) and the `reboot` command routine
  (call site `0x81039a8c`). Nothing calls the soft reset.
- Power-off: the restart routine at `0x810006d4` (`0x810006dc`), the power-request poll (`0x810031f0`, rebuilt as
  `rtc_init_poll::poll_power_request`, which passes 0), the `off` command (twice, below) and a dead older copy of the
  platform routines (`0x81023074`).
- The `off` command: its address is a word of the monitor's command table at `0x810541e8`; no instruction calls it.

## Reset requests (`0x81002e24`, `0x81002e50`; established, not run)

Each calls a short routine in the shared primitives and then panics. The hard reset calls `0x81004e50`, the soft reset
`0x81004e34`. That routine stores 0x800 (hard) or 0x400 (soft) as a doubleword in CRIME's control word (`0xb4000008`), flips
both lamps (the lamp bits of the MACE ISA control word, `0xbf310008`), spins for 2^51 counts and stores again, for ever. The
values are CRIME's reset requests: bit 11 is the cold (hard) reset and bit 10 the soft one (inferred, `crm_hardreset` and
`crm_softreset` in the chips CRIME notes store the same two values). The rebuild has these routines already, as
`hw_primitives::blink_error_forever_b` and `_a`, named for what follows the store.

After the call the stock routine hands the text `cpu_harreset: Can not reset the system` (`0x81049774`) or
`cpu_softreset: Can not reset the system` (`0x8104979c`, both ending in a newline) to the panic routine at `0x8103a76c`. That
call is unreachable while the request loop never ends; the Rust keeps it. The panic prints `PANIC: ` and the text, then waits
for ENTER and re-enters the monitor.

## Power-off, `power_off(wake)` (`0x81002f60`; established, not run)

The argument is 0 for a plain power-off and 1 when the off command has just set a wake-up alarm. The routine never returns:
the instructions after the loop (an epilogue at `0x81003100`) are unreachable. The clock is the DS1687 behind the MACE ISA
window; register `n` is at `0xbf3a0007 + 0x100 * n`.

1. Read register A once. Keep `idle` = that byte with bit 6 cleared and bit 5 set (divider bits 6:4: oscillator on; bit 4,
   the bank select, is left as it was read).
2. Then, in a loop that is never left, one pass:
   1. Write register A = `idle | 0x10` (bank 1) and sync the bus.
   2. Extended enables (register `0x4b`): with `wake` = 0, read-modify-write it clearing bit 1 (wake-up interrupt enable), then
      read-modify-write setting bits 7 and 0 (auxiliary battery enable, kickstart enable); with `wake` non-zero, one
      read-modify-write setting bits 7, 1 and 0. Two reads and two writes in the first case, one of each in the second.
   3. Clear the flags: read register `0x4a`, write it with bits 1:0 cleared (wake-up flag, kickstart flag), sync the bus,
      wait one second (`delay_us(1000000)`), read `0x4a` again; if bits 1:0 are still set, go back to the read and repeat. The
      loop has no bound. A flag that is set keeps the supply on, so this is a wait until the clock lets the supply go.
   4. If the flat-panel-present word (the display module's `PANEL_PRESENT`, stock `0x810557c0`) is non-zero, call the
      panel's expander routine that drives every line high (`0x8101120c`) with the display module's register base
      (`GBE_PTR`, stock `0x81060a88`).
   5. Read register `0x4a` and write it with bit 3 set (PAB: the power pin goes high-impedance, which drops the supply).
   6. Write register A = `idle` (the bank bit as it was found) and sync the bus.
   7. Wait one second, print ` *** Power supply did not shut down ***` and a newline (`0x810497c8`), wait one second, and start
      the next pass.

The order and count of register reads is as listed, including that the flag loop's check read is thrown away when a flag is still set, so the next pass
reads `0x4a` again (**established**: the recorded scenarios, below). The register meanings are **inferred** from the Maxim
DS1685/DS1687 datasheet (extended control registers 4A and 4B) and `spec-fw-env.md`'s notes on the same bytes.

## The `off` command (`0x81032c40`; established, not run)

`off_command(argc, argv, env, table)`; `env` and `table` are unused.

1. Wait 10,000 microseconds on CRIME's timer.
2. `argc` 1: power off with 0.
3. `argc` 2: `argv[1]` is a date-time text for the parser at `0x8100e430` (the date-time module, which this change leaves
   stubbed). The parser fills halfwords at +0 year, +2 month, +4 day, +6 hour, +8 minute, +10 second and 0 at +12, and returns
   a negative value for text it refuses. A negative answer makes the command return -1. Otherwise the alarm is day, hour,
   minute from +4, +6 and +8.
4. `argc` 4: `argv[1..3]` are day, hour and minute, each converted by `atoi_hex_or_dec` (a sign, then `0x` for hex or a
   leading `0` for octal, else decimal; it stops at the first character that is no digit).
5. Any other `argc` (0, 3, 5 or more, including all ones) returns -1 after the wait.
6. Print `Setting alarm to %d %d %d` and a newline (`0x81051b50`) with day, hour, minute as signed decimals.
7. Write the clock: register `0x05` (hours alarm) = BCD of the hour, register `0x03` (minutes alarm) = BCD of the minute,
   register `0x49` (date alarm) = BCD of the day, then sync the bus, then power off with 1. The command does not return.

BCD here is `(v / 10) << 4 | (v % 10)` in signed 32-bit arithmetic, stored as the low byte, with no range check: 99 gives
`0x99`, 123 gives `0xc3`, -5 gives `0xfb`.

Quirk kept (**inferred**): the date alarm is written before power-off selects bank 1, and bank 1 is where `0x49` is the date
alarm (bank 0 holds user RAM there). The boot's clock set-up leaves the bank bit clear (`start::isa_setup`), so unless
something set it, the day lands in user RAM and the alarm date is left alone. Whether the machine still wakes at the right
time is not known. The seconds alarm (register 1) is never written.

## Differences in the rebuild

- `power_off` returns `!`, and the off command's `return 0` after it is gone: both are unreachable in stock.
- The reset requests call `blink_error_forever_a/_b`, which return `!`; the panic after is kept behind a request routine that
  the host test lets return, so the text and the panic call are checked.
- Strings are copied exactly, with their stock addresses beside them in the source.
- `cpu_harreset`, `cpu_softreset` and `off_command` have no caller in the rebuilt image yet, so the linker drops them;
  `power_off` stays because the power-request poll calls it. The address map marks the three `~`.
- The stub's `(a, b, c, d) -> u32` signatures are gone for the resets and `power_off`: the resets take no argument and
  return nothing.

## Verification

The four routines were run in the stock image under Unicorn in 54 scenarios and the rebuild replays each: the same reads
and writes of the clock registers (index and value), bus syncs, delays (argument), console text, panic text, expander
calls, parser calls and returned value, in the same order. Scenarios cover register A at nine values (bit 7 included, which
stock's sign extension carries and the byte store drops), the enables at several values with both
`wake` values, flag registers that stay set for several polls, one to two full passes, panel present and absent, and the
`off` command with every `argc` from 0 to 5 and `0xffffffff`, parser answers of 0, positive and negative, and eleven
argument triples (decimal, hex, negative, octal-looking, large). A mutation of the Rust (the wrong register for the day) is
caught by the replay.

Stubbed in the recording, so not verified here: the clock itself (a table of scripted bytes), the CRIME timer wait, the bus
sync, `printf`, the panic routine, the panel expander, the date parser and the two reset-request routines (their calls are
recorded). The effect of a reset request or of the PAB write on hardware or on QEMU's `o2` is not checked: no stock boot
reaches any of this, and a scenario run of the monitor's `reboot`, `off` and power-off commands needs the monitor rebuilt.
